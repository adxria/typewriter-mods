//! The screens that describe an item, a move or an ability.
//!
//! The games remove most descriptions from the memory once they are on the screen, so
//! this finds out what is selected instead.

use crate::{
    card::{ABILITY, ITEM, MOVE, Thing},
    heap,
    memory::{half, pointer, word},
};

/// The bag and the page of a Pokémon are both screens that this file starts.
const SCREEN_FILE: &str = "procsys.c";
const BATTLE_BAG_FILE: &str = "b_bag_main.c";
const TEXTS_FILE: &str = "msgdata.c";

/// Returns what is selected on the screen that is open.
pub fn selected(memory: &[u8]) -> Option<Thing> {
    let battle_bag = heap::blocks(memory, BATTLE_BAG_FILE)
        .into_iter()
        .find_map(|offset| battle_bag::selected(memory, offset));
    battle_bag.or_else(|| {
        heap::blocks(memory, SCREEN_FILE)
            .into_iter()
            .find_map(|offset| {
                bag::selected(memory, offset).or_else(|| page::shown(memory, offset))
            })
    })
}

/// Returns which of its languages the game uses: the Japanese games have one with
/// kana only and one with kanji.
pub fn language(memory: &[u8]) -> usize {
    // Texts: a pointer to their header, which starts with the number of languages, and
    // the language in use. Old ones may still have the language of before.
    const LANGUAGE: usize = 0x1A;
    const SIZE: usize = 0x1C;
    let mut uses = [0; 2];
    for offset in heap::blocks(memory, TEXTS_FILE) {
        let Some(texts) = memory.get(offset..offset + SIZE) else {
            continue;
        };
        let language = usize::from(texts[LANGUAGE]);
        let count = pointer(word(texts, 0)).map(|header| half(memory, header));
        if count == Some(2) && language < uses.len() {
            uses[language] += 1;
        }
    }
    usize::from(uses[1] > uses[0])
}

mod battle_bag {
    use super::*;

    const REQUEST: usize = 0;
    /// The items by pocket, each with its number and how many there are.
    const ITEMS: usize = 0x150;
    const PAGE: usize = 0x532;
    const POCKET: usize = 0x533;
    const SIZE: usize = 0x5A4;
    /// The page with the items of a pocket and the one with the chosen item.
    const PAGES: std::ops::RangeInclusive<u8> = 1..=2;
    const POCKETS: usize = 4;
    const POCKET_SIZE: usize = 36;
    const ON_SCREEN: usize = 6;

    // In the request: for each pocket, the row of the cursor and the part of the list.
    const ROWS: usize = 0x30;
    const PARTS: usize = 0x38;
    const REQUEST_SIZE: usize = 0x44;

    pub fn selected(memory: &[u8], offset: usize) -> Option<Thing> {
        let bag = memory.get(offset..offset + SIZE)?;
        let pocket = usize::from(bag[POCKET]);
        if !PAGES.contains(&bag[PAGE]) || pocket >= POCKETS {
            return None;
        }
        let request = pointer(word(bag, REQUEST))?;
        let request = memory.get(request..request + REQUEST_SIZE)?;
        let row = usize::from(half(request, ROWS + 2 * pocket));
        let part = usize::from(half(request, PARTS + 2 * pocket));
        let index = row + part * ON_SCREEN;
        if row >= ON_SCREEN || index >= POCKET_SIZE {
            return None;
        }
        let item = half(bag, ITEMS + 4 * (pocket * POCKET_SIZE + index));
        (item != 0).then_some((ITEM, item.into()))
    }
}

mod bag {
    use super::*;

    const HEAP: u16 = 0xE;

    const SAVED: usize = 0x18;
    /// A copy of the items, while they are moved around.
    const COPY: usize = 0x24;
    const HEAP_NUMBER: usize = 0x54C;
    const POCKET: usize = 0x82C;
    const ROW: usize = 0x830;
    const SCROLL: usize = 0x834;
    const IS_MOVING: usize = 0x83C;
    /// The items in the pocket that the player fills.
    const FREE: usize = 0x8D4;
    const SIZE: usize = FREE + MOST_ITEMS * 8;

