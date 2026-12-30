//! Reads values from the memory of the game.

/// More than the longest text has, in characters.
const LONGEST: usize = 0x4000;

pub trait Memory {
    /// Returns whether all of `buffer` has been read.
    fn read(&self, address: usize, buffer: &mut [u8]) -> bool;

    fn bytes<const LENGTH: usize>(&self, address: usize) -> Option<[u8; LENGTH]> {
        let mut bytes = [0; LENGTH];
        self.read(address, &mut bytes).then_some(bytes)
    }

    fn half(&self, address: usize) -> Option<u16> {
        self.bytes(address).map(u16::from_le_bytes)
    }

    fn word(&self, address: usize) -> Option<u32> {
        self.bytes(address).map(u32::from_le_bytes)
    }

    /// Reads an address. An empty one is `None`.
    fn pointer(&self, address: usize) -> Option<usize> {
        let pointer = usize::from_le_bytes(self.bytes(address)?);
        (pointer != 0).then_some(pointer)
    }

    /// Reads a string of the engine: the address of the characters, their number with
    /// the zero at the end, and the space for them.
    fn string(&self, address: usize) -> Option<String> {
        let length = usize::try_from(self.word(address + 8)?).ok()?;
        if length <= 1 {
            return Some(String::new());
        }
        if length > LONGEST {
            return None;
        }
        let mut bytes = vec![0; 2 * (length - 1)];
        if !self.read(self.pointer(address)?, &mut bytes) {
            return None;
        }
        String::from_utf16(&units(&bytes)).ok()
    }
}

/// The characters of UTF-16 in their bytes.
pub fn units(bytes: &[u8]) -> Vec<u16> {
    let (units, _) = bytes.as_chunks();
    units.iter().copied().map(u16::from_le_bytes).collect()
}
