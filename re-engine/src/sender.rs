//! Sends text to typewriter without making the game wait.

use std::{
    fmt::Write as _,
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    process,
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    thread,
    time::Duration,
};

use crate::api;

/// Texts that wait while typewriter is busy. More than this are dropped.
const QUEUE: usize = 32;

const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);

/// A kind of text, which has its own tab on typewriter's page.
pub struct Tab {
    /// Never shown while reading. With a new id, it is a new tab, and the user has
    /// to move the old texts by hand.
    pub id: &'static str,
    pub name: &'static str,
    /// Whether typewriter saves a picture of the game with each text.
    pub has_pictures: bool,
}

/// What typewriter has to know about a game.
pub struct Game {
    /// The title of the game window, so that the text is grouped with the text
    /// that typewriter reads from the screen.
    pub name: &'static str,
    /// In the order in which the page shows them.
    pub tabs: &'static [Tab],
}

/// Text on its way to typewriter, see `docs/mod-api.md` there.
struct Line {
    tab: &'static str,
    text: String,
}

struct Answer {
    status: u16,
    /// What was wrong, if the request was refused.
    body: String,
}

pub struct Sender {
    queue: SyncSender<Line>,
}

impl Sender {
    pub fn start(port: u16, game: Game) -> io::Result<Self> {
        let (queue, lines) = sync_channel(QUEUE);
        thread::Builder::new()
            .name("typewriter".to_owned())
            .spawn(move || send_all(&lines, port, &game))?;
        Ok(Self { queue })
    }

    /// Returns at once. The text is dropped if typewriter is not running or too
    /// many texts are waiting.
    pub fn send(&self, tab: &'static str, text: String) {
        if !text.is_empty() {
            let _ = self.queue.try_send(Line { tab, text });
        }
    }
}

fn send_all(lines: &Receiver<Line>, port: u16, game: &Game) {
    let mut is_known = introduce(port, game);
    let mut complaint = String::new();
    for line in lines {
        // typewriter may have been started after the game. Not running is normal
        // and not worth a line in the log.
        is_known = is_known || introduce(port, game);
        if is_known {
            let answer = request(port, "POST /api/lines", &text_body(&line, game));
            // The same problem with every text is worth only one line in the log.
            if let Ok(Answer { status, body }) = answer
                && !(200..300).contains(&status)
                && body != complaint
            {
                api::log_error(&format!("typewriter refused a text: {body}"));
                complaint = body;
            }
        }
    }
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

/// With the number of the program that shows the text, typewriter takes a picture
/// of its window.
fn text_body(line: &Line, game: &Game) -> String {
    let mut tabs = game.tabs.iter();
    let process = match tabs.find(|tab| tab.id == line.tab) {
        Some(tab) if tab.has_pictures => format!(r#","process":{}"#, process::id()),
        _ => String::new(),
    };
    format!(
        r#"{{"text":{},"tab":{},"game":{}{process}}}"#,
        json(&line.text),
        json(line.tab),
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
                has_pictures: false,
            },
            Tab {
                id: "item",
                name: "Items",
                has_pictures: true,
            },
        ],
    };

    /// Answers one request and returns it.
    fn receive(listener: &TcpListener) -> String {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut buffer = [0; 1024];
        while !request.ends_with(b"}") {
            let length = stream.read(&mut buffer).unwrap();
            request.extend_from_slice(&buffer[..length]);
        }
        stream
            .write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n")
            .unwrap();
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
    fn asks_for_pictures() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let sender = Sender::start(listener.local_addr().unwrap().port(), GAME).unwrap();
        sender.send("item", "text".to_owned());
        receive(&listener);
        let process = format!(r#","process":{}}}"#, process::id());
        assert!(receive(&listener).ends_with(&process));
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