    /// The game has fewer items than this.
    const MOST_ITEMS: usize = 639;
    /// Where the items of each pocket start and how many fit in.
    const POCKETS: [(usize, usize); 5] = [
        (0, 310),
        (0x7D8, 48),
        (0x624, 109),
        (0x898, 64),
        (0x4D8, 83),
    ];
    const FREE_POCKET: usize = 5;
    /// A bit for each item that is in the pocket that the player fills.
    const IS_FREE: usize = 0x998;
    const SAVED_SIZE: usize = 0x9EC;

    pub fn selected(memory: &[u8], offset: usize) -> Option<Thing> {
        let bag = memory.get(offset..offset + SIZE)?;
        if half(bag, HEAP_NUMBER) != HEAP {
            return None;
        }
        // The scroll is one less than the number of the first item on the screen.
        let index = word(bag, ROW)
            .wrapping_add(word(bag, SCROLL))
            .wrapping_add(1);
        let index = usize::try_from(index).ok()?;
        let pocket = usize::try_from(word(bag, POCKET)).ok()?;
        let saved = pointer(word(bag, SAVED))?;
        let saved = memory.get(saved..saved + SAVED_SIZE)?;

        let item = if word(bag, IS_MOVING) != 0 {
            (index < POCKETS[0].1).then(|| half(bag, COPY + 4 * index))?
        } else if pocket == FREE_POCKET {
            bag[FREE..]
                .as_chunks::<8>()
                .0
                .iter()
                .filter(|entry| word(*entry, 4) == 1)
                .map(|entry| half(entry, 0))
                .filter(|item| *item != 0)
                .nth(index)?
        } else {
            let (start, count) = *POCKETS.get(pocket)?;
            saved[start..start + 4 * count]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|entry| half(entry, 0))
                .filter(|item| !is_free(saved, *item))
                .nth(index)?
        };
        let item = usize::from(item);
        (1..MOST_ITEMS).contains(&item).then_some((ITEM, item))
    }

    fn is_free(saved: &[u8], item: u16) -> bool {
        let item = usize::from(item);
        let byte = saved[IS_FREE..].get(item / 8);
        byte.is_some_and(|byte| byte & (1 << (item % 8)) != 0)
    }
}

mod page {
    use super::*;

    const HEAP: u32 = 0x42;

    const REQUEST: usize = 0x8;
    /// Which Pokémon of the request is on the screen.
    const SHOWN: usize = 0x1A;
    const PAGE: usize = 0x5C;
    const MOVES: usize = 0x90;
    const SIZE: usize = 0x94;
    /// The page with the ability and the moves.
    const MOVES_PAGE: u32 = 1;
    /// The page to choose a move that is forgotten for a new one.
    const FORGET_PAGE: u32 = 3;

    // The request: the Pokémon, whether they are one, a team or a box, why the page is
    // open, and the move to learn.
    const KIND: usize = 0xC;
    const REASON: usize = 0xD;
    const NEW_MOVE: usize = 0x14;
    const REQUEST_SIZE: usize = 0x16;
    /// Why the page is open: to learn a move.
    const LEARN: std::ops::RangeInclusive<u8> = 2..=3;

    /// The selected move: one of the Pokémon's, the new one, or none.
    const CURSOR: usize = 0x29;
    const NEW: u8 = 4;
    const NONE: u8 = 0xFF;

    /// What a Pokémon of the team and one of a box take.
    const TEAM_SIZE: usize = 0xDC;
    const BOX_SIZE: usize = 0x88;

