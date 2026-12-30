//! Turns the text of the game into plain text.

/// The start of the id of a text, which the game replaces with the text.
const ID: char = '$';

/// Whether this is only the id of a text.
pub fn is_id(text: &str) -> bool {
    text.starts_with(ID)
        && text.len() > 1
        && text.chars().all(|character| character.is_ascii_graphic())
}

/// Removes colors and similar marks, and names the buttons.
pub fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        plain.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some((mark, after)) = mark(rest) else {
            plain.push('<');
            rest = &rest[1..];
            continue;
        };
        let (name, value) = mark.split_once('=').unwrap_or((mark, ""));
        match name {
            "gt" => plain.push('>'),
            "lt" => plain.push('<'),
            "nbsp" | "space" => plain.push(' '),
            "button" => {
                // The name can have options after it.
                let button = value.split(',').next().unwrap_or_default();
                plain.push('[');
                plain.push_str(button);
                plain.push(']');
            }
            _ => {}
        }
        rest = after;
    }
    plain.push_str(rest);
    let lines: Vec<_> = plain.lines().map(str::trim).collect();
    lines.join("\n").trim().to_owned()
}

/// Splits a mark such as `<color=red>` from the text behind it.
fn mark(text: &str) -> Option<(&str, &str)> {
    let (mark, rest) = text.strip_prefix('<')?.split_once('>')?;
    let name = mark.strip_prefix('/').unwrap_or(mark);
    let is_mark = name.starts_with(|first: char| first.is_ascii_alphabetic())
        && mark
            .chars()
            .all(|character| character.is_ascii_graphic() && character != '<');
    is_mark.then_some((mark, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_marks() {
        for (text, expected) in [
            ("普通の文", "普通の文"),
            ("<color=yellow>魔晄炉</color>へ行く", "魔晄炉へ行く"),
            ("<button=cross,pad>で決定", "[cross]で決定"),
            ("<icon=disc>音楽", "音楽"),
            ("一行目\r\n 二行目 \n", "一行目\n二行目"),
            ("HP<gt>50", "HP>50"),
            ("a < b > c", "a < b > c"),
            ("<3 <i>x</i>", "<3 x"),
            ("最後<", "最後<"),
            ("<color=red></color>", ""),
        ] {
            assert_eq!(plain(text), expected, "{text}");
        }
    }

    #[test]
    fn recognizes_ids() {
        assert!(is_id("$menu_partyname_0001_0002"));
        for text in ["", "$", "$100 です", "menu", "$100 left"] {
            assert!(!is_id(text), "{text}");
        }
    }
}
