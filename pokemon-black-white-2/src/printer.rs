//! Finds the printers of the game, which type messages letter by letter, and signs.
//!
//! The game makes a new printer for each message, somewhere in its memory, so there
//! are no fixed addresses. A printer is known by its shape: its fields point to a
//! task that points back, and into a message that starts with a mark. That is the
//! same in every version of the games.

use std::collections::BTreeMap;

use crate::{
    memory::{MEMORY, Memory, message, pointer, word},
    sign::Sign,
    text,
};

// A printer: its state, how the page continues, the window, its picture, the task
// and the position in the message.
const PRINTER: usize = 0x18;
const TASK: usize = 0x10;
const POSITION: usize = 0x14;
/// The printer waits for the player.
const WAITING: u32 = 1;
const FINISHED: u32 = 2;

// A task: its manager, two neighbours, its priority, its data and its function.
// The data follows the task if there is no pointer to it.
const TASK_SIZE: usize = 0x18;
const DATA: usize = 0x10;
/// How many tasks the manager has and how large their data can be, in a battle.
const BATTLE: [u32; 2] = [0x40, 0x80];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Battle,
    Elsewhere,
}

/// What a printer is doing at the moment.
struct Printer {
    has_typed: bool,
    place: Place,
    /// The whole message, also the part that is not on the screen yet.
    message: Vec<u16>,
    position: usize,
}

struct Followed {
    message: Vec<u16>,
    position: usize,
    /// The text up to here has been sent.
    sent: usize,
}

/// Follows the printers and returns each text once.
#[derive(Default)]
pub struct Follower {
    printers: BTreeMap<usize, Followed>,
    /// Whether the text of each sign has been sent.
    signs: BTreeMap<usize, bool>,
    memory: Vec<u8>,
}

impl Follower {
    /// The whole memory as it was at the last search.
    pub fn memory(&self) -> &[u8] {
        &self.memory
    }

    /// Looks for new printers and signs in the whole memory.
    pub fn search(&mut self, memory: &impl Memory) {
        // Printers from before the first search may be leftovers, so their text
        // counts as sent.
        let is_first = self.memory.is_empty();
        self.memory.resize(MEMORY, 0);
        if !memory.read(0, &mut self.memory) {
            return;
        }
        let memory = self.memory.as_slice();
        for offset in (0..MEMORY - PRINTER).step_by(4) {
            // Almost everything ends here, so this has to be fast.
            if word(memory, offset) > FINISHED {
                if !self.signs.contains_key(&offset) && Sign::read(&memory, offset).is_some() {
                    self.signs.insert(offset, is_first);
                }
                continue;
            }
            if self.printers.contains_key(&offset) {
                continue;
            }
            if let Some(printer) = Printer::read(&memory, offset) {
                let sent = if is_first && printer.has_typed {
                    printer.position
                } else {
                    printer.part_start()
                };
                self.printers.insert(
                    offset,
                    Followed {
                        message: printer.message,
                        position: printer.position,
                        sent,
                    },
                );
            }
        }
    }

    /// Returns the texts that have appeared since the last time. A text that needs
    /// more than one page is returned as a whole after its first page.
    pub fn read(&mut self, memory: &impl Memory) -> Vec<(Place, String)> {
        let mut texts = Vec::new();
        self.printers.retain(|&offset, followed| {
            let Some(printer) = Printer::read(memory, offset) else {
                return false;
            };
            if printer.message != followed.message || printer.position < followed.position {
                followed.sent = 0;
                followed.message.clone_from(&printer.message);
            }
            followed.position = printer.position;
            if printer.has_typed && printer.position > followed.sent {
                for (end, text) in text::parts(&printer.message) {
                    if end > followed.sent {
                        followed.sent = end;
                        if !text.is_empty() {
                            texts.push((printer.place, text));
                        }
                    }
                    if end >= printer.position {
                        break;
                    }
                }
            }
            true
        });
        self.signs.retain(|&offset, is_sent| {
            let Some(sign) = Sign::read(memory, offset) else {
                return false;
            };
            if !sign.is_open {
                *is_sent = false;
            } else if !*is_sent {
                *is_sent = true;
                let parts = text::parts(&sign.message).into_iter();
                texts.extend(parts.map(|(_, text)| (Place::Elsewhere, text)));
            }
            true
        });
        texts
    }
}

impl Printer {
    /// Returns nothing if there is no printer at `offset`.
    fn read(memory: &impl Memory, offset: usize) -> Option<Self> {
        let mut printer = [0; PRINTER];
        if !memory.read(offset, &mut printer) {
            return None;
        }
        let state = word(&printer, 0);
        if state > FINISHED || word(&printer, 4) > 1 {
            return None;
        }
        // The window and its picture.
        pointer(word(&printer, 8))?;
        pointer(word(&printer, 12))?;
        let place = place(memory, pointer(word(&printer, TASK))?, offset)?;
        let (message, position) = message(memory, word(&printer, POSITION))?;
        Some(Self {
            has_typed: state == WAITING || state == FINISHED,
            place,
            message,
            position,
        })
    }

    /// Where the part starts that the printer is typing.
    fn part_start(&self) -> usize {
        let mut start = 0;
        for (end, _) in text::parts(&self.message) {
            if end >= self.position {
                break;
            }
            start = end;
        }
        start
    }
}

