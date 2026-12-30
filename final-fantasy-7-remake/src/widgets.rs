//! The pieces of text in the windows of the game.

use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

use crate::{
    engine::{Engine, Object},
    markup,
    memory::Memory,
    screen::{self, Role},
};

const TEXT_BLOCK: &str = "EndTextBlock";
const USER_WIDGET: &str = "UserWidget";
const TEXT_RESOURCE: &str = "EndTextResource";
const SETTINGS: &str = "EndMenuSettings";
/// The values in the settings that name the windows with tutorials.
const TUTORIALS: [&str; 2] = ["BattleTutorialWidget", "MainMenuTutorialWindowWidget"];

/// A search looks again at one of this many objects even if its place has not
/// changed, because a new object can be at the place of an old one.
const PARTS: usize = 32;
const DEEPEST: usize = 64;

/// What the block uses to draw itself. It has none while its window is closed.
const DRAWN: usize = 0x210;
/// The text that is drawn, in there.
const DRAWN_TEXT: usize = 0x340;

type Family = Rc<[Rc<str>]>;

#[derive(Clone, Copy)]
enum Kind {
    Text,
    Resource,
    Settings,
    Other,
}

/// Where the engine keeps the values of a text block.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    text: usize,
    visibility: usize,
    slot: usize,
}

impl Layout {
    /// Asks the engine, and uses what is known about version 1.0.0.7 otherwise.
    fn new(engine: &Engine<impl Memory>, class: usize) -> Self {
        let find = |name, known| engine.property(class, name).unwrap_or(known);
        Self {
            text: find("Text", 0x118),
            visibility: find("Visibility", 0xB7),
            slot: find("Slot", 0x28),
        }
    }
}

/// A window, or a part of one that is made like a window.
pub struct Window {
    pub address: usize,
    class: usize,
    /// The names of its class and of those that it is made from.
    pub family: Family,
}

pub struct Block {
    object: Object,
    index: usize,
    pub name: Rc<str>,
    /// From the inside to the outside.
    pub windows: Vec<Window>,
    /// What the text is for, and the place of the window in `windows` that decides it.
    role: Option<(Role, usize)>,
}

impl Block {
    pub fn address(&self) -> usize {
        self.object.address
    }

    /// Returns what the text is for and the window that it belongs to.
    pub fn role(&self) -> Option<(Role, &Window)> {
        self.role
            .map(|(role, window)| (role, &self.windows[window]))
    }

    fn is_there(&self, engine: &Engine<impl Memory>) -> bool {
        engine
            .object_at(self.address(), self.index)
            .is_some_and(|object| {
                object.class == self.object.class
                    && object.outer == self.object.outer
                    && engine.name_of(&object) == self.name
            })
    }
}

#[derive(Default)]
pub struct Widgets {
    objects: Vec<usize>,
    searches: usize,
    /// By the address of the class.
    kinds: HashMap<usize, Kind>,
    /// By the place in the list of objects, so in the order in which they were made.
    blocks: BTreeMap<usize, Block>,
    layout: Option<Layout>,
    /// The classes of the windows with tutorials.
    tutorials: Vec<Rc<str>>,
    /// The first object that holds texts and their ids, for the report.
    pub resource: Option<usize>,
}

