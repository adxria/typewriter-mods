//! The objects of Unreal Engine 4.18, as Square Enix has changed it for this game.
//!
//! The layout was not worked out here. It is documented by others, see the README.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use crate::{
    memory::{self, Memory},
    process::Code,
};

/// Instructions that use the list of all objects. `None` stands for any byte. The
/// first address in them is the one that is looked for.
const OBJECTS: &str = "48 8B 05 ? ? ? ? 48 8D 14 C8 EB 03 49 8B D4 81 4A 08 00 00 00 40";
/// Others, in case that a new version of the game has changed those.
const OBJECTS_AGAIN: &str = "48 8B ? ? ? ? ? 4C 8B 04 C8 4D 85 C0 74 07 ? ? ? 0F 94";
/// Instructions that use the table of all names.
const NAMES: &str = "48 8D 0D ? ? ? ? E8 ? ? ? ? 48 8B D0 C6 05 ? ? ? ? 01 48 8B 44 24 30 48 C1 E8 \
                     20 03 C0";

/// Behind the address of the list.
const COUNT: usize = 0xC;
const MOST_OBJECTS: usize = 0x20_0000;
/// The size of an entry: the object, its flags and other numbers.
const ENTRY: usize = 0x18;
/// The game is about to delete the object. There is another flag for objects that
/// nothing uses, but every object has it for a moment while the engine cleans up.
const IS_GONE: u32 = 0x2000_0000;

const FLAGS: usize = 0x8;
const INDEX: usize = 0xC;
const CLASS: usize = 0x10;
const NAME: usize = 0x18;
const OUTER: usize = 0x20;
const HEADER: usize = 0x28;
/// The object is only a pattern for others.
const IS_TEMPLATE: u32 = 0x30;

const NEXT: usize = 0x28;
const PARENT_CLASS: usize = 0x30;
const PROPERTIES: usize = 0x38;
const OFFSET: usize = 0x44;

const DEEPEST: usize = 64;
const MOST_PROPERTIES: usize = 2000;

/// How many objects have to be right before the list is trusted.
const SAMPLE: usize = 100;

pub struct Engine<M> {
    pub memory: M,
    /// Where the address of the list of objects is.
    objects: usize,
    names: usize,
    known_names: RefCell<HashMap<u32, Rc<str>>>,
}

/// The start of every object.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Object {
    pub address: usize,
    flags: u32,
    index: u32,
    pub class: usize,
    name: u32,
    pub outer: usize,
}

impl Object {
    pub fn is_template(&self) -> bool {
        self.flags & IS_TEMPLATE != 0
    }
}

/// Where the engine keeps its objects and names, if this is a version of the game that
/// uses them in the same way.
pub struct Places {
    objects: Vec<usize>,
    names: Vec<usize>,
}

impl Places {
    pub fn find(code: &[Code]) -> Option<Self> {
        let all = |patterns: &[&str]| -> Vec<usize> {
            let mut places: Vec<_> = patterns
                .iter()
                .flat_map(|pattern| code.iter().flat_map(|code| addresses(code, pattern)))
                .collect();
            places.sort_unstable();
            places.dedup();
            places
        };
        let places = Self {
            objects: all(&[OBJECTS, OBJECTS_AGAIN]),
            names: all(&[NAMES]),
        };
        (!places.objects.is_empty() && !places.names.is_empty()).then_some(places)
    }

    #[cfg(test)]
    pub fn at(objects: usize, names: usize) -> Self {
        Self {
            objects: vec![objects],
            names: vec![names],
        }
    }
}

impl<M: Memory> Engine<M> {
    /// Returns the memory again if the game has not loaded its objects yet.
    pub fn new(memory: M, places: &Places) -> Result<Self, M> {
        let mut engine = Self {
            memory,
            objects: 0,
            names: 0,
            known_names: RefCell::default(),
        };
        for &names in &places.names {
            engine.names = names;
            // The first name is the same in every game.
            if engine.name(0).as_deref() != Some("None") {
                engine.known_names.take();
                continue;
            }
            for &objects in &places.objects {
                engine.objects = objects;
                if engine.has_objects() {
                    return Ok(engine);
                }
            }
        }
        Err(engine.memory)
    }

    fn has_objects(&self) -> bool {
        let objects = self.objects();
        let sample = objects.iter().enumerate().filter(|(_, entry)| **entry != 0);
        let is_right = |(index, &entry): (usize, &usize)| self.object_at(entry, index).is_some();
        sample.take(SAMPLE).filter(|&entry| is_right(entry)).count() == SAMPLE
    }

    /// The addresses of all objects. A place without one has a zero.
    pub fn objects(&self) -> Vec<usize> {
        let list = self.memory.pointer(self.objects);
        let count = self.memory.word(self.objects + COUNT);
        let (Some(list), Some(count)) = (list, count) else {
            return Vec::new();
        };
        let count = count as usize;
        if count > MOST_OBJECTS {
            return Vec::new();
        }
        let mut bytes = vec![0; count * ENTRY];
        if !self.memory.read(list, &mut bytes) {
            return Vec::new();
        }
        bytes
            .as_chunks::<ENTRY>()
            .0
            .iter()
            .map(|entry| {
                if word(entry, 8) & IS_GONE == 0 {
                    address(entry, 0)
                } else {
                    0
                }
            })
            .collect()
    }

