//! Runs the mod with a program that stands in for the game.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, channel},
    thread,
    time::Duration,
};

/// Ends the program when the test ends, also when it fails.
struct Program(Child);

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Answers as typewriter does and passes on what it gets.
fn typewriter() -> (u16, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sender, requests) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = BufReader::new(stream.unwrap());
            let mut first = String::new();
            stream.read_line(&mut first).unwrap();
            let mut length = 0;
            loop {
                let mut line = String::new();
                stream.read_line(&mut line).unwrap();
                if let Some(value) = line.strip_prefix("Content-Length: ") {
                    length = value.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; length];
            stream.read_exact(&mut body).unwrap();
            let answer = b"HTTP/1.1 201 Created\r\n\r\n{\"id\":42,\"time\":7}";
            stream.get_mut().write_all(answer).unwrap();
            let path = first.trim_end().trim_end_matches(" HTTP/1.1");
            let body = String::from_utf8(body).unwrap();
            if sender.send(format!("{path} {body}")).is_err() {
                return;
            }
        }
    });
    (port, requests)
}

#[test]
fn sends_what_the_game_shows() {
    let program = Path::new(env!("CARGO_BIN_EXE_typewriter_ff7r"));
    let (port, requests) = typewriter();
    let next = || requests.recv_timeout(Duration::from_secs(10)).unwrap();

    let mut game = Program(
        Command::new(stand_in(program))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut ready = String::new();
    BufReader::new(game.0.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    let id = game.0.id();
    let mut input = game.0.stdin.take().unwrap();
    let mut tell = |command: &str| writeln!(input, "{command}").unwrap();

    let _mod = Program(
        Command::new(program)
            .args(["--port", &port.to_string(), "--report"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    assert!(next().starts_with("PUT /api/tabs "));
    // So that the mod sees the first text, which is not a subtitle, and ignores it.
    thread::sleep(Duration::from_secs(1));

    let line = |text: &str, tab: &str, sound: &str| {
        format!(
            "POST /api/lines {{\"text\":\"{text}\",\"tab\":\"{tab}\",\
             \"game\":\"FINAL FANTASY VII REMAKE INTERGRADE\",\"process\":{id}{sound}}}"
        )
    };
    let subtitle = |text| line(text, "subtitle", ",\"sound\":true");
    let moment = |moment: &str| format!("PUT /api/lines/42/sound \"{moment}\"");

    tell("subtitle <color=yellow>一行目</color>\\n二行目");
    assert_eq!(next(), subtitle("一行目\\n二行目"));
    tell("pause");
    assert_eq!(next(), moment("paused"));
    tell("continue");
    assert_eq!(next(), moment("continued"));
    // Nothing happens to the subtitle.
    tell("clean");
    assert!(requests.recv_timeout(Duration::from_secs(1)).is_err());
    tell("id 次の文");
    assert_eq!(next(), moment("ended"));
    assert_eq!(next(), subtitle("次の文"));
    // Other windows are only in the report.
    tell("other ポーズ");
    tell("message <button=decide>で進む");
    assert_eq!(next(), line("[decide]で進む", "message", ""));
    tell("tutorial Use <button=attack> to attack with Cloud's sword.");
    let tutorial = "Basics of Battle\\nUse [attack] to attack with Cloud's sword.";
    assert_eq!(next(), line(tutorial, "tip", ""));
    tell("subtitle ");
    assert_eq!(next(), moment("ended"));
    assert!(requests.recv_timeout(Duration::from_secs(1)).is_err());

    let report = program.with_file_name("typewriter_ff7r_report.txt");
    let report = std::fs::read_to_string(report).unwrap();
    // The place that the stand-in has made up.
    assert!(report.contains("visibility: 185"), "{report}");
    assert!(
        report.contains("shown\tEndPauseMenu:UserWidget > Txt_Pause\t\"ポーズ\""),
        "{report}"
    );
    assert!(!report.contains("Pattern"), "{report}");
}

/// Cargo builds the examples together with the tests, in a folder next to the program.
fn stand_in(program: &Path) -> PathBuf {
    program.with_file_name("examples").join("ff7remake_.exe")
}
