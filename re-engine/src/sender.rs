//! Sends text to typewriter without making the game wait.

use std::{
    fmt::Write as _,
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    process,
    sync::{
        Arc, OnceLock,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread,
    time::Duration,
};

use crate::api;

/// Messages that wait while typewriter is busy. More than this are dropped.
const QUEUE: usize = 32;

const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);

/// A kind of text, which has its own tab on typewriter's page.
pub struct Tab {
    /// Never shown while reading. With a new id, it is a new tab, and the user has
    /// to move the old texts by hand.
    pub id: &'static str,
    pub name: &'static str,
}

/// What typewriter has to know about a game.
pub struct Game {
    /// The title of the game window, so that the text is grouped with the text
    /// that typewriter reads from the screen.
    pub name: &'static str,
    /// In the order in which the page shows them.
    pub tabs: &'static [Tab],
}

/// The id of a spoken line, once typewriter has answered.
type Id = Arc<OnceLock<u64>>;

/// On its way to typewriter, see `docs/mod-api.md` there.
enum Message {
    Line {
        tab: &'static str,
        text: String,
        /// Only if the game speaks the line.
        spoken: Option<Id>,
    },
    /// Something has happened to a spoken line.
    Moment(Id, &'static str),
}

/// A line that the game speaks. It has ended when this is dropped.
pub struct Spoken {
    id: Id,
    is_paused: bool,
    queue: SyncSender<Message>,
}

struct Answer {
    status: u16,
    /// The saved text, or what was wrong if the request was refused.
    body: String,
}

pub struct Sender {
    queue: SyncSender<Message>,
}

impl Sender {
    pub fn start(port: u16, game: Game) -> io::Result<Self> {
        let (queue, messages) = sync_channel(QUEUE);
        thread::Builder::new()
            .name("typewriter".to_owned())
            .spawn(move || send_all(&messages, port, &game))?;
        Ok(Self { queue })
    }

    /// Returns at once. The text is dropped if typewriter is not running or too
    /// many texts are waiting.
    pub fn send(&self, tab: &'static str, text: String) {
        self.queue_line(tab, text, None);
    }

    /// Does the same with a line that the game speaks, when the game shows it.
    /// typewriter also saves a picture and the sound of the game.
    pub fn speak(&self, tab: &'static str, text: String) -> Option<Spoken> {
        let id = Id::default();
        self.queue_line(tab, text, Some(id.clone()))
            .then(|| Spoken {
                id,
                is_paused: false,
                queue: self.queue.clone(),
            })
    }

    fn queue_line(&self, tab: &'static str, text: String, spoken: Option<Id>) -> bool {
        !text.is_empty()
            && self
                .queue
                .try_send(Message::Line { tab, text, spoken })
                .is_ok()
    }
}

impl Spoken {
    /// Whether the user has paused the game. This can be called on every frame,
    /// because only changes are sent.
    pub fn set_paused(&mut self, is_paused: bool) {
        if self.is_paused != is_paused {
            self.is_paused = is_paused;
            self.tell(if is_paused { "paused" } else { "continued" });
        }
    }