    /// Reads the object that is at an address, if the list has it at `index`.
    pub fn object_at(&self, address: usize, index: usize) -> Option<Object> {
        let object = self.object(address)?;
        (object.index as usize == index).then_some(object)
    }

    pub fn object(&self, address: usize) -> Option<Object> {
        let bytes: [u8; HEADER] = self.memory.bytes(address)?;
        Some(Object {
            address,
            flags: word(&bytes, FLAGS),
            index: word(&bytes, INDEX),
            class: self::address(&bytes, CLASS),
            name: word(&bytes, NAME),
            outer: self::address(&bytes, OUTER),
        })
    }

    pub fn name_of(&self, object: &Object) -> Rc<str> {
        self.name(object.name).unwrap_or_else(|| "?".into())
    }

    /// Reads a name that an object keeps as a value.
    pub fn name_in(&self, address: usize) -> Option<Rc<str>> {
        self.name(self.memory.word(address)?)
    }

    /// The names of a class and of those that it is made from.
    pub fn family(&self, class: usize) -> Vec<Rc<str>> {
        self.classes(class)
            .filter_map(|class| Some(self.name_of(&self.object(class)?)))
            .collect()
    }

    /// Where the objects of a class keep a value.
    pub fn property(&self, class: usize, name: &str) -> Option<usize> {
        self.classes(class).find_map(|class| {
            let mut next = self.memory.pointer(class + PROPERTIES);
            for _ in 0..MOST_PROPERTIES {
                let property = self.object(next?)?;
                if &*self.name_of(&property) == name {
                    return self
                        .memory
                        .word(property.address + OFFSET)
                        .map(|offset| offset as usize);
                }
                next = self.memory.pointer(property.address + NEXT);
            }
            None
        })
    }

    fn classes(&self, class: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(Some(class), |class| {
            self.memory.pointer(class + PARENT_CLASS)
        })
        .take(DEEPEST)
    }

    fn name(&self, id: u32) -> Option<Rc<str>> {
        if let Some(name) = self.known_names.borrow().get(&id) {
            return Some(name.clone());
        }
        let block = self
            .memory
            .pointer(self.names + 0x10 + 8 * (id >> 16) as usize)?;
        let entry = block + 2 * (id & 0xFFFF) as usize;
        let header = self.memory.half(entry)?;
        let length = usize::from(header >> 6);
        let is_wide = header & 1 != 0;
        let mut bytes = vec![0; if is_wide { 2 * length } else { length }];
        if length == 0 || !self.memory.read(entry + 2, &mut bytes) {
            return None;
        }
        let name: Rc<str> = if is_wide {
            String::from_utf16_lossy(&memory::units(&bytes)).into()
        } else {
            String::from_utf8_lossy(&bytes).into()
        };
        self.known_names.borrow_mut().insert(id, name.clone());
        Some(name)
    }
}

/// The addresses in all instructions that look like `pattern`.
fn addresses(code: &Code, pattern: &str) -> Vec<usize> {
    let pattern: Vec<Option<u8>> = pattern
        .split_whitespace()
        .map(|byte| u8::from_str_radix(byte, 16).ok())
        .collect();
    code.bytes
        .windows(pattern.len())
        .enumerate()
        .filter(|(_, bytes)| {
            bytes
                .iter()
                .zip(&pattern)
                .all(|(byte, wanted)| wanted.is_none_or(|wanted| wanted == *byte))
        })
        .map(|(position, bytes)| {
            // The address is relative to the end of the first instruction.
            let distance = word(bytes, 3) as i32;
            (code.address + position + 7).wrapping_add_signed(distance as isize)
        })
        .collect()
}

pub fn word(bytes: &[u8], offset: usize) -> u32 {
    let mut word = [0; 4];
    word.copy_from_slice(&bytes[offset..offset + 4]);
    u32::from_le_bytes(word)
}

pub fn address(bytes: &[u8], offset: usize) -> usize {
    let mut address = [0; 8];
    address.copy_from_slice(&bytes[offset..offset + 8]);
    usize::from_le_bytes(address)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_addresses_in_instructions() {
        let mut bytes = vec![0xCC; 64];
        let instructions: Vec<_> = OBJECTS
            .split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap_or(0))
            .collect();
        for (position, distance) in [(5, 0x100_i32), (32, -0x20)] {
            bytes[position..][..instructions.len()].copy_from_slice(&instructions);
            bytes[position + 3..][..4].copy_from_slice(&distance.to_le_bytes());
        }
        let code = Code {
            address: 0x1000,
            bytes,
        };
        assert_eq!(
            addresses(&code, OBJECTS),
            [0x1000 + 5 + 7 + 0x100, 0x1000 + 32 + 7 - 0x20]
        );
        assert!(Places::find(&[code]).is_none());
    }
}
