//! Memory that looks like that of the game, for tests without the game.
//!
//! It follows the same documentation as the mod, so it cannot show whether that is right.

#![allow(dead_code, reason = "the tests and the stand-in use different parts")]

use std::collections::HashMap;

const NAME_BLOCK: usize = 0x2_0000;
const MOST_OBJECTS: usize = 1000;
/// Large enough for every kind of object here.
const OBJECT: usize = 0x400;

pub const TEXT: usize = 0x118;
/// Not the usual place, to see that the mod asks the engine.
pub const VISIBILITY: usize = 0xB9;
const SLOT: usize = 0x28;
const DRAWN: usize = 0x210;
const DRAWN_TEXT: usize = 0x340;
const HELP_TEXT: usize = 0x3B8;
const TUTORIAL: usize = 0x100;

pub const VISIBLE: u8 = 0;
pub const COLLAPSED: u8 = 1;

/// What the engine keeps at a fixed place.
#[repr(C)]
pub struct Globals {
    list: usize,
    most: u32,
    count: u32,
    names: [usize; 3],
}

impl Globals {
    pub const NEW: Self = Self {
        list: 0,
        most: MOST_OBJECTS as u32,
        count: 0,
        names: [0; 3],
    };

    pub fn objects(&self) -> usize {
        &raw const self.list as usize
    }

    pub fn names(&self) -> usize {
        &raw const self.names as usize
    }
}

pub struct World {
    globals: *mut Globals,
    names: HashMap<String, u32>,
    name_end: usize,
    classes: HashMap<&'static str, usize>,
}

/// Memory that is never given back.
fn memory(size: usize) -> usize {
    Vec::leak(vec![0_u64; size.div_ceil(8)]).as_mut_ptr() as usize
}

pub fn put<T>(address: usize, value: T) {
    unsafe { (address as *mut T).write_unaligned(value) };
}

fn get(address: usize) -> usize {
    unsafe { (address as *const usize).read_unaligned() }
}

impl World {
    pub fn new(globals: *mut Globals) -> Self {
        let mut world = Self {
            globals,
            names: HashMap::new(),
            name_end: 0,
            classes: HashMap::new(),
        };
        unsafe {
            (*globals).names[2] = memory(NAME_BLOCK);
            (*globals).list = memory(MOST_OBJECTS * 0x18);
        }
        world.name("None");
        for (class, parent) in [
            ("Class", ""),
            ("Object", ""),
            ("Property", "Object"),
            ("PanelSlot", "Object"),
            ("WidgetTree", "Object"),
            ("Widget", "Object"),
            ("PanelWidget", "Widget"),
            ("EndTextBlock", "Widget"),
            ("UserWidget", "Widget"),
            ("EndSubtitle", "UserWidget"),
            ("Subtitle00_C", "EndSubtitle"),
            ("EndMessageWindow", "UserWidget"),
            ("EndMainMenu", "UserWidget"),
            ("EndPauseMenu", "UserWidget"),
            ("BattleGuide_C", "UserWidget"),
            ("EndMenuSettings", "Object"),
        ] {
            let address = world.object("Class", class, 0);
            put(
                address + 0x30,
                world.classes.get(parent).copied().unwrap_or(0),
            );
            world.classes.insert(class, address);
        }
        world.property("Widget", "Slot", SLOT);
        world.property("Widget", "Visibility", VISIBILITY);
        world.property("EndTextBlock", "Text", TEXT);
        world.property("EndMainMenu", "HelpText", HELP_TEXT);
        world.property("EndMenuSettings", "BattleTutorialWidget", TUTORIAL);
        let settings = world.object("EndMenuSettings", "Default__EndMenuSettings", 0);
        put(settings + 8, 0x10_u32);
        let path = world.name("/Game/Menu/BattleGuide.BattleGuide_C");
        put(settings + TUTORIAL, path);
        // The mod does not trust a short list.
        for _ in 0..100 {
            world.object("Object", "Filler", 0);
        }
        world
    }

    /// Marks all objects as unused, or not. The engine does this while it cleans up.
    pub fn set_unused(&self, is_unused: bool) {
        let (list, count) = unsafe { ((*self.globals).list, (*self.globals).count) };
        for index in 0..count as usize {
            put(list + index * 0x18 + 8, u32::from(is_unused) << 28);
        }
    }

    fn name(&mut self, name: &str) -> u32 {
        if let Some(&id) = self.names.get(name) {
            return id;
        }
        let block = unsafe { (*self.globals).names[2] };
        let id = (self.name_end / 2) as u32;
        put(block + self.name_end, (name.len() as u16) << 6);
        for (index, byte) in name.bytes().enumerate() {
            put(block + self.name_end + 2 + index, byte);
        }
        self.name_end += (2 + name.len()).next_multiple_of(2);
        self.names.insert(name.to_owned(), id);
        id
    }

    fn object(&mut self, class: &str, name: &str, outer: usize) -> usize {
        let address = memory(OBJECT);
        let index = unsafe { (*self.globals).count };
        put(address + 0xC, index);
        put(
            address + 0x10,
            self.classes.get(class).copied().unwrap_or(0),
        );
        put(address + 0x18, self.name(name));
        put(address + 0x20, outer);
        unsafe {
            put((*self.globals).list + index as usize * 0x18, address);
            (*self.globals).count = index + 1;
        }
        address
    }

    fn property(&mut self, class: &str, name: &str, offset: usize) {
        let class = self.classes[class];
        let property = self.object("Property", name, class);
        put(property + 0x44, offset as u32);
        put(property + 0x28, get(class + 0x38));
        put(class + 0x38, property);
    }

    /// Makes a window with a panel in it.
    pub fn window(&mut self, class: &str) -> Window {
        let window = self.object(class, class, 0);
        let tree = self.object("WidgetTree", "WidgetTree", window);
        let panel = self.object("PanelWidget", "Panel", tree);
        Window {
            address: window,
            tree,
            panel,
        }
    }

    /// Makes the pattern of a window, which the mod has to ignore.
    pub fn template(&mut self, class: &str, text: &str) {
        let window = self.window(class);
        put(window.address + 8, 0x20_u32);
        let block = self.block(&window, "Txt");
        set_text(block, text);
        open(block);
    }

    pub fn block(&mut self, window: &Window, name: &str) -> usize {
        let block = self.object("EndTextBlock", name, window.tree);
        let slot = self.object("PanelSlot", "Slot", window.panel);
        put(slot + 0x28, window.panel);
        put(block + SLOT, slot);
        block
    }
}

pub struct Window {
    pub address: usize,
    tree: usize,
    pub panel: usize,
}

fn put_string(address: usize, text: &str) {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let length = if text.is_empty() { 0 } else { units.len() };
    put(address, Vec::leak(units).as_ptr() as usize);
    put(address + 8, length as u32);
}

pub fn set_text(block: usize, text: &str) {
    put_string(block + TEXT, text);
}

/// Makes the block draw itself.
pub fn open(block: usize) {
    put(block + DRAWN, memory(OBJECT));
}

pub fn close(block: usize) {
    put(block + DRAWN, 0_usize);
}

pub fn set_drawn_text(block: usize, text: &str) {
    put_string(get(block + DRAWN) + DRAWN_TEXT, text);
}

pub fn set_visibility(widget: usize, visibility: u8) {
    put(widget + VISIBILITY, visibility);
}

pub fn set_help_text(menu: &Window, block: usize) {
    put(menu.address + HELP_TEXT, block);
}
