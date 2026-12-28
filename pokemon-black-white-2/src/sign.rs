//! The window of a sign, which shows its text at once instead of typing it.

use crate::memory::{Memory, pointer, whole_message, word};

// The window: six pointers, of which the last two lead to the whole message and to
// a line of it, and the state.
const WINDOW: usize = 0x1C;
const TEXT: usize = 0x10;
const LINE: usize = 0x14;
const STATE: usize = 0x18;
/// The window is there between these: it has moved in and does not move out yet.
const FIRST_OPEN: u32 = 2;
const LAST_OPEN: u32 = 5;
const CLOSED: u32 = 7;

pub struct Sign {
    pub is_open: bool,
    pub message: Vec<u16>,
}

impl Sign {
    /// Returns nothing if there is no sign at `offset`.
    pub fn read(memory: &impl Memory, offset: usize) -> Option<Self> {
        let mut window = [0; WINDOW];
        if !memory.read(offset, &mut window) {
            return None;
        }
        let state = word(&window, STATE);
        if state > CLOSED {
            return None;
        }
        for field in (0..STATE).step_by(4) {
            pointer(word(&window, field))?;
        }
        whole_message(memory, word(&window, LINE))?;
        Some(Self {
            is_open: (FIRST_OPEN..=LAST_OPEN).contains(&state),
            message: whole_message(memory, word(&window, TEXT))?,
        })
    }
}