    fn tell(&self, moment: &'static str) {
        let _ = self
            .queue
            .try_send(Message::Moment(self.id.clone(), moment));
    }
}

impl Drop for Spoken {
    fn drop(&mut self) {
        self.tell("ended");
    }
}

fn send_all(messages: &Receiver<Message>, port: u16, game: &Game) {
    let mut is_known = introduce(port, game);
    let mut complaint = String::new();
    for message in messages {
        let (tab, text, spoken) = match message {
            Message::Line { tab, text, spoken } => (tab, text, spoken),
            Message::Moment(id, moment) => {
                // typewriter does not know the line if it was not running.
                if let Some(id) = id.get() {
                    let _ = request(port, &format!("PUT /api/lines/{id}/sound"), &json(moment));
                }
                continue;
            }
        };
        // typewriter may have been started after the game. Not running is normal
        // and not worth a line in the log.
        is_known = is_known || introduce(port, game);
        if !is_known {
            continue;
        }
        let body = text_body(tab, &text, spoken.is_some(), game);
        let Ok(Answer { status, body }) = request(port, "POST /api/lines", &body) else {
            continue;
        };
        if (200..300).contains(&status) {
            if let Some((spoken, id)) = spoken.zip(id_in(&body)) {
                let _ = spoken.set(id);
            }
        } else if body != complaint {
            // The same problem with every text is worth only one line in the log.
            api::log_error(&format!("typewriter refused a text: {body}"));
            complaint = body;
        }
    }
}

/// Finds the id in a saved text.
fn id_in(body: &str) -> Option<u64> {
    let (_, id) = body.split_once(r#""id":"#)?;
    let end = id.find(|character: char| !character.is_ascii_digit());
    id[..end?].parse().ok()
}

/// Tells typewriter which tabs the game has. Returns whether it has answered.
fn introduce(port: u16, game: &Game) -> bool {
    let Ok(answer) = request(port, "PUT /api/tabs", &tabs_body(game)) else {
        return false;
    };
    match answer.status {
        200..300 => {}
        404 => api::log_error("this version of typewriter is too old for the mod"),
        _ => api::log_error(&format!("typewriter refused the tabs: {}", answer.body)),
    }
    true
}

fn request(port: u16, request: &str, body: &str) -> io::Result<Answer> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)?;
    stream.set_read_timeout(Some(ANSWER_TIMEOUT))?;
    stream.set_write_timeout(Some(ANSWER_TIMEOUT))?;
    let request = format!(
        "{request} HTTP/1.1\r\n\
         Host: {address}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes())?;
    // Closing before the answer has arrived could cancel the request.
    let mut answer = Vec::new();
    stream.take(64 * 1024).read_to_end(&mut answer)?;
    let answer = String::from_utf8_lossy(&answer);
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let status = head.split(' ').nth(1).and_then(|code| code.parse().ok());
    Ok(Answer {
        status: status.ok_or(io::ErrorKind::InvalidData)?,
        body: body.to_owned(),
    })
}

/// With the number of the program that speaks the text, typewriter takes a picture
/// of its window and records its sound.
fn text_body(tab: &str, text: &str, is_spoken: bool, game: &Game) -> String {
    let process = if is_spoken {
        format!(r#","process":{},"sound":true"#, process::id())
    } else {
        String::new()
    };
    format!(
        r#"{{"text":{},"tab":{},"game":{}{process}}}"#,
        json(text),
        json(tab),
        json(game.name)
    )
}

fn tabs_body(game: &Game) -> String {
    let tabs: Vec<_> = game
        .tabs
        .iter()
        .map(|tab| format!(r#"{{"id":{},"name":{}}}"#, json(tab.id), json(tab.name)))
        .collect();
    format!(
        r#"{{"game":{},"tabs":[{}]}}"#,
        json(game.name),
        tabs.join(",")
    )
}

fn json(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            control if control < ' ' => {
                let _ = write!(quoted, "\\u{:04x}", control as u32);
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use std::{
        net::TcpListener,
        time::{Duration, Instant},
    };

    use super::*;

    const GAME: Game = Game {
        name: "A \"Game\"",
        tabs: &[
            Tab {
                id: "note",
                name: "Notes",
            },
            Tab {
                id: "item",
                name: "Items",
            },
        ],
    };

    /// Answers one request and returns it.
    fn receive(listener: &TcpListener) -> String {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut buffer = [0; 1024];
        while !request.ends_with(b"}") && !request.ends_with(b"d\"") {
            let length = stream.read(&mut buffer).unwrap();
            request.extend_from_slice(&buffer[..length]);
        }
        let answer = "HTTP/1.1 201 Created\r\n\r\n{\"id\":42,\"time\":7,\"text\":\"\"}";
        stream.write_all(answer.as_bytes()).unwrap();
        String::from_utf8(request).unwrap()
    }

    #[test]
    fn sends_the_text_as_json() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let sender = Sender::start(port, GAME).unwrap();
        sender.send("note", "一行目\n\"二\\行目\"\t".to_owned());

        let tabs = receive(&listener);
        assert!(tabs.starts_with("PUT /api/tabs HTTP/1.1\r\n"));
        assert!(tabs.ends_with(
            r#"{"game":"A \"Game\"","tabs":[{"id":"note","name":"Notes"},{"id":"item","name":"Items"}]}"#
        ));
        let request = receive(&listener);
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("POST /api/lines HTTP/1.1\r\n"));
        assert!(head.contains(&format!("Host: 127.0.0.1:{port}\r\n")));
        assert!(head.contains(&format!("Content-Length: {}\r\n", body.len())));
        assert_eq!(
            body,
            r#"{"text":"一行目\n\"二\\行目\"\u0009","tab":"note","game":"A \"Game\""}"#
        );
    }

    #[test]
    fn says_what_happens_to_spoken_lines() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let sender = Sender::start(listener.local_addr().unwrap().port(), GAME).unwrap();
        let mut spoken = sender.speak("item", "text".to_owned()).unwrap();
        for is_paused in [false, true, true, false] {
            spoken.set_paused(is_paused);
        }
        drop(spoken);
        assert!(sender.speak("item", String::new()).is_none());
        receive(&listener);
        let fields = format!(r#","process":{},"sound":true}}"#, process::id());
        assert!(receive(&listener).ends_with(&fields));
        for moment in ["paused", "continued", "ended"] {
            let request = receive(&listener);
            assert!(request.starts_with("PUT /api/lines/42/sound HTTP/1.1\r\n"));
            assert!(request.ends_with(&format!("\r\n\r\n\"{moment}\"")));
        }
    }

    #[test]
    fn finds_ids() {
        assert_eq!(id_in(r#"{"id":12,"time":5,"text":"\"id\":3"}"#), Some(12));
        assert_eq!(id_in(r#"{"id":"a"}"#), None);
        assert_eq!(id_in(""), None);
    }

    #[test]
    fn sends_again_after_typewriter_was_closed() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let sender = Sender::start(address.port(), GAME).unwrap();
        sender.send("note", "lost".to_owned());
        thread::sleep(CONNECT_TIMEOUT * 3);

        let listener = TcpListener::bind(address).unwrap();
        sender.send("note", "received".to_owned());
        assert!(receive(&listener).contains("/api/tabs"));
        assert!(receive(&listener).contains("received"));
        // Once is enough.
        sender.send("note", "next".to_owned());
        assert!(receive(&listener).contains("next"));
    }

    #[test]
    fn never_waits_for_typewriter() {
        // Connections are accepted by the system but never answered.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let sender = Sender::start(listener.local_addr().unwrap().port(), GAME).unwrap();
        let start = Instant::now();
        for _ in 0..QUEUE * 10 {
            sender.send("note", "text".to_owned());
        }
        assert!(start.elapsed() < Duration::from_millis(100));
    }
}
