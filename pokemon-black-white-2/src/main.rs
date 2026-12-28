//! Sends the text of Pokémon Black 2 and White 2 from melonDS to typewriter.
//!
//! It is a program of its own that only reads the memory of melonDS.

mod card;
mod console;
mod heap;
mod keyboard;
mod list;
mod memory;
mod printer;
mod screen;
mod sign;
mod text;

use std::{env, process::ExitCode, thread, time::Duration};

use sender::{Game, Sender, Tab};

use console::Console;
use keyboard::Key;
use list::List;
use printer::{Follower, Place};

const DEFAULT_PORT: u16 = 7373;

/// Short enough that no page is missed, even if the player hurries.
const TICK: Duration = Duration::from_millis(15);
/// New printers are looked for in the whole memory, so not on every tick.
const TICKS_PER_SEARCH: u32 = 7;
/// While no game is running.
const TICKS_PER_LOOK: u32 = 100;

const DIALOGUE: &str = "dialogue";
const BATTLE: &str = "battle";
const DESCRIPTIONS: &str = "descriptions";

const TABS: &[Tab] = &[
    Tab {
        id: DIALOGUE,
        name: "Dialogue",
    },
    Tab {
        id: BATTLE,
        name: "Battles",
    },
    Tab {
        id: DESCRIPTIONS,
        name: "Descriptions",
    },
];

/// The start of the game card: its title and code. The console keeps a copy of it.
const GAMES: &[(&[u8; 16], &str)] = &[
    (b"POKEMON B2\0\0IREJ", "ポケットモンスター ブラック2"),
    (b"POKEMON W2\0\0IRDJ", "ポケットモンスター ホワイト2"),
    (b"POKEMON B2\0\0IREO", "Pokémon Black 2"),
    (b"POKEMON W2\0\0IRDO", "Pokémon White 2"),
];

/// A game that is running in melonDS.
struct Session {
    console: Console,
    name: &'static str,
    sender: Sender,
    follower: Follower,
    /// The lists of answers that are open.
    lists: Vec<List>,
}

struct Options {
    port: u16,
    key: Key,
}

fn main() -> ExitCode {
    let Options { port, mut key } = match options(env::args().skip(1)) {
        Ok(options) => options,
        Err(error) => {
            eprintln!(
                "{error}\n\nUsage: typewriter_pokemon [--port {DEFAULT_PORT}] [--key {}]",
                keyboard::DEFAULT
            );
            return ExitCode::FAILURE;
        }
    };
    println!("Waiting for Pokémon Black 2 or White 2 in melonDS. Close this window to stop.");

    let mut sessions: Vec<Session> = Vec::new();
    let mut tick: u32 = 0;
    loop {
        if tick.is_multiple_of(TICKS_PER_LOOK) {
            sessions.retain(|session| {
                let is_running = name_of(&session.console) == Some(session.name);
                if !is_running {
                    println!("{} has ended.", session.name);
                }
                is_running
            });
            let known: Vec<_> = sessions
                .iter()
                .map(|session| session.console.process)
                .collect();
            for console in console::find(&known) {
                sessions.extend(start(console, port));
            }
        }
        let pressed = key.pressed();
        for session in &mut sessions {
            if pressed == Some(session.console.process) {
                session.describe();
            }
            session.tick(tick.is_multiple_of(TICKS_PER_SEARCH));
        }
        thread::sleep(TICK);
        tick = tick.wrapping_add(1);
    }
}

fn options(mut arguments: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut port = DEFAULT_PORT;
    let mut key = keyboard::DEFAULT.to_owned();
    while let Some(option) = arguments.next() {
        let value = arguments.next().unwrap_or_default();
        match option.as_str() {
            "--port" => {
                port = value
                    .parse()
                    .ok()
                    .filter(|port| *port != 0)
                    .ok_or("The port must be a number from 1 to 65535.")?;
            }
            "--key" => key = value,
            _ => return Err(format!("\"{option}\" is not an option.")),
        }
    }
    let key = Key::new(&key).ok_or("The key must be a letter, a digit or F1 to F24.")?;
    Ok(Options { port, key })
}

fn name_of(console: &Console) -> Option<&'static str> {
    let title = console.title()?;
    let (_, name) = GAMES.iter().find(|(start, _)| **start == title)?;
    Some(name)
}

fn start(console: Console, port: u16) -> Option<Session> {
    let name = name_of(&console)?;
    let game = Game { name, tabs: TABS };
    let log_error = |error: &str| eprintln!("{error}");
    match Sender::start(port, game, console.process, log_error) {
        Ok(sender) => {
            println!("Reading {name}.");
            Some(Session {
                console,
                name,
                sender,
                follower: Follower::default(),
                lists: Vec::new(),
            })
        }
        Err(error) => {
            eprintln!("Could not start the thread that sends text: {error}");
            None
        }
    }
}

impl Session {
    fn tick(&mut self, is_search: bool) {
        if is_search {
            self.follower.search(&self.console);
        }
        for (place, text) in self.follower.read(&self.console) {
            match place {
                // All pictures of a battle would look the same.
                Place::Battle => self.sender.send(BATTLE, text),
                // People say the same again if the player talks to them again.
                Place::Elsewhere => self.sender.show_once(DIALOGUE, text),
            }
        }
        // After the question that the answers belong to.
        if is_search {
            self.read_answers();
        }
    }

    fn read_answers(&mut self) {
        let lists = list::find(self.follower.memory());
        for list in &lists {
            let is_new = !self.lists.iter().any(|old| old.options == list.options);
            if is_new && !list.is_shop {
                let answers: Vec<_> = list
                    .options
                    .iter()
                    .map(|text| format!("• {text}"))
                    .collect();
                self.sender.show_once(DIALOGUE, answers.join("\n"));
            }
        }
        self.lists = lists;
    }

    /// Sends the description of what is selected.
    fn describe(&mut self) {
        self.follower.search(&self.console);
        let memory = self.follower.memory();
        let language = screen::language(memory);
        let text = self.console.card().and_then(|card| {
            let thing = screen::selected(memory).or_else(|| {
                let shop = list::find(memory).into_iter().find(|list| list.is_shop)?;
                card::on_sale(&card, &shop.options[shop.selected], language)
            })?;
            card::describe(&card, thing, language)
        });
        match text {
            Some(text) => self.sender.send(DESCRIPTIONS, text),
            None => println!("No item, move or ability is selected."),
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
                .map(|options| options.port)
        };
        assert_eq!(options(&[]), Ok(7373));
        assert_eq!(options(&["--port", "8000", "--key", "F2"]), Ok(8000));
        for wrong in [
            &["--port"][..],
            &["--port", "0"],
            &["--port", "a"],
            &["--key"],
            &["--key", "Shift"],
            &["8000"],
        ] {
            assert!(options(wrong).is_err(), "{wrong:?}");
        }
    }
}
