//! Stands in for the game in the test of the whole mod. It has the name of the game, because
//! the mod looks for that, and does what it reads from its input.

#[path = "../src/world.rs"]
mod world;

use std::{arch::global_asm, io, process, thread, time::Duration};

use world::{COLLAPSED, Globals, VISIBLE, World};

#[unsafe(no_mangle)]
static mut GLOBALS: Globals = Globals::NEW;

// Never runs. These are the instructions that the mod looks for.
global_asm!(
    ".globl landmarks",
    "landmarks:",
    "mov rax, [rip + GLOBALS]",
    ".byte 0x48, 0x8D, 0x14, 0xC8, 0xEB, 0x03, 0x49, 0x8B, 0xD4, 0x81, 0x4A, 0x08, 0, 0, 0, 0x40",
    "lea rcx, [rip + GLOBALS + 16]",
    ".byte 0xE8, 0, 0, 0, 0, 0x48, 0x8B, 0xD0, 0xC6, 0x05, 0, 0, 0, 0, 0x01",
    ".byte 0x48, 0x8B, 0x44, 0x24, 0x30, 0x48, 0xC1, 0xE8, 0x20, 0x03, 0xC0",
);

unsafe extern "C" {
    fn landmarks();
}

fn main() {
    // Keeps the instructions in the program.
    std::hint::black_box(landmarks as unsafe extern "C" fn());
    let mut world = World::new(&raw mut GLOBALS);
    world.template("Subtitle00_C", "Pattern");
    let subtitle = world.window("Subtitle00_C");
    let line = world.block(&subtitle, "Txt_Subtitle");
    let unused = world.block(&subtitle, "Txt_Unused");
    world::set_text(line, "Design");
    world::set_text(unused, "Design");
    world::set_visibility(unused, COLLAPSED);
    println!("ready");

    for command in io::stdin().lines() {
        let command = command.expect("the input can be read");
        let (command, text) = command.split_once(' ').unwrap_or((&command, ""));
        let text = &text.replace("\\n", "\n");
        match command {
            "subtitle" => {
                world::open(line);
                world::set_text(line, text);
            }
            // The game may give only the id to the block.
            "id" => {
                world::set_text(line, "$test_0001");
                world::set_drawn_text(line, text);
            }
            "pause" => world::set_visibility(subtitle.address, COLLAPSED),
            "continue" => world::set_visibility(subtitle.address, VISIBLE),
            // Longer than in the game, so that the mod does see it.
            "clean" => {
                world.set_unused(true);
                thread::sleep(Duration::from_millis(500));
                world.set_unused(false);
            }
            "message" => {
                let window = world.window("EndMessageWindow");
                let block = world.block(&window, "Txt_Message");
                world::set_text(block, text);
                world::open(block);
            }
            "tutorial" => {
                let window = world.window("BattleGuide_C");
                for (name, text) in [("Txt_Title", "Basics of Battle"), ("Txt_Info", text)] {
                    let block = world.block(&window, name);
                    world::set_text(block, text);
                    world::open(block);
                }
            }
            "other" => {
                let window = world.window("EndPauseMenu");
                let block = world.block(&window, "Txt_Pause");
                world::set_text(block, text);
                world::open(block);
            }
            _ => process::exit(1),
        }
    }
}
