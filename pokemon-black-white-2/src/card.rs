//! The names and descriptions on the game card.

use crate::{
    memory::{Memory, half, word},
    text::{self, END},
};

/// Where the card says at which positions its table of names and its table of files
/// are.
const NAMES: usize = 0x40;
const FILES: usize = 0x48;
/// The number of the topmost folder.
const ROOT: u16 = 0xF000;
/// The file with the texts of the games, apart from the dialogue.
const TEXTS: [&str; 4] = ["a", "0", "0", "2"];

/// Where a kind of thing has its texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    names: usize,
    descriptions: usize,
}

pub const ITEM: Kind = Kind {
    names: 64,
    descriptions: 63,
};
pub const MOVE: Kind = Kind {
    names: 403,
    descriptions: 402,
};
pub const ABILITY: Kind = Kind {
    names: 374,
    descriptions: 375,
};

/// Something with a name and a description, by its kind and number.
pub type Thing = (Kind, usize);

/// Reads the name and the description of a thing. The Japanese games have both in
/// two languages: with kana only, and with kanji.
pub fn describe(card: &impl Memory, (kind, number): Thing, language: usize) -> Option<String> {
    let texts = texts(card)?;
    let name = Texts::open(card, texts, kind.names, language)?.get(number)?;
    let description = Texts::open(card, texts, kind.descriptions, language)?.get(number)?;
    let is_real = !name.is_empty() && !description.is_empty();
    is_real.then(|| format!("{name}\n{description}"))
}

/// Finds what a row of a shop sells: an item, or a move, which may have the number of
/// its machine in front.
pub fn on_sale(card: &impl Memory, row: &str, language: usize) -> Option<Thing> {
    let texts = texts(card)?;
    // The first name of each kind stands for nothing.
    let items = Texts::open(card, texts, ITEM.names, language)?;
    if let Some(item) = (1..items.count).find(|&item| items.get(item).as_deref() == Some(row)) {
        return Some((ITEM, item));
    }
    let moves = Texts::open(card, texts, MOVE.names, language)?;
    (1..moves.count)
        .filter_map(|number| Some((moves.get(number)?, number)))
        .filter(|(name, _)| !name.is_empty() && row.ends_with(name))
        .max_by_key(|(name, _)| name.len())
        .map(|(_, number)| (MOVE, number))
}

/// Finds where the file with the texts starts.
fn texts(card: &impl Memory) -> Option<usize> {
    let names = read_word(card, NAMES)?;
    let mut entry = ROOT;
    for name in TEXTS {
        entry = find(card, names, entry, name)?;
    }
    read_word(card, read_word(card, FILES)? + 8 * usize::from(entry))
}

/// Finds a file or a folder in a folder.
fn find(card: &impl Memory, names: usize, folder: u16, wanted: &str) -> Option<u16> {
    let folder = names + 8 * usize::from(folder.checked_sub(ROOT)?);
    let mut position = names + read_word(card, folder)?;
    let mut file = read_half(card, folder + 4)?;
    loop {
        let [length] = bytes(card, position)?;
        let is_folder = length & 0x80 != 0;
        let length = usize::from(length & 0x7F);
        if length == 0 {
            return None;
        }
        let mut name = vec![0; length];
        if !card.read(position + 1, &mut name) {
            return None;
        }
        position += 1 + length;
        let is_wanted = name == wanted.as_bytes();
        if is_folder {
            if is_wanted {
                return read_half(card, position);
            }
            position += 2;
        } else {
            if is_wanted {
                return Some(file);
            }
            file += 1;
        }
    }
}

/// The texts of one kind in one language.
struct Texts<'a, M> {
    card: &'a M,
    start: usize,
    count: usize,
}

impl<'a, M: Memory> Texts<'a, M> {
    fn open(card: &'a M, archive: usize, number: usize, language: usize) -> Option<Self> {
        // The archive has a header and three parts: where its files are, their names,
        // and the files.
        let table = archive + 0x10;
        if number >= read_half(card, table + 8)?.into() {
            return None;
        }
        let names = table + read_word(card, table + 4)?;
        let files = names + read_word(card, names + 4)? + 8;
        let file = files + read_word(card, table + 0xC + 8 * number)?;
        if language >= read_half(card, file)?.into() {
            return None;
        }
        Some(Self {
            card,
            start: file + read_word(card, file + 0xC + 4 * language)?,
            count: read_half(card, file + 2)?.into(),
        })
    }

