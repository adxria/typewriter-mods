//! Sends the whole text of a note when it is opened.

use std::{
    cell::Cell,
    ffi::{c_int, c_void},
    sync::{
        OnceLock,
        atomic::{AtomicI32, Ordering},
    },
};

use re_engine::{
    Feature, Result,
    api::{self, Argument, Method, Object},
    message,
    text::clean,
};

use crate::send;

const VIEWER: &str = "offline.gui.EsFileBehavior";
const FILES: &str = "offline.gamemastering.UIFileManager";

/// The viewer shows a note in full. The list of notes only shows a preview.
const FULL_VIEW: i32 = 2;

/// Notes have a few pages. This only guards against wrong numbers.
const MAX_PAGES: i32 = 100;

const NO_NOTE: i32 = -1;

static FEATURE: Feature = Feature::new("sending notes");
static GET_PAGE: OnceLock<Method> = OnceLock::new();

/// The note that is open and has been sent.
static OPEN_NOTE: AtomicI32 = AtomicI32::new(NO_NOTE);

thread_local! {
    /// The viewer whose method is running. The game has only one viewer, so
    /// methods that call each other are no problem.
    static CALLED_VIEWER: Cell<Option<Object>> = const { Cell::new(None) };
}

pub fn start() {
    FEATURE.start(|| {
        let page = Method::find("via.gui.message", "getMessageId(System.Guid, System.Int32)")?;
        let _ = GET_PAGE.set(page);

        // A note is opened directly, after another note, or from its preview.
        let open = format!(
            "open(offline.File.ID, {VIEWER}.ViewMode, System.Boolean, System.Int32, \
             System.Action, System.Action)"
        );
        let opening = [open.as_str(), "open()", "change"].map(|name| Method::find(VIEWER, name));
        let closing = ["close", "closeAnyway"].map(|name| Method::find(VIEWER, name));
        for method in opening {
            method?.hook(Some(before_opening), Some(after_opening))?;
        }
        for method in closing {
            method?.hook(Some(before_closing), None)?;
        }
        Ok(())
    });
}

extern "C" fn before_opening(
    _: c_int,
    arguments: *const usize,
    _: *const *mut c_void,
    _: u64,
) -> c_int {
    FEATURE.run(|| {
        // Without this, an error would leave the viewer of an earlier call.
        CALLED_VIEWER.set(None);
        CALLED_VIEWER.set(unsafe { api::hooked_object(arguments, 1, VIEWER) }?);
        Ok(())
    });
    api::CALL_ORIGINAL
}

extern "C" fn after_opening(_: *mut usize, _: *mut c_void, _: u64) {
    FEATURE.run(|| CALLED_VIEWER.get().map_or(Ok(()), send_new_note));
}

extern "C" fn before_closing(
    _: c_int,
    arguments: *const usize,
    _: *const *mut c_void,
    _: u64,
) -> c_int {
    FEATURE.run(|| {
        if unsafe { api::hooked_object(arguments, 1, VIEWER) }?.is_some() {
            OPEN_NOTE.store(NO_NOTE, Ordering::Relaxed);
        }
        Ok(())
    });
    api::CALL_ORIGINAL
}

fn send_new_note(viewer: Object) -> Result<()> {
    let is_open = viewer.call("get_ViewModeValue", &[])?.int() == FULL_VIEW
        && !viewer.call("get_IsTutorialDisp", &[])?.bool();
    let note = if is_open {
        viewer.call("get_FileId", &[])?.int()
    } else {
        NO_NOTE
    };
    if OPEN_NOTE.swap(note, Ordering::Relaxed) != note && note != NO_NOTE {
        let last_page = viewer.call("get_LastPage", &[])?.int();
        send("note", read(note, last_page)?);
        FEATURE.succeeded();
    }
    Ok(())
}

/// The title and all pages, separated by empty lines.
fn read(note: i32, last_page: i32) -> Result<String> {
    let title = api::managed_singleton(FILES)?
        .ok_or("the list of notes is missing")?
        .field("FileMessageTable")?
        .ok_or("the texts of the notes are missing")?
        .call("get_Item", &[Argument::Int(note)])?
        .guid();
    let get_page = GET_PAGE.get().ok_or("not started")?;

    // The pages follow the title.
    let mut parts = Vec::new();
    for page in 0..=last_page.min(MAX_PAGES) {
        let name = get_page.call_static(&[Argument::Guid(&title), Argument::Int(page)])?;
        let text = clean(&message(name.guid())?);
        if !text.is_empty() {
            parts.push(text);
        }
    }
    Ok(parts.join("\n\n"))
}
