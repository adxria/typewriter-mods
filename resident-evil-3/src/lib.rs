//! Sends the text of Resident Evil 3 Remake to typewriter.

mod notes;
mod selection;
mod subtitles;

use std::{process, sync::OnceLock};

use re_engine::{
    Game, Result, Sender, Spoken, Tab,
    api::{self, Param, Version},
    config::Config,
};

const CONFIG_FILE: &str = "typewriter_re3.toml";
const DEFAULTS: Config = Config {
    port: 7373,
    key: b'X' as u16,
};

const SUBTITLE: &str = "subtitle";
const NOTE: &str = "note";
const ITEM: &str = "item";

const GAME: Game = Game {
    name: "RESIDENT EVIL 3",
    tabs: &[
        Tab {
            id: SUBTITLE,
            name: "Subtitles",
        },
        Tab {
            id: NOTE,
            name: "Notes",
        },
        Tab {
            id: ITEM,
            name: "Items",
        },
    ],
};

static SENDER: OnceLock<Sender> = OnceLock::new();

fn send(tab: &'static str, text: String) {
    if let Some(sender) = SENDER.get() {
        sender.send(tab, text);
    }
}

fn speak(tab: &'static str, text: String) -> Option<Spoken> {
    SENDER.get()?.speak(tab, text)
}

#[unsafe(no_mangle)]
extern "C" fn reframework_plugin_required_version(version: &mut Version) {
    *version = Version::required(c"RE3");
}

#[unsafe(no_mangle)]
extern "C" fn reframework_plugin_initialize(param: *const Param) -> bool {
    unsafe { api::initialize(param) };
    if let Err(error) = start() {
        api::log_error(&error);
    }
    // REFramework would unload the mod after `false`, although the game may
    // already call it.
    true
}

fn start() -> Result<()> {
    let config = Config::load(CONFIG_FILE, DEFAULTS).unwrap_or_else(|error| {
        api::log_error(&format!("{error}. The default settings apply."));
        DEFAULTS
    });
    let sender = Sender::start(config.port, GAME, process::id(), api::log_error)
        .map_err(|error| format!("could not start the thread that sends text: {error}"))?;
    let _ = SENDER.set(sender);

    subtitles::start();
    notes::start();
    selection::start(config.key);
    api::log_info("ready");
    Ok(())
}
