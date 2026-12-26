//! Cleans up the text of the game.

/// Removes marks such as `<COLOR ff0000>` and the white space around the text.
pub fn clean(text: &str) -> String {
    let mut cleaned = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        cleaned.push_str(&rest[..start]);
        rest = &rest[start..];
        match mark_length(rest) {
            Some(length) => rest = &rest[length..],
            None => {
                cleaned.push('<');
                rest = &rest[1..];
            }
        }
    }
    cleaned.push_str(rest);
    cleaned.replace('\r', "").trim().to_owned()
}

/// The length of the mark at the start of `text`, if there is one.
fn mark_length(text: &str) -> Option<usize> {
    let name = text.strip_prefix('<')?;
    let name = name.strip_prefix('/').unwrap_or(name);
    if !name.starts_with(|first: char| first.is_ascii_alphabetic()) {
        return None;
    }
    let end = text.find('>')?;
    (!text[1..end].contains(['<', '\n'])).then_some(end + 1)
}

/// A part of a text that is shown on its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub text: String,
    /// The seconds between the turn of the page and the moment it appears.
    pub delay: f32,
}

/// Splits a text at `<PAGE>`. Marks such as `<TIME 0.5,2>` at the start say when
/// each page appears and disappears. The engine turns a page when the one before
/// it disappears, even if there is a pause between them.
pub fn pages(text: &str) -> Vec<Page> {
    let mut times = text.split("<TIME ").skip(1).map(|rest| {
        let (time, _) = rest.split_once('>')?;
        let (start, end) = time.split_once(',')?;
        Some((start.trim().parse().ok()?, end.trim().parse().ok()?))
    });
    let mut turned = 0.0;
    text.split("<PAGE>")
        .map(|page| {
            let (start, end) = times.next().flatten().unwrap_or((turned, turned));
            let delay = f32::max(start - turned, 0.0);
            turned = end;
            Page {
                text: clean(page),
                delay,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_marks() {
        assert_eq!(clean("<COLOR ff0000>赤い</COLOR>鍵"), "赤い鍵");
        assert_eq!(
            clean("<CENTER>題名</CENTER>\r\n\r\n本文\r\n"),
            "題名\n\n本文"
        );
        assert_eq!(clean("<ICON DECIDE>"), "");
    }

    #[test]
    fn keeps_other_signs() {
        for text in ["1 < 2 > 0", "<3", "a <b", "<<", "<a\nb>"] {
            assert_eq!(clean(text), text);
        }
    }

    #[test]
    fn splits_pages() {
        let page = |text: &str, delay| Page {
            text: text.to_owned(),
            delay,
        };
        assert_eq!(pages("一つ"), [page("一つ", 0.0)]);
        assert_eq!(
            pages("<TIME 0.5,2><TIME 2,3><TIME 4.25,5>一つ<PAGE>\r\n二つ<PAGE>三つ<PAGE>四つ"),
            [
                page("一つ", 0.5),
                page("二つ", 0.0),
                page("三つ", 1.25),
                page("四つ", 0.0)
            ]
        );
    }
}
