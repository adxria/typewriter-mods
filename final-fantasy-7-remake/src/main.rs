//! Sends the text of Final Fantasy VII Remake Intergrade to typewriter.
//!
//! It is a program of its own that only reads the memory of the game.

mod engine;
mod keyboard;
mod markup;
mod memory;
mod process;
mod report;
mod screen;
mod widgets;
#[cfg(test)]
mod world;

use std::{collections::HashMap, env, process::ExitCode, thread, time::Duration};

use sender::{Game, Sender, Spoken, Tab};

use engine::{Engine, Places};
use keyboard::Key;
use process::{Failure, Process};
use report::Report;
use screen::{Event, Place, Screen};
use widgets::Widgets;

const DEFAULT_PORT: u16 = 7373;

/// Short enough that the sound of a subtitle starts in time.
const TICK: Duration = Duration::from_millis(15);
/// New windows are looked for among all objects, so not on every tick.
const TICKS_PER_SEARCH: u32 = 13;
/// While the game is not running.
const TICKS_PER_LOOK: u32 = 100;
/// The game has loaded its objects long before that, about a minute.
const LOOKS_UNTIL_WARNING: u32 = 40;

const SUBTITLE: &str = "subtitle";
const MESSAGE: &str = "message";
const TIP: &str = "tip";
const DESCRIPTION: &str = "description";

const NAME: &str = "FINAL FANTASY VII REMAKE INTERGRADE";
const TABS: &[Tab] = &[
    Tab {
        id: SUBTITLE,
        name: "Subtitles",
    },
    Tab {
        id: MESSAGE,
        name: "Messages",
    },
    Tab {
        id: TIP,
        name: "Tips",
    },
    Tab {
        id: DESCRIPTION,
        name: "Descriptions",
    },
];

struct Options {
    port: u16,
    key: Key,
    has_report: bool,
}

/// The game, while it is running.
struct Session {
    engine: Engine<Process>,
    widgets: Widgets,
    screen: Screen,
    sender: Sender,
    /// The subtitles on the screen, by their window.
    spoken: HashMap<usize, Spoken>,
}

/// The game, from its start to its end.
enum State {
    Closed,
    /// It has not loaded its objects yet. The number counts the looks.
    Starting(Process, Places, u32),
    Running(Box<Session>),
    /// It cannot be read.
    Unknown(u32),
}

fn main() -> ExitCode {
    let options = match options(env::args().skip(1)) {
        Ok(options) => options,
        Err(error) => {
            eprintln!(
                "{error}\n\nUsage: typewriter_ff7r [--port {DEFAULT_PORT}] [--key {}] [--report]",
                keyboard::DEFAULT
            );
            return ExitCode::FAILURE;
        }
    };
    let mut report = None;
    if options.has_report {
        match Report::create() {
            Ok((file, path)) => {
                println!("Writing the report to {}.", path.display());
                report = Some(file);
            }
            Err(error) => {
                eprintln!("Could not create the report: {error}");
                return ExitCode::FAILURE;
            }
        }
    }
    println!("Waiting for Final Fantasy VII Remake Intergrade. Close this window to stop.");

    let Options { port, mut key, .. } = options;
    let mut state = State::Closed;
    let mut tick: u32 = 0;
    loop {
        if tick.is_multiple_of(TICKS_PER_LOOK) {
            state = state.next(port, report.as_mut());
        }
        let pressed = key.pressed();
        if let State::Running(session) = &mut state {
            if tick.is_multiple_of(TICKS_PER_SEARCH) {
                session.widgets.search(&session.engine);
            }
            session.tick();
            if pressed == Some(session.engine.memory.id) {
                session.describe();
            }
            if let Some(report) = &mut report {
                report.look(&session.engine, &session.widgets);
            }
        }
        thread::sleep(TICK);
        tick = tick.wrapping_add(1);
    }
}

fn options(mut arguments: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut port = DEFAULT_PORT;
    let mut key = keyboard::DEFAULT.to_owned();
    let mut has_report = false;
    while let Some(option) = arguments.next() {
        let mut value = || arguments.next().unwrap_or_default();
        match option.as_str() {
            "--port" => {
                port = value()
                    .parse()
                    .ok()
                    .filter(|port| *port != 0)
                    .ok_or("The port must be a number from 1 to 65535.")?;
            }
            "--key" => key = value(),
            "--report" => has_report = true,
            _ => return Err(format!("\"{option}\" is not an option.")),
        }
    }
    let key = Key::new(&key).ok_or("The key must be a letter, a digit or F1 to F24.")?;
    Ok(Options {
        port,
        key,
        has_report,
    })
}

