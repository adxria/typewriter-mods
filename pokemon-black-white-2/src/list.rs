//! Lists to choose from: the answers to a question, or what a shop sells.

use crate::{
    heap,
    memory::{half, pointer, whole_message, word},
    text,
};

const FILE: &str = "bmp_menulist.c";

// A list: a pointer to its options, how many there are, and where the cursor is.
const COUNT: usize = 0xC;
const LOOK: usize = 0x16;
const TOP: usize = 0x40;
const ROW: usize = 0x42;
const SIZE: usize = 0x44;
/// The list marks a row instead of showing a cursor. Only shops do that.
const HAS_NO_CURSOR: u16 = 0x8000;
/// An option: a pointer to its text and its value.
const OPTION: usize = 8;
const MOST_OPTIONS: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    pub options: Vec<String>,
    /// The number of the option at the cursor.
    pub selected: usize,
    pub is_shop: bool,
}

/// Returns the lists that are open.
pub fn find(memory: &[u8]) -> Vec<List> {
    heap::blocks(memory, FILE)
        .into_iter()
        .filter_map(|offset| read(memory, offset))
        .collect()
}

fn read(memory: &[u8], offset: usize) -> Option<List> {
    let list = memory.get(offset..offset + SIZE)?;
    let count = usize::from(half(list, COUNT));
    if !(1..=MOST_OPTIONS).contains(&count) {
        return None;
    }
    let start = pointer(word(list, 0))?;
    let options = memory
        .get(start..start + count * OPTION)?
        .as_chunks::<OPTION>()
        .0
        .iter()
        .map(|option| {
            let message = whole_message(&memory, word(option, 0))?;
            Some(text::whole(&message))
        })
        .collect::<Option<Vec<_>>>()?;
    let selected = usize::from(half(list, TOP)) + usize::from(half(list, ROW));
    (selected < count).then_some(List {
        options,
        selected,
        is_shop: half(list, LOOK) & HAS_NO_CURSOR != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        heap::tests::mark,
        memory::tests::{address, put, put_half, put_message},
    };

    #[test]
    fn reads_open_lists() {
        let mut memory = vec![0; 0x1000];
        mark(&mut memory, 0x100, FILE);
        put(&mut memory, 0x100, &[address(0x200)]);
        put_half(&mut memory, 0x100 + COUNT, 3);
        put_half(&mut memory, 0x100 + TOP, 1);
        put_half(&mut memory, 0x100 + ROW, 1);
        for (index, text) in ["はい", "いいえ", "やめる"].into_iter().enumerate() {
            let message = 0x300 + 0x40 * index;
            put(&mut memory, 0x200 + OPTION * index, &[address(message), 0]);
            put_message(&mut memory, message, text);
        }
        let list = List {
            options: ["はい", "いいえ", "やめる"].map(str::to_owned).into(),
            selected: 2,
            is_shop: false,
        };
        assert_eq!(find(&memory), [list]);
        put_half(&mut memory, 0x100 + LOOK, HAS_NO_CURSOR);
        assert!(find(&memory)[0].is_shop);
        // The game removes the marks of the texts when it closes a list.
        put(&mut memory, 0x300 + 4, &[0]);
        assert_eq!(find(&memory), []);
    }

    #[test]
    fn survives_broken_lists() {
        let mut memory = vec![0; 0x200];
        mark(&mut memory, 0x100, FILE);
        for (start, count) in [(0, 1), (0x100, 0), (0x1FC, 1000), (0x3F_FFFC, 2)] {
            put(&mut memory, 0x100, &[address(start)]);
            put_half(&mut memory, 0x100 + COUNT, count);
            assert_eq!(find(&memory), []);
        }
    }
}
