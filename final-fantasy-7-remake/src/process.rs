//! The program of the game, of which only the memory is read.

use std::{ffi::c_void, mem};

use crate::memory::Memory;

/// The game itself. `ff7remake.exe` only starts it.
const PROGRAM: &str = "ff7remake_.exe";

const PROCESS_VM_READ: u32 = 0x10;
const PROCESS_QUERY_INFORMATION: u32 = 0x400;
const TH32CS_SNAPPROCESS: u32 = 2;
const TH32CS_SNAPMODULE: u32 = 8;
const STILL_ACTIVE: u32 = 259;
const INVALID_HANDLE: Handle = -1_isize as Handle;

const IS_EXECUTABLE: u32 = 0x2000_0000;
const SECTION_HEADER: usize = 40;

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
struct ModuleEntry {
    size: u32,
    module: u32,
    process: u32,
    global_usage: u32,
    process_usage: u32,
    base: usize,
    base_size: u32,
    handle: Handle,
    name: [u16; 256],
    path: [u16; 260],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
    fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry) -> i32;
    fn Module32FirstW(snapshot: Handle, entry: *mut ModuleEntry) -> i32;
    fn OpenProcess(access: u32, inherit: i32, process: u32) -> Handle;
    fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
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

pub struct Process {
    pub id: u32,
    /// Where the program starts in its memory.
    base: usize,
    handle: Owned,
}

/// Why a program cannot be read.
pub enum Failure {
    /// Windows does not allow it.
    Denied,
    /// Windows has not loaded it completely, or it has ended.
    Loading,
}

/// A part of the program with instructions.
pub struct Code {
    pub address: usize,
    pub bytes: Vec<u8>,
}

impl Memory for Process {
    fn read(&self, address: usize, buffer: &mut [u8]) -> bool {
        let mut length = 0;
        let is_read = unsafe {
            ReadProcessMemory(
                self.handle.0,
                address,
                buffer.as_mut_ptr(),
                buffer.len(),
                &mut length,
            )
        };
        is_read != 0 && length == buffer.len()
    }
}

impl Process {
    pub fn open(id: u32) -> Result<Self, Failure> {
        let access = PROCESS_VM_READ | PROCESS_QUERY_INFORMATION;
        let handle = unsafe { OpenProcess(access, 0, id) };
        if handle.is_null() {
            return Err(Failure::Denied);
        }
        let handle = Owned(handle);
        let snapshot = snapshot(TH32CS_SNAPMODULE, id).ok_or(Failure::Loading)?;
        let mut entry: ModuleEntry = unsafe { mem::zeroed() };
        entry.size = size_of::<ModuleEntry>() as u32;
        // The first module is the program itself.
        if unsafe { Module32FirstW(snapshot.0, &mut entry) } == 0 {
            return Err(Failure::Loading);
        }
        Ok(Self {
            id,
            base: entry.base,
            handle,
        })
    }

    pub fn is_running(&self) -> bool {
        let mut code = 0;
        unsafe { GetExitCodeProcess(self.handle.0, &mut code) != 0 && code == STILL_ACTIVE }
    }

    /// When the program was built, which tells its versions apart.
    pub fn build(&self) -> Option<u32> {
        self.word(self.header()? + 8)
    }

    pub fn code(&self) -> Option<Vec<Code>> {
        let header = self.header()?;
        let sections = usize::from(self.half(header + 6)?);
        let first = header + 24 + usize::from(self.half(header + 20)?);
        let mut code = Vec::new();
        for section in 0..sections {
            let section = first + section * SECTION_HEADER;
            if self.word(section + 36)? & IS_EXECUTABLE == 0 {
                continue;
            }
            let mut bytes = vec![0; self.word(section + 8)? as usize];
            let address = self.base + self.word(section + 12)? as usize;
            if self.read(address, &mut bytes) {
                code.push(Code { address, bytes });
            }
        }
        Some(code)
    }

    fn header(&self) -> Option<usize> {
        Some(self.base + self.word(self.base + 0x3C)? as usize)
    }
}

/// The numbers of all running copies of the game.
pub fn find() -> Vec<u32> {
    let mut found = Vec::new();
    let Some(snapshot) = snapshot(TH32CS_SNAPPROCESS, 0) else {
        return found;
    };
    let mut entry: ProcessEntry = unsafe { mem::zeroed() };
    entry.size = size_of::<ProcessEntry>() as u32;
    let mut is_valid = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
    while is_valid {
        let name = String::from_utf16_lossy(&entry.file).to_lowercase();
        if name.split('\0').next() == Some(PROGRAM) {
            found.push(entry.process);
        }
        is_valid = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
    found
}

fn snapshot(flags: u32, process: u32) -> Option<Owned> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(flags, process) };
    (snapshot != INVALID_HANDLE).then(|| Owned(snapshot))
}
