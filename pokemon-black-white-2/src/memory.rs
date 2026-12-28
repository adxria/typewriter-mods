//! The memory of the console and how the games keep messages in it.

use crate::text::END;

/// The size of the console's memory.
pub const MEMORY: usize = 0x40_0000;
/// The address of its start for the game.
pub const START: u32 = 0x0200_0000;

/// Stands before the text of every message, after its length.
pub const MARK: [u8; 4] = 0xB6F8_D2EC_u32.to_le_bytes();
/// More than the longest message has, in bytes.
const LONGEST: usize = 0x2000;

pub trait Memory {
    /// Returns whether all of `buffer` has been read.
    fn read(&self, offset: usize, buffer: &mut [u8]) -> bool;
}

/// Reads the message around `address`, and which of its characters is there.
pub fn message(memory: &impl Memory, address: u32) -> Option<(Vec<u16>, usize)> {
    let end = usize::try_from(address.checked_sub(START)?).ok()?;
    if end >= MEMORY || end % 2 != 0 {
        return None;
    }
    let mut before = vec![0; end.min(LONGEST)];
    let start = end - before.len();
    if !memory.read(start, &mut before) {
        return None;
    }
    // The nearest mark before the address, with the length in front of it.
    let mark = before.windows(4).rposition(|bytes| bytes == MARK)?;
    let length = usize::from(half(&before, mark.checked_sub(2)?));
    let first = start + mark + MARK.len();
    let position = (end - first) / 2;
    if position > length || 2 * length > LONGEST {
        return None;
    }
    let mut bytes = vec![0; 2 * (length + 1)];
    if !memory.read(first, &mut bytes) || half(&bytes, 2 * length) != END {
        return None;
    }
    let message = (0..length).map(|index| half(&bytes, 2 * index)).collect();
    Some((message, position))
}

/// Reads the message that a pointer to its start leads to.
pub fn whole_message(memory: &impl Memory, address: u32) -> Option<Vec<u16>> {
    // The size, the length and the mark come first.
    let start = pointer(address)?;
    let mut mark = [0; 4];
    if !memory.read(start + 4, &mut mark) || mark != MARK {
        return None;
    }
    let (message, _) = message(memory, address + 8)?;
    Some(message)
}

/// Turns an address of the game into an offset, if it points to something in the
/// memory.
pub fn pointer(address: u32) -> Option<usize> {
    let offset = usize::try_from(address.checked_sub(START)?).ok()?;
    (offset != 0 && offset < MEMORY && offset % 4 == 0).then_some(offset)
}

pub fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

pub fn half(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

impl Memory for &[u8] {
    fn read(&self, offset: usize, buffer: &mut [u8]) -> bool {
        let bytes = self.get(offset..offset + buffer.len());
        bytes.map(|bytes| buffer.copy_from_slice(bytes)).is_some()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn address(offset: usize) -> u32 {
        START + offset as u32
    }

    pub fn put(memory: &mut [u8], offset: usize, values: &[u32]) {
        for (index, value) in values.iter().enumerate() {
            memory[offset + 4 * index..][..4].copy_from_slice(&value.to_le_bytes());
        }
    }

    pub fn put_half(memory: &mut [u8], offset: usize, value: u16) {
        memory[offset..][..2].copy_from_slice(&value.to_le_bytes());
    }

    pub fn put_message(memory: &mut [u8], offset: usize, text: &str) {
        put_units(memory, offset, &text.encode_utf16().collect::<Vec<_>>());
    }

    /// Writes a message with its size, length and mark.
    pub fn put_units(memory: &mut [u8], offset: usize, units: &[u16]) {
        put_half(memory, offset + 2, units.len() as u16);
        memory[offset + 4..][..4].copy_from_slice(&MARK);
        for (index, unit) in units.iter().chain(&[END]).enumerate() {
            put_half(memory, offset + 8 + 2 * index, *unit);
        }
    }
}