    pub fn shown(memory: &[u8], offset: usize) -> Option<Thing> {
        let screen = memory.get(offset..offset + SIZE)?;
        let page = word(screen, PAGE);
        if word(screen, 0) != HEAP || !matches!(page, MOVES_PAGE | FORGET_PAGE) {
            return None;
        }
        let request = pointer(word(screen, REQUEST))?;
        let request = memory.get(request..request + REQUEST_SIZE)?;
        let is_learning = LEARN.contains(&request[REASON]);
        let cursor = *memory.get(pointer(word(screen, MOVES))? + CURSOR)?;
        let new_move = usize::from(half(request, NEW_MOVE));

        let start = pointer(word(request, 0))?;
        let index = usize::from(screen[SHOWN]);
        let start = match request[KIND] {
            0 => start,
            1 => start + 8 + index * TEAM_SIZE,
            2 => start + index * BOX_SIZE,
            _ => return None,
        };
        let pokemon = Pokemon::read(memory.get(start..start + BOX_SIZE)?)?;
        let thing = match cursor {
            0..NEW => (MOVE, pokemon.moves[usize::from(cursor)]),
            NEW => (MOVE, new_move),
            NONE if is_learning && new_move != 0 => (MOVE, new_move),
            NONE => (ABILITY, pokemon.ability),
            _ => return None,
        };
        (thing.1 != 0).then_some(thing)
    }

    struct Pokemon {
        ability: usize,
        moves: [usize; 4],
    }

    impl Pokemon {
        /// The games hide a Pokémon with a key and mix up its four parts, both
        /// depending on the Pokémon.
        fn read(bytes: &[u8]) -> Option<Self> {
            const DATA: usize = 8;
            const PART: usize = 16;
            let sum = half(bytes, 6);
            // The game shows it openly while it works with it.
            let is_open = bytes[4] & 2 != 0;
            let mut key = u32::from(sum);
            let units: Vec<_> = (0..4 * PART)
                .map(|index| {
                    key = key.wrapping_mul(0x41C6_4E6D).wrapping_add(0x6073);
                    let unit = half(bytes, DATA + 2 * index);
                    if is_open {
                        unit
                    } else {
                        unit ^ (key >> 16) as u16
                    }
                })
                .collect();
            if units
                .iter()
                .fold(0, |sum: u16, unit| sum.wrapping_add(*unit))
                != sum
            {
                return None;
            }
            let order = order(word(bytes, 0));
            let first = &units[PART * order[0]..];
            let second = &units[PART * order[1]..];
            Some(Self {
                ability: usize::from(first[6] >> 8),
                moves: [0, 1, 2, 3].map(|index| usize::from(second[index])),
            })
        }
    }

