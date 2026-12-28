//! The key that sends what is selected.

use std::ffi::c_void;

pub const DEFAULT: &str = "T";

#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
}

/// Notices when a key goes down.
pub struct Key {
    code: u16,
    is_down: bool,
}

impl Key {
    /// `name` is a letter, a digit or F1 to F24.
    pub fn new(name: &str) -> Option<Self> {
        let code = code(name)?;
        Some(Self {
            code,
            is_down: false,
        })
    }

    /// Returns the process whose window the key was pressed in since the last call.
    pub fn pressed(&mut self) -> Option<u32> {
        let was_down = self.is_down;
        self.is_down = unsafe { GetAsyncKeyState(self.code.into()) } < 0;
        if was_down || !self.is_down {
            return None;
        }
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
        Some(process)
    }
}

/// The virtual key code of Windows.
fn code(name: &str) -> Option<u16> {
    let name = name.to_ascii_uppercase();
    if let [key @ (b'A'..=b'Z' | b'0'..=b'9')] = name.as_bytes() {
        return Some(u16::from(*key));
    }
    let number: u16 = name.strip_prefix('F')?.parse().ok()?;
    (1..=24).contains(&number).then_some(0x6F + number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_keys() {
        assert_eq!(code("t"), Some(0x54));
        assert_eq!(code("5"), Some(0x35));
        assert_eq!(code("F1"), Some(0x70));
        assert_eq!(code("F24"), Some(0x87));
        for wrong in ["F25", "", "Shift", "é"] {
            assert_eq!(code(wrong), None, "{wrong}");
        }
    }
}