/// Checks that the task belongs to the printer.
fn place(memory: &impl Memory, task: usize, printer: usize) -> Option<Place> {
    let mut fields = [0; TASK_SIZE];
    if !memory.read(task, &mut fields) {
        return None;
    }
    let data = match word(&fields, DATA) {
        0 => task + TASK_SIZE,
        data => pointer(data)?,
    };
    if data != printer {
        return None;
    }
    let mut manager = [0; 8];
    if !memory.read(pointer(word(&fields, 0))?, &mut manager) {
        return None;
    }
    Some(if [word(&manager, 0), word(&manager, 4)] == BATTLE {
        Place::Battle
    } else {
        Place::Elsewhere
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::tests::{address, put, put_units};

    const AT: usize = 0x1000;
    const TASK_AT: usize = 0x2000;
    const MANAGER_AT: usize = 0x3000;
    const MESSAGE_AT: usize = 0x4000;
    const TEXT_AT: usize = MESSAGE_AT + 8;

    struct Fake(Vec<u8>);

    impl Fake {
        fn new() -> Self {
            Self(vec![0; MEMORY])
        }

        fn write(&mut self, message: &[u16]) {
            put_units(&mut self.0, MESSAGE_AT, message);
        }

        fn print(&mut self, state: u32, position: usize) {
            let text = address(TEXT_AT + 2 * position);
            put(
                &mut self.0,
                AT,
                &[state, 1, address(8), address(8), address(TASK_AT), text],
            );
            put(
                &mut self.0,
                TASK_AT,
                &[address(MANAGER_AT), 0, 0, 0, address(AT), 0],
            );
        }

        fn step(&self, follower: &mut Follower) -> Vec<(Place, String)> {
            let memory = self.0.as_slice();
            follower.search(&memory);
            follower.read(&memory)
        }
    }

    /// Two parts. The first has two pages, which end at 5 and 10.
    fn units() -> Vec<u16> {
        let mut units: Vec<u16> = "a".encode_utf16().collect();
        units.extend([0xF000, 0xBE00, 0, 0xFFFE, u16::from(b'b')]);
        units.extend([0xF000, 0xBE01, 0, 0xFFFE, u16::from(b'c')]);
        units
    }

    fn elsewhere(text: &str) -> Vec<(Place, String)> {
        vec![(Place::Elsewhere, text.to_owned())]
    }

    #[test]
    fn returns_each_text_once() {
        let mut fake = Fake::new();
        let mut follower = Follower::default();
        assert_eq!(fake.step(&mut follower), []);
        fake.write(&units());
        fake.print(0, 1);
        assert_eq!(fake.step(&mut follower), []);
        fake.print(WAITING, 5);
        assert_eq!(fake.step(&mut follower), elsewhere("a\nb"));
        fake.print(WAITING, 10);
        assert_eq!(fake.step(&mut follower), []);
        fake.print(0, 10);
        assert_eq!(fake.step(&mut follower), []);
        fake.print(FINISHED, 11);
        assert_eq!(fake.step(&mut follower), elsewhere("c"));
        assert_eq!(fake.step(&mut follower), []);
        // The same message again.
        fake.print(0, 0);
        assert_eq!(fake.step(&mut follower), []);
        fake.print(WAITING, 5);
        assert_eq!(fake.step(&mut follower), elsewhere("a\nb"));
    }

    #[test]
    fn catches_up_with_missed_pages() {
        let mut fake = Fake::new();
        let mut follower = Follower::default();
        fake.write(&units());
        fake.print(0, 0);
        fake.step(&mut follower);
        fake.print(FINISHED, 11);
        let texts = fake.step(&mut follower);
        assert_eq!(texts, [elsewhere("a\nb"), elsewhere("c")].concat());
    }

    #[test]
    fn ignores_leftovers() {
        let mut fake = Fake::new();
        let mut follower = Follower::default();
        fake.write(&units());
        fake.print(FINISHED, 11);
        assert_eq!(fake.step(&mut follower), []);
        // A deleted printer has no task.
        put(&mut fake.0, AT + TASK, &[0]);
        assert_eq!(fake.step(&mut follower), []);
        assert!(follower.printers.is_empty());
    }

    #[test]
    fn reads_signs_whenever_they_open() {
        const SIGN_AT: usize = 0x5000;
        let mut fake = Fake::new();
        let mut follower = Follower::default();
        fake.step(&mut follower);
        fake.write(&[u16::from(b'a')]);
        let [other, text] = [8, MESSAGE_AT].map(address);
        let mut show = |state| {
            put(
                &mut fake.0,
                SIGN_AT,
                &[other, other, other, other, text, text, state],
            );
            fake.step(&mut follower)
        };
        assert_eq!(show(1), []);
        assert_eq!(show(5), elsewhere("a"));
        assert_eq!(show(5), []);
        assert_eq!(show(6), []);
        assert_eq!(show(5), elsewhere("a"));
    }

    #[test]
    fn knows_battles() {
        let mut fake = Fake::new();
        let mut follower = Follower::default();
        fake.step(&mut follower);
        fake.write(&[u16::from(b'a')]);
        put(&mut fake.0, MANAGER_AT, &BATTLE);
        fake.print(FINISHED, 1);
        let texts = fake.step(&mut follower);
        assert_eq!(texts, [(Place::Battle, "a".to_owned())]);
    }
}