    /// Returns where the first two parts are.
    fn order(number: u32) -> [usize; 2] {
        // The orders are sorted: the first part in the first place comes first.
        let mut order = ((number >> 13) & 31) as usize % 24;
        let mut left = vec![0, 1, 2, 3];
        let mut places = [0; 4];
        for (place, size) in [6, 2, 1, 1].into_iter().enumerate() {
            places[left.remove(order / size)] = place;
            order %= size;
        }
        [places[0], places[1]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        heap::tests::mark,
        memory::tests::{address, put, put_half},
    };

    const AT: usize = 0x100;
    const REQUEST: usize = 0x3000;
    const MOVES: usize = 0x4000;
    const TEAM: usize = 0x5000;

    fn memory(file: &str) -> Vec<u8> {
        let mut memory = vec![0; 0x8000];
        mark(&mut memory, AT, file);
        memory
    }

    #[test]
    fn finds_the_item_in_the_bag() {
        let mut memory = memory(SCREEN_FILE);
        put_half(&mut memory, AT + 0x54C, 0xE);
        put(&mut memory, AT + 0x18, &[address(REQUEST)]);
        // The third row in the pocket for medicine. The second item is in the pocket
        // that the player fills, so it is not shown.
        put(&mut memory, AT + 0x82C, &[1, 2, u32::MAX]);
        for (index, item) in [17, 18, 19, 20].into_iter().enumerate() {
            put(&mut memory, REQUEST + 0x7D8 + 4 * index, &[item | 1 << 16]);
        }
        memory[REQUEST + 0x998 + 18 / 8] = 1 << (18 % 8);
        assert_eq!(selected(&memory), Some((ITEM, 20)));
        // The pocket that the player fills shows only some items.
        put(&mut memory, AT + 0x82C, &[5, 0, u32::MAX]);
        put(&mut memory, AT + 0x8D4, &[17, 0, 18, 1]);
        assert_eq!(selected(&memory), Some((ITEM, 18)));
        // Nothing is in that row.
        put(&mut memory, AT + 0x82C, &[5, 1, u32::MAX]);
        assert_eq!(selected(&memory), None);
    }

    #[test]
    fn finds_the_item_in_the_bag_of_a_battle() {
        let mut memory = memory(BATTLE_BAG_FILE);
        put(&mut memory, AT, &[address(REQUEST)]);
        memory[AT + 0x532] = 1;
        memory[AT + 0x533] = 2;
        put_half(&mut memory, REQUEST + 0x30 + 4, 3);
        put_half(&mut memory, REQUEST + 0x38 + 4, 1);
        put_half(&mut memory, AT + 0x150 + 4 * (2 * 36 + 9), 4);
        assert_eq!(selected(&memory), Some((ITEM, 4)));
        // The page with the pockets.
        memory[AT + 0x532] = 0;
        assert_eq!(selected(&memory), None);
    }

    /// A Pokémon with the ability 66 and the moves 33 and 39.
    fn put_pokemon(memory: &mut [u8], offset: usize, number: u32, places: [usize; 2]) {
        let mut units = [0_u16; 64];
        units[16 * places[0] + 6] = 66 << 8;
        units[16 * places[1]] = 33;
        units[16 * places[1] + 1] = 39;
        let sum = units
            .iter()
            .fold(0, |sum: u16, unit| sum.wrapping_add(*unit));
        put(memory, offset, &[number]);
        put_half(memory, offset + 6, sum);
        let mut key = u32::from(sum);
        for (index, unit) in units.iter().enumerate() {
            key = key.wrapping_mul(0x41C6_4E6D).wrapping_add(0x6073);
            put_half(memory, offset + 8 + 2 * index, unit ^ (key >> 16) as u16);
        }
    }

    #[test]
    fn finds_abilities_and_moves() {
        let mut memory = memory(SCREEN_FILE);
        put(&mut memory, AT, &[0x42, 0, address(REQUEST)]);
        put(&mut memory, AT + 0x5C, &[1]);
        put(&mut memory, AT + 0x90, &[address(MOVES)]);
        memory[AT + 0x1A] = 1;
        put(&mut memory, REQUEST, &[address(TEAM), 0, 0, 1]);
        // The number decides the order of the parts: ABCD, BADC and DCBA.
        for (number, places) in [(0, [0, 1]), (7, [1, 0]), (23, [3, 2])] {
            put_pokemon(&mut memory, TEAM + 8 + 0xDC, number << 13, places);
            for (cursor, thing) in [
                (0xFF, Some((ABILITY, 66))),
                (0, Some((MOVE, 33))),
                (1, Some((MOVE, 39))),
                (2, None),
            ] {
                memory[MOVES + 0x29] = cursor;
                assert_eq!(selected(&memory), thing, "{number} {cursor}");
            }
        }
        // Another page.
        put(&mut memory, AT + 0x5C, &[0]);
        memory[MOVES + 0x29] = 0;
        assert_eq!(selected(&memory), None);
        // A new move to learn.
        put(&mut memory, AT + 0x5C, &[3]);
        put(&mut memory, REQUEST + 0xC, &[0x0201]);
        put_half(&mut memory, REQUEST + 0x14, 52);
        memory[MOVES + 0x29] = 4;
        assert_eq!(selected(&memory), Some((MOVE, 52)));
        // Leftovers that are no Pokémon.
        memory[TEAM + 8 + 0xDC + 20] ^= 1;
        assert_eq!(selected(&memory), None);
    }

    #[test]
    fn knows_the_language() {
        let mut memory = memory(TEXTS_FILE);
        put(&mut memory, AT, &[address(REQUEST)]);
        memory[AT + 0x1A] = 1;
        put_half(&mut memory, REQUEST, 2);
        assert_eq!(language(&memory), 1);
        memory[AT + 0x1A] = 0;
        assert_eq!(language(&memory), 0);
        assert_eq!(language(&[0; 0x100]), 0);
    }
}
