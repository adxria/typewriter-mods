//! Sends text to typewriter without making the game wait.

use std::{
    fmt::Write as _,
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    thread,
    time::Duration,
};

/// Texts that wait while typewriter is busy. More than this are dropped.
const QUEUE: usize = 32;

const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);

/// Text on its way to typewriter, see `docs/mod-api.md` there.
struct Line {
    label: &'static str,
    text: String,
}

pub struct Sender {
    queue: SyncSender<Line>,
}

impl Sender {
    /// `game` is the title of the game window, so that the text is grouped with
    /// the text that typewriter reads from the screen.
    pub fn start(port: u16, game: &'static str) -> io::Result<Self> {
        let (queue, lines) = sync_channel(QUEUE);
        thread::Builder::new()
            .name("typewriter".to_owned())
            .spawn(move || send_all(&lines, port, game))?;
        Ok(Self { queue })
    }

    /// Returns at once. The text is dropped if typewriter is not running or too
    /// many texts are waiting.
    pub fn send(&self, label: &'static str, text: String) {
        if !text.is_empty() {
            let _ = self.queue.try_send(Line { label, text });
        }
    }
}

fn send_all(lines: &Receiver<Line>, port: u16, game: &str) {
    for line in lines {
        // typewriter not running is normal and not worth a line in the log.
        let _ = post(port, &body(&line, game));
    }
}

fn post(port: u16, body: &str) -> io::Result<()> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)?;
    stream.set_read_timeout(Some(ANSWER_TIMEOUT))?;
    stream.set_write_timeout(Some(ANSWER_TIMEOUT))?;
    let request = format!(
        "POST /api/lines HTTP/1.1\r\n\
         Host: {address}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes())?;
    // Closing before the answer has arrived could cancel the request.
    io::copy(&mut stream.take(64 * 1024), &mut io::sink())?;
    Ok(())
}

fn body(line: &Line, game: &str) -> String {
    format!(
        r#"{{"text":{},"label":{},"game":{}}}"#,
        json(&line.text),
        json(line.label),
        json(game)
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
        let sender = Sender::start(port, "A \"Game\"").unwrap();
        sender.send("note", "一行目\n\"二\\行目\"\t".to_owned());

        let request = receive(&listener);
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("POST /api/lines HTTP/1.1\r\n"));
        assert!(head.contains(&format!("Host: 127.0.0.1:{port}\r\n")));
        assert!(head.contains(&format!("Content-Length: {}\r\n", body.len())));
        assert_eq!(
            body,
            r#"{"text":"一行目\n\"二\\行目\"\u0009","label":"note","game":"A \"Game\""}"#
        );
    }

    #[test]
    fn sends_again_after_typewriter_was_closed() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let sender = Sender::start(address.port(), "Game").unwrap();
        sender.send("note", "lost".to_owned());
        thread::sleep(CONNECT_TIMEOUT * 2);

        let listener = TcpListener::bind(address).unwrap();
        sender.send("note", "received".to_owned());
        assert!(receive(&listener).contains("received"));
    }

    #[test]
    fn never_waits_for_typewriter() {
        // Connections are accepted by the system but never answered.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let sender = Sender::start(listener.local_addr().unwrap().port(), "Game").unwrap();
        let start = Instant::now();
        for _ in 0..QUEUE * 10 {
            sender.send("note", "text".to_owned());
        }
        assert!(start.elapsed() < Duration::from_millis(100));
    }
}