    fn get(&self, number: usize) -> Option<String> {
        if number >= self.count {
            return None;
        }
        let entry = self.start + 4 + 8 * number;
        let position = self.start + read_word(self.card, entry)?;
        let length = usize::from(read_half(self.card, entry + 4)?);
        let mut bytes = vec![0; 2 * length];
        if !self.card.read(position, &mut bytes) {
            return None;
        }
        // The game hides its texts with a key that depends on the number.
        let mut key = (number as u16).wrapping_add(3).wrapping_mul(0x2983);
        let message: Vec<_> = (0..length)
            .map(|index| {
                let unit = half(&bytes, 2 * index) ^ key;
                key = key.rotate_left(3);
                unit
            })
            .take_while(|unit| *unit != END)
            .collect();
        Some(text::whole(&message))
    }
}

fn read_word(card: &impl Memory, offset: usize) -> Option<usize> {
    usize::try_from(word(&bytes::<4>(card, offset)?, 0)).ok()
}

fn read_half(card: &impl Memory, offset: usize) -> Option<u16> {
    Some(half(&bytes::<2>(card, offset)?, 0))
}

fn bytes<const SIZE: usize>(card: &impl Memory, offset: usize) -> Option<[u8; SIZE]> {
    let mut bytes = [0; SIZE];
    card.read(offset, &mut bytes).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::tests::{put, put_half};

    const FOLDERS_AT: usize = 0x100;
    const FILES_AT: usize = 0x200;
    const ARCHIVE_AT: usize = 0x400;

    /// Writes a file with one text in each of two languages.
    fn put_texts(card: &mut [u8], file: usize, texts: [&str; 2]) {
        put(card, file, &[2 | 2 << 16, 0, 0, 0x20, 0x90]);
        for (start, text) in [0x20, 0x90].into_iter().zip(texts) {
            // The second of two texts.
            let units: Vec<_> = text.encode_utf16().chain([END]).collect();
            put(card, file + start + 4 + 8, &[0x14, units.len() as u32]);
            let mut key = 4_u16.wrapping_mul(0x2983);
            for (index, unit) in units.iter().enumerate() {
                put_half(card, file + start + 0x14 + 2 * index, unit ^ key);
                key = key.rotate_left(3);
            }
        }
    }

    fn card() -> Vec<u8> {
        let mut card = vec![0; 0x4000];
        put(&mut card, NAMES, &[FOLDERS_AT as u32, 0, FILES_AT as u32]);
        // The folders a, a/0 and a/0/0, with a file in front of the wanted one.
        for (folder, (first_file, entries)) in [
            (0, b"\x81a\x01\xF0\0".as_slice()),
            (0, b"\x810\x02\xF0\0"),
            (0, b"\x810\x03\xF0\0"),
            (4, b"\x011\x012\0"),
        ]
        .into_iter()
        .enumerate()
        {
            let position = 0x40 + 0x10 * folder;
            put(
                &mut card,
                FOLDERS_AT + 8 * folder,
                &[position as u32, first_file],
            );
            card[FOLDERS_AT + position..][..entries.len()].copy_from_slice(entries);
        }
        put(&mut card, FILES_AT + 8 * 5, &[ARCHIVE_AT as u32]);
        // The archive: a table of the files, no names, and the files.
        let table = ARCHIVE_AT + 0x10;
        let size = 0xC + 8 * 404;
        put(&mut card, table, &[0, size as u32, 404]);
        put(&mut card, table + size, &[0, 8]);
        let files = table + size + 8 + 8;
        put(&mut card, table + 0xC + 8 * 63, &[0]);
        put(&mut card, table + 0xC + 8 * 64, &[0x200]);
        put(&mut card, table + 0xC + 8 * 403, &[0x400]);
        put_texts(&mut card, files + 0x400, ["たいあたり", "たいあたり"]);
        put_texts(&mut card, files, ["くすり。", "薬。"]);
        put_texts(&mut card, files + 0x200, ["キズぐすり", "キズぐすり"]);
        card
    }

    #[test]
    fn reads_names_and_descriptions() {
        let card = card();
        let card = card.as_slice();
        let describe = |number, language| describe(&card, (ITEM, number), language);
        assert_eq!(describe(1, 0).as_deref(), Some("キズぐすり\nくすり。"));
        assert_eq!(describe(1, 1).as_deref(), Some("キズぐすり\n薬。"));
        assert_eq!(describe(2, 0), None);
        assert_eq!(describe(1, 2), None);
        assert_eq!(on_sale(&card, "キズぐすり", 1), Some((ITEM, 1)));
        assert_eq!(on_sale(&card, "０１　たいあたり", 1), Some((MOVE, 1)));
        assert_eq!(on_sale(&card, "やめる", 1), None);
    }

    #[test]
    fn survives_other_cards() {
        for card in [&[][..], &[0; 0x4000], &[0xFF; 0x4000]] {
            assert_eq!(describe(&card, (ITEM, 1), 0), None);
        }
    }
}