impl State {
    fn next(self, port: u16, mut report: Option<&mut Report>) -> Self {
        let mut say = |text: &str| {
            println!("{text}");
            if let Some(report) = &mut report {
                report.note(text);
            }
        };
        match self {
            Self::Closed => {
                let Some(id) = process::find().first().copied() else {
                    return Self::Closed;
                };
                let process = match Process::open(id) {
                    Ok(process) => process,
                    Err(Failure::Loading) => return Self::Closed,
                    Err(Failure::Denied) => {
                        say(
                            "Windows does not allow reading the game. If the game runs as \
                             administrator, start this program as administrator too.",
                        );
                        return Self::Unknown(id);
                    }
                };
                let build = process.build().unwrap_or_default();
                match process.code().and_then(|code| Places::find(&code)) {
                    Some(places) => {
                        say(&format!("Found the game (build {build:x})."));
                        Self::Starting(process, places, 0)
                    }
                    None => {
                        say(&format!(
                            "This version of the game (build {build:x}) is not supported."
                        ));
                        Self::Unknown(id)
                    }
                }
            }
            Self::Starting(process, ..) if !process.is_running() => Self::Closed,
            Self::Starting(process, places, looks) => match Engine::new(process, &places) {
                Ok(engine) => match Session::start(engine, port) {
                    Some(session) => {
                        say("Reading the game.");
                        Self::Running(Box::new(session))
                    }
                    None => Self::Closed,
                },
                Err(process) => {
                    if looks == LOOKS_UNTIL_WARNING {
                        say(
                            "The memory of the game is not as expected. This version of the \
                             game may not be supported.",
                        );
                    }
                    Self::Starting(process, places, looks.saturating_add(1))
                }
            },
            Self::Running(session) if !session.engine.memory.is_running() => {
                say("The game has ended.");
                Self::Closed
            }
            Self::Unknown(id) if !process::find().contains(&id) => Self::Closed,
            same => same,
        }
    }
}

impl Session {
    fn start(engine: Engine<Process>, port: u16) -> Option<Self> {
        let game = Game {
            name: NAME,
            tabs: TABS,
        };
        let log_error = |error: &str| eprintln!("{error}");
        match Sender::start(port, game, engine.memory.id, log_error) {
            Ok(sender) => Some(Self {
                engine,
                widgets: Widgets::default(),
                screen: Screen::default(),
                sender,
                spoken: HashMap::new(),
            }),
            Err(error) => {
                eprintln!("Could not start the thread that sends text: {error}");
                None
            }
        }
    }

    fn tick(&mut self) {
        for event in self.screen.tick(&self.engine, &self.widgets) {
            match event {
                Event::Text(window, Place::Subtitle, text) => {
                    let spoken = self.sender.speak(SUBTITLE, text);
                    self.spoken.extend(spoken.map(|spoken| (window, spoken)));
                }
                Event::Text(_, Place::Message, text) => self.sender.show_once(MESSAGE, text),
                Event::Text(_, Place::Tip, text) => self.sender.show_once(TIP, text),
                Event::End(window) => {
                    self.spoken.remove(&window);
                }
                Event::Hidden(window, is_hidden) => {
                    if let Some(spoken) = self.spoken.get_mut(&window) {
                        spoken.set_paused(is_hidden);
                    }
                }
            }
        }
    }

    /// Sends the text that is open or the explanation of what is selected.
    fn describe(&self) {
        match screen::describe(&self.engine, &self.widgets) {
            Some(text) => self.sender.send(DESCRIPTION, text),
            None => println!("There is no description on the screen."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_options() {
        let options = |arguments: &[&str]| {
            options(arguments.iter().map(|&argument| argument.to_owned()))
                .map(|options| (options.port, options.has_report))
        };
        assert_eq!(options(&[]), Ok((7373, false)));
        assert_eq!(options(&["--report", "--port", "8000"]), Ok((8000, true)));
        for wrong in [&["--port"][..], &["--port", "0"], &["--key"], &["report"]] {
            assert!(options(wrong).is_err(), "{wrong:?}");
        }
    }
}
