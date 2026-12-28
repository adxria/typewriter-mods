//! What the games write into their messages.
//!
//! A message is UTF-16 with commands: [`COMMAND`], the kind of command, the number
//! of its parameters, and the parameters.

pub const END: u16 = 0xFFFF;
const NEW_LINE: u16 = 0xFFFE;
const COMMAND: u16 = 0xF000;
/// Waits for the player and clears the window. The other command that waits only
/// moves the text up by a line, usually in the middle of a sentence.
const NEXT_PAGE: u16 = 0xBE01;

/// Splits a message where the window is cleared, so that no sentence is cut in two.
/// Returns the end of each part, which includes the command, and its text.
pub fn parts(message: &[u16]) -> Vec<(usize, String)> {
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut units = message.iter().copied().enumerate();
    while let Some((index, unit)) = units.next() {
        match unit {
            END => break,
            NEW_LINE => text.push('\n'),
            COMMAND => {
                let kind = units.next().map(|(_, kind)| kind);
                let parameters = units.next().map_or(0, |(_, count)| usize::from(count));
                if parameters > 0 {
                    units.nth(parameters - 1);
                }
                if kind == Some(NEXT_PAGE) {
                    // The printer goes on after the new line that follows.
                    let end = index + 3 + parameters;
                    let is_new_line = message.get(end) == Some(&NEW_LINE);
                    parts.push((end + usize::from(is_new_line), tidy(&text)));
                    text.clear();
                    if is_new_line {
                        units.next();
                    }
                }
            }
            // Symbols that the games' own font has in the place of others.
            0x246D => text.push('♂'),
            0x246E => text.push('♀'),
            0x2486 => text.push_str("PK"),
            0x2487 => text.push_str("MN"),
            unit => text.push(char::from_u32(unit.into()).unwrap_or('\u{FFFD}')),
        }
    }
    parts.push((message.len(), tidy(&text)));
    parts
}

/// The text of a message that is on the screen as a whole.
pub fn whole(message: &[u16]) -> String {
    let parts: Vec<_> = parts(message).into_iter().map(|(_, text)| text).collect();
    tidy(&parts.join("\n"))
}

/// Removes empty lines and the spaces at the ends of the others.
fn tidy(text: &str) -> String {
    let lines: Vec<_> = text
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(parts: &[&[u16]]) -> Vec<u16> {
        parts.concat()
    }

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn splits_only_where_the_window_is_cleared() {
        let message = message(&[
            &units("一行目　"),
            &[NEW_LINE],
            &units("二行目"),
            &[COMMAND, 0xBE00, 0, NEW_LINE],
            &units("三行目"),
            &[COMMAND, NEXT_PAGE, 0, NEW_LINE],
            &units("次"),
        ]);
        assert_eq!(
            parts(&message),
            [
                (19, "一行目\n二行目\n三行目".to_owned()),
                (20, "次".to_owned())
            ]
        );
    }

    #[test]
    fn leaves_commands_out() {
        let message = message(&[
            &[COMMAND, 0xFF00, 1, 2],
            &units("a"),
            &[COMMAND, 0xBD02, 0],
            &units("b"),
            &[0x246D, 0x2486, 0x2487, END],
            &units("old"),
        ]);
        assert_eq!(parts(&message), [(message.len(), "ab♂PKMN".to_owned())]);
    }

    #[test]
    fn survives_broken_messages() {
        for broken in [
            &[COMMAND][..],
            &[COMMAND, NEXT_PAGE],
            &[COMMAND, 1, 0xFFFF],
            &[0xD800],
        ] {
            assert!(!parts(broken).is_empty());
        }
        assert_eq!(parts(&[]), [(0, String::new())]);
    }
}
