//! Writes down which text is in which window, to find out what the mod misses.

use std::{
    collections::HashSet,
    env,
    fmt::Write as _,
    fs::File,
    io::{self, Write as _},
    path::PathBuf,
    time::Instant,
};

use crate::{
    engine::{self, Engine},
    markup,
    memory::Memory,
    widgets::{self, Block, Widgets},
};

const FILE: &str = "typewriter_ff7r_report.txt";
/// How much of the object with the texts is written down.
const RESOURCE: usize = 0x120;
const RESOURCE_PART: usize = 0x40;

/// Only one of this many blocks is looked at each time, so that nothing has to wait.
const PARTS: usize = 33;

pub struct Report {
    file: File,
    start: Instant,
    /// What is in the file already.
    known: HashSet<String>,
    part: usize,
    has_layout: bool,
    has_resource: bool,
}

impl Report {
    /// Creates the file next to the program.
    pub fn create() -> io::Result<(Self, PathBuf)> {
        let path = env::current_exe()?.with_file_name(FILE);
        let mut file = File::create(&path)?;
        writeln!(file, "typewriter_ff7r {}", env!("CARGO_PKG_VERSION"))?;
        let report = Self {
            file,
            start: Instant::now(),
            known: HashSet::new(),
            part: 0,
            has_layout: false,
            has_resource: false,
        };
        Ok((report, path))
    }

    pub fn note(&mut self, text: &str) {
        let seconds = self.start.elapsed().as_secs_f32();
        // A report that cannot be written is no reason to stop.
        let _ = writeln!(self.file, "{seconds:.1}\t{text}");
    }

    /// Writes down the text of some blocks, if it was not there before.
    pub fn look(&mut self, engine: &Engine<impl Memory>, widgets: &Widgets) {
        if let (false, Some(layout)) = (self.has_layout, widgets.layout()) {
            self.has_layout = true;
            self.note(&format!("{layout:?}, tutorials: {:?}", widgets.tutorials()));
        }
        self.part = (self.part + 1) % PARTS;
        for block in widgets.blocks().skip(self.part).step_by(PARTS) {
            let Some(text) = widgets.text(engine, block).filter(|text| !text.is_empty()) else {
                continue;
            };
            let shown = if widgets.is_shown(engine, block) {
                "shown"
            } else {
                "hidden"
            };
            let entry = format!("{shown}\t{}\t{text:?}", path(block));
            if self.known.contains(&entry) {
                continue;
            }
            let drawn = widgets::drawn_text(engine, block);
            if drawn.as_ref() == Some(&text) {
                self.note(&entry);
            } else {
                self.note(&format!("{entry}\tdrawn: {drawn:?}"));
            }
            self.known.insert(entry);
            if markup::is_id(&text) && !self.has_resource {
                self.has_resource = widgets
                    .resource
                    .is_some_and(|resource| self.write_resource(engine, resource));
            }
        }
    }

    /// Shows how the game keeps the texts that belong to ids.
    fn write_resource(&mut self, engine: &Engine<impl Memory>, resource: usize) -> bool {
        let Some(bytes) = engine.memory.bytes::<RESOURCE>(resource) else {
            return false;
        };
        self.note(&format!("texts at {resource:x}: {}", hex(&bytes)));
        for offset in (0..RESOURCE).step_by(8) {
            let address = engine::address(&bytes, offset);
            if let Some(part) = engine.memory.bytes::<RESOURCE_PART>(address) {
                self.note(&format!("  +{offset:x}: {}", hex(&part)));
            }
        }
        true
    }
}

/// The windows around a block and its name, from the outside to the inside.
fn path(block: &Block) -> String {
    let mut path = String::new();
    for window in block.windows.iter().rev() {
        // The first two are the design of the window and the class in the program.
        let names: Vec<_> = window.family.iter().take(2).map(|name| &**name).collect();
        let _ = write!(path, "{} > ", names.join(":"));
    }
    path + &block.name
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .chunks(8)
        .map(|chunk| chunk.iter().map(|byte| format!("{byte:02x}")).collect())
        .collect::<Vec<String>>()
        .join(" ")
}
