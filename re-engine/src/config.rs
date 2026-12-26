//! The settings file next to the mod.

use std::{env, fs, io::ErrorKind, path::PathBuf};

use crate::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// The port of typewriter.
    pub port: u16,
    /// The virtual key code of the key that sends the selected item.
    pub key: u16,
}

impl Config {
    /// Reads `name` from REFramework's plugin folder. Without the file, the
    /// defaults apply.
    pub fn load(name: &str, defaults: Self) -> Result<Self> {
        let path = folder()?.join(name);
        match fs::read_to_string(path) {
            Ok(content) => defaults.with(&content),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(defaults),
            Err(error) => Err(format!("could not read the file: {error}")),
        }
        .map_err(|error| format!("{name}: {error}"))
    }

    /// Replaces the settings that `content` names. The file is a small part of
    /// TOML: names with numbers or quoted words, and comments.
    fn with(mut self, content: &str) -> Result<Self> {
        // Some editors put an invisible mark at the start.
        for line in content.trim_start_matches('\u{feff}').lines() {
            let line = line.split('#').next().unwrap_or_default().trim();
            if line.is_empty() {
                continue;
            }
            let (name, value) = line
                .split_once('=')
                .ok_or_else(|| format!("\"{line}\" has no ="))?;
            let value = value.trim();
            match name.trim() {
                "port" => {
                    self.port = value
                        .parse()
                        .ok()
                        .filter(|port| *port != 0)
                        .ok_or("port must be a number from 1 to 65535")?;
                }
                "key" => {
                    self.key = key_code(value.trim_matches('"')).ok_or_else(|| {
                        format!("key {value} is not a letter, a digit or F1 to F24")
                    })?;
                }
                other => return Err(format!("there is no setting named {other}")),
            }
        }
        Ok(self)
    }
}

fn folder() -> Result<PathBuf> {
    let game = env::current_exe().map_err(|error| error.to_string())?;
    let folder = game.parent().ok_or("the game has no folder")?;
    Ok(folder.join("reframework").join("plugins"))
}

/// The virtual key code for a letter, a digit or F1 to F24.
fn key_code(name: &str) -> Option<u16> {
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

    const DEFAULTS: Config = Config {
        port: 7373,
        key: b'T' as u16,
    };

    #[test]
    fn missing_settings_keep_the_default() {
        assert_eq!(DEFAULTS.with("").unwrap(), DEFAULTS);
        let config = DEFAULTS
            .with("\u{feff}# comment\n\nport = 8000 # why\n")
            .unwrap();
        assert_eq!(
            config,
            Config {
                port: 8000,
                ..DEFAULTS
            }
        );
    }

    #[test]
    fn reads_keys() {
        let key = |text: &str| DEFAULTS.with(text).map(|config| config.key);
        assert_eq!(key("key = \"g\""), Ok(0x47));
        assert_eq!(key("key = \"5\""), Ok(0x35));
        assert_eq!(key("key = \"F1\""), Ok(0x70));
        assert_eq!(key("key = \"F24\""), Ok(0x87));
        for wrong in ["key = \"F25\"", "key = \"\"", "key = \"Shift\"", "key"] {
            assert!(key(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn explains_mistakes() {
        for wrong in ["port = 0", "port = 70000", "port = \"a\"", "color = 1"] {
            assert!(DEFAULTS.with(wrong).is_err(), "{wrong}");
        }
    }
}