impl Widgets {
    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        self.blocks.values()
    }

    pub fn layout(&self) -> Option<Layout> {
        self.layout
    }

    pub fn tutorials(&self) -> &[Rc<str>] {
        &self.tutorials
    }

    /// Finds new blocks and forgets those that are gone.
    pub fn search(&mut self, engine: &Engine<impl Memory>) {
        let objects = engine.objects();
        if objects.is_empty() {
            return;
        }
        let part = self.searches % PARTS;
        if part == 0 {
            // Classes can be replaced too.
            self.kinds.clear();
        }
        self.searches += 1;
        let is_due = |index: usize| index % PARTS == part;
        self.blocks.retain(|&index, block| {
            objects.get(index) == Some(&block.address())
                && (!is_due(index) || block.is_there(engine))
        });
        for (index, &address) in objects.iter().enumerate() {
            let is_old = self.objects.get(index) == Some(&address);
            if address != 0 && (!is_old || is_due(index)) && !self.blocks.contains_key(&index) {
                self.look_at(engine, address, index);
            }
        }
        self.objects = objects;
    }

    fn look_at(&mut self, engine: &Engine<impl Memory>, address: usize, index: usize) {
        let Some(object) = engine.object_at(address, index) else {
            return;
        };
        let kind = *self
            .kinds
            .entry(object.class)
            .or_insert_with(|| kind(&engine.family(object.class)));
        // The game uses the pattern of the settings itself.
        if object.is_template() && !matches!(kind, Kind::Settings) {
            return;
        }
        match kind {
            Kind::Text => {
                self.layout
                    .get_or_insert_with(|| Layout::new(engine, object.class));
                if let Some(windows) = windows(engine, &object) {
                    let name = engine.name_of(&object);
                    let block = Block {
                        role: screen::role(&name, &windows, &self.tutorials),
                        object,
                        index,
                        name,
                        windows,
                    };
                    self.blocks.insert(index, block);
                }
            }
            Kind::Resource => {
                self.resource.get_or_insert(address);
            }
            Kind::Settings => {
                let tutorials = tutorials(engine, &object);
                if self.tutorials != tutorials {
                    for block in self.blocks.values_mut() {
                        block.role = screen::role(&block.name, &block.windows, &tutorials);
                    }
                    self.tutorials = tutorials;
                }
            }
            Kind::Other => {}
        }
    }

    /// Returns the text of a block, which can be only an id, or `None` if the block is
    /// gone.
    pub fn text(&self, engine: &Engine<impl Memory>, block: &Block) -> Option<String> {
        if !block.is_there(engine) {
            return None;
        }
        let text = engine.memory.string(block.address() + self.layout?.text)?;
        if !markup::is_id(&text) {
            return Some(text);
        }
        // The game has to replace the id before it can draw the text.
        let drawn = drawn_text(engine, block).filter(|drawn| !drawn.is_empty());
        Some(drawn.unwrap_or(text))
    }

    /// Whether the block is hidden inside of its window.
    pub fn is_hidden(&self, engine: &Engine<impl Memory>, block: &Block, window: &Window) -> bool {
        self.is_hidden_until(engine, block, Some(window))
    }

    /// Whether the player can see the block.
    pub fn is_shown(&self, engine: &Engine<impl Memory>, block: &Block) -> bool {
        let is_drawn = engine.memory.pointer(block.address() + DRAWN).is_some();
        is_drawn && !self.is_hidden_until(engine, block, None)
    }

    /// Looks at the block and everything around it, but not at `end`.
    fn is_hidden_until(
        &self,
        engine: &Engine<impl Memory>,
        block: &Block,
        end: Option<&Window>,
    ) -> bool {
        let Some(layout) = self.layout else {
            return true;
        };
        let mut windows = block.windows.iter().map(|window| window.address);
        let mut window = windows.next();
        let mut widget = block.address();
        for _ in 0..DEEPEST {
            if end.is_some_and(|end| end.address == widget) {
                return false;
            }
            let visibility: Option<[u8; 1]> = engine.memory.bytes(widget + layout.visibility);
            // Collapsed or hidden.
            if matches!(visibility, None | Some([1 | 2])) {
                return true;
            }
            if window == Some(widget) {
                window = windows.next();
            }
            let parent = engine
                .memory
                .pointer(widget + layout.slot)
                .and_then(|slot| {
                    // The first value of a slot is what it belongs to.
                    engine.memory.pointer(slot + 0x28)
                });
            // The outermost part of a window is not in a slot.
            match parent.or(window) {
                Some(parent) => widget = parent,
                None => return false,
            }
        }
        false
    }

    /// The block that a window keeps under a name of its own.
    pub fn named(
        &self,
        engine: &Engine<impl Memory>,
        window: &Window,
        name: &str,
    ) -> Option<&Block> {
        let offset = engine.property(window.class, name)?;
        let address = engine.memory.pointer(window.address + offset)?;
        self.blocks().find(|block| block.address() == address)
    }
}

pub fn drawn_text(engine: &Engine<impl Memory>, block: &Block) -> Option<String> {
    let drawn = engine.memory.pointer(block.address() + DRAWN)?;
    engine.memory.string(drawn + DRAWN_TEXT)
}

fn kind(family: &[Rc<str>]) -> Kind {
    let is = |name: &str| family.iter().any(|class| &**class == name);
    if is(TEXT_BLOCK) {
        Kind::Text
    } else if is(TEXT_RESOURCE) {
        Kind::Resource
    } else if is(SETTINGS) {
        Kind::Settings
    } else {
        Kind::Other
    }
}

/// Asks the settings of the game which classes the windows with tutorials have.
fn tutorials(engine: &Engine<impl Memory>, settings: &Object) -> Vec<Rc<str>> {
    TUTORIALS
        .iter()
        .filter_map(|name| {
            let offset = engine.property(settings.class, name)?;
            let path = engine.name_in(settings.address + offset)?;
            // Such as `/Game/Menu/Window.Window_C`.
            path.rsplit_once('.').map(|(_, class)| class.into())
        })
        .collect()
}

/// Finds the windows around a block. The pattern of a window has none.
fn windows(engine: &Engine<impl Memory>, block: &Object) -> Option<Vec<Window>> {
    let mut windows = Vec::new();
    let mut outer = block.outer;
    for _ in 0..DEEPEST {
        if outer == 0 {
            break;
        }
        let object = engine.object(outer)?;
        if object.is_template() {
            return None;
        }
        let family = engine.family(object.class);
        if family.iter().any(|name| &**name == USER_WIDGET) {
            windows.push(Window {
                address: object.address,
                class: object.class,
                family: family.into(),
            });
        }
        outer = object.outer;
    }
    (!windows.is_empty()).then_some(windows)
}
