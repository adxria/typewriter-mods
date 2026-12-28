//! The memory of the console that melonDS emulates.

use std::{ffi::c_void, iter, mem};

use crate::memory::{MEMORY, Memory};

/// Where the console keeps a copy of the start of the game card.
const CARD: usize = 0x3F_FE00;

/// The card is in a large block of its own, close to the start of it.
const SMALLEST_CARD: usize = 0x1000_0000;
const CARD_SEARCH: usize = 0x1000;

const PROCESS_VM_READ: u32 = 0x10;
const PROCESS_QUERY_INFORMATION: u32 = 0x400;
const TH32CS_SNAPPROCESS: u32 = 2;
const MEM_COMMIT: u32 = 0x1000;
const MEM_MAPPED: u32 = 0x4_0000;
const INVALID_HANDLE: Handle = -1_isize as Handle;

type Handle = *mut c_void;

#[repr(C)]
struct ProcessEntry {
    size: u32,
    usage: u32,
    process: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    file: [u16; 260],
}

#[repr(C)]
#[derive(Default)]
struct Region {
    base: usize,
    allocation: usize,
    allocation_protection: u32,
    partition: u16,
    size: usize,
    state: u32,
    protection: u32,
    kind: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
    fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
    fn OpenProcess(access: u32, inherit: i32, process: u32) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn VirtualQueryEx(process: Handle, address: usize, region: *mut Region, size: usize) -> usize;
    fn ReadProcessMemory(
        process: Handle,
        address: usize,
        buffer: *mut u8,
        size: usize,
        read: *mut usize,
    ) -> i32;
}

/// Closes the handle when it is dropped.
struct Owned(Handle);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub struct Console {
    /// The number of melonDS.
    pub process: u32,
    handle: Owned,
    /// Where the memory of the console starts in melonDS.
    start: usize,
}

/// The whole game card, which melonDS keeps in its memory too.
pub struct Card<'a> {
    process: &'a Owned,
    start: usize,
}

impl Memory for Card<'_> {
    fn read(&self, offset: usize, buffer: &mut [u8]) -> bool {
        read(self.process, self.start + offset, buffer)
    }
}

impl Console {
    /// The title and the code of the game.
    pub fn title(&self) -> Option<[u8; 16]> {
        let mut title = [0; 16];
        read(&self.handle, self.start + CARD, &mut title).then_some(title)
    }

    /// Finds the game card in the memory of melonDS.
    pub fn card(&self) -> Option<Card<'_>> {
        let title = self.title()?;
        regions(&self.handle)
            .filter(|region| region.state == MEM_COMMIT && region.size >= SMALLEST_CARD)
            .find_map(|region| {
                let mut start = [0; CARD_SEARCH];
                if !read(&self.handle, region.base, &mut start) {
                    return None;
                }
                let position = start
                    .windows(title.len())
                    .position(|bytes| bytes == title)?;
                Some(Card {
                    process: &self.handle,
                    start: region.base + position,
                })
            })
    }
}

impl Memory for Console {
    fn read(&self, offset: usize, buffer: &mut [u8]) -> bool {
        offset + buffer.len() <= MEMORY && read(&self.handle, self.start + offset, buffer)
    }
}

/// Finds every melonDS with a game, except for the `known` processes.
pub fn find(known: &[u32]) -> Vec<Console> {
    processes()
        .into_iter()
        .filter(|process| !known.contains(process))
        .filter_map(open)
        .collect()
}

fn processes() -> Vec<u32> {
    let mut found = Vec::new();
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE {
        return found;
    }
    let snapshot = Owned(snapshot);
    let mut entry: ProcessEntry = unsafe { mem::zeroed() };
    entry.size = size_of::<ProcessEntry>() as u32;
    let mut is_valid = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
    while is_valid {
        let name = String::from_utf16_lossy(&entry.file).to_lowercase();
        if name.starts_with("melonds") {
            found.push(entry.process);
        }
        is_valid = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
    found
}

/// melonDS keeps the memory of the console at the start of a block that it maps.
/// The game card tells it apart from other blocks.
fn open(process: u32) -> Option<Console> {
    let access = PROCESS_VM_READ | PROCESS_QUERY_INFORMATION;
    let handle = unsafe { OpenProcess(access, 0, process) };
    if handle.is_null() {
        return None;
    }
    let handle = Owned(handle);
    let start = regions(&handle)
        .filter(|region| {
            region.state == MEM_COMMIT
                && region.kind == MEM_MAPPED
                && region.base == region.allocation
        })
        .map(|region| region.base)
        .find(|start| {
            let mut title = [0; 8];
            read(&handle, start + CARD, &mut title) && title == *b"POKEMON "
        })?;
    Some(Console {
        process,
        handle,
        start,
    })
}

/// The blocks of a process's memory.
fn regions(process: &Owned) -> impl Iterator<Item = Region> {
    let mut address = Some(0);
    iter::from_fn(move || {
        let mut region = Region::default();
        let size = size_of::<Region>();
        let length = unsafe { VirtualQueryEx(process.0, address?, &mut region, size) };
        address = region.base.checked_add(region.size);
        (length != 0).then_some(region)
    })
}

fn read(process: &Owned, address: usize, buffer: &mut [u8]) -> bool {
    let mut length = 0;
    let is_read = unsafe {
        ReadProcessMemory(
            process.0,
            address,
            buffer.as_mut_ptr(),
            buffer.len(),
            &mut length,
        )
    };
    is_read != 0 && length == buffer.len()
}
