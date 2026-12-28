//! The blocks of memory that the games take for their things.
//!
//! In front of each block stands which file of the game's source code took it. That
//! is the same in every version of the games, unlike the addresses.

use crate::memory::half;

/// The name stands this far in front of the block, and the state of the block this
/// far in front of the name.
const NAME: usize = 0x18;
const STATE: usize = 0x14;
const USED: u16 = u16::from_le_bytes(*b"DU");

/// Finds the blocks that the source file `name` took. The caller has to check what
/// is in them, because the marks of old blocks can remain.
pub fn blocks(memory: &[u8], name: &str) -> Vec<usize> {
    let name = [name.as_bytes(), &[0]].concat();
    let (first, rest) = (name[0], &name[1..]);
    (STATE..memory.len().saturating_sub(NAME))
        .step_by(4)
        .filter(|&start| memory[start] == first && memory[start + 1..].starts_with(rest))
        .filter(|&start| half(memory, start - STATE) == USED)
        .map(|start| start + NAME)
        .collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Writes the marks of a block that starts at `offset`.
    pub fn mark(memory: &mut [u8], offset: usize, name: &str) {
        let start = offset - NAME;
        memory[start - STATE..][..2].copy_from_slice(b"DU");
        memory[start..][..name.len()].copy_from_slice(name.as_bytes());
        memory[start + name.len()] = 0;
    }

    #[test]
    fn finds_only_used_blocks() {
        let mut memory = vec![0; 0x200];
        mark(&mut memory, 0x40, "a.c");
        mark(&mut memory, 0x80, "aa.c");
        mark(&mut memory, 0xC0, "a.c");
        mark(&mut memory, 0x100, "a.c");
        memory[0xC0 - NAME - STATE] = b'F';
        assert_eq!(blocks(&memory, "a.c"), [0x40, 0x100]);
    }
}
