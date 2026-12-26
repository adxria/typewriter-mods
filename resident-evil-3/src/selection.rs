//! Sends the selected item of a menu or the inventory when a key is pressed.

use std::{
    ffi::{c_uint, c_void},
    sync::atomic::{AtomicBool, AtomicU16, Ordering},
};

use re_engine::{
    Feature, Result,
    api::{self, Argument, Object},
    components, is_shown, message,
    text::clean,
    texts,
};

use crate::send;

const WM_KEYDOWN: c_uint = 0x0100;

/// Set in the message if the key was already down.
const REPEATED: isize = 1 << 30;

static FEATURE: Feature = Feature::new("sending the selected item");

static KEY: AtomicU16 = AtomicU16::new(0);

/// The key was pressed. The text is read later, on the thread of the game.
static REQUESTED: AtomicBool = AtomicBool::new(false);

pub fn start(key: u16) {
    KEY.store(key, Ordering::Relaxed);
    FEATURE.start(|| {
        api::on_message(watch_key)?;
        api::on_application_entry(c"UpdateBehavior", before_update)
    });
}

extern "C" fn watch_key(_: *mut c_void, message: c_uint, key: usize, details: isize) -> bool {
    if message == WM_KEYDOWN
        && key == usize::from(KEY.load(Ordering::Relaxed))
        && details & REPEATED == 0
    {
        REQUESTED.store(true, Ordering::Relaxed);
    }
    true
}

extern "C" fn before_update() {
    if REQUESTED.load(Ordering::Relaxed) {
        REQUESTED.store(false, Ordering::Relaxed);
        FEATURE.run(|| {
            let item = match item_in_inventory()? {
                Some(item) => Some(item),
                None => item_in_menu()?,
            };
            if let Some(item) = item {
                send("item", item);
                FEATURE.succeeded();
            }
            Ok(())
        });
    }
}

/// The name and description that the inventory shows.
fn item_in_inventory() -> Result<Option<String>> {
    for caption in components("offline.gui.EsInventoryCaptionBehavior")? {
        if !is_drawn(caption)? {
            continue;
        }
        let mut parts = Vec::new();
        // The strings stay when the inventory is closed or another tab is open.
        for (field, element) in [("NameStr", "NameText"), ("DetailStr", "DetailText")] {
            let Some(element) = caption.field(element)? else {
                continue;
            };
            if is_shown(element)? {
                let text = caption.field(field)?.map(Object::to_text);
                parts.extend(text.map(|text| clean(&text)));
            }
        }
        parts.retain(|text| !text.is_empty());
        if !parts.is_empty() {
            return Ok(Some(parts.join("\n")));
        }
    }
    Ok(None)
}

/// The selected line of the menu that reacts to the keyboard, and what the game
/// says about it.
fn item_in_menu() -> Result<Option<String>> {
    let lists = api::type_of("via.gui.ItemsControl")?;
    let mut best: Option<(usize, Object, Object)> = None;
    for gui in components("via.gui.GUI")? {
        if !gui.call("get_Enabled", &[])?.bool() || !is_drawn(gui)? {
            continue;
        }
        let Some(view) = gui.get("get_View")? else {
            continue;
        };
        let lists = gui.call("findObjects(System.Type)", &[Argument::Object(lists)])?;
        for list in lists.object().map_or(Ok(Vec::new()), Object::items)? {
            let Some(item) = active_item(list)? else {
                continue;
            };
            // A menu inside another one is the one in use.
            let depth = depth(list)?;
            if best.is_none_or(|(deepest, ..)| depth > deepest) {
                best = Some((depth, view, item));
            }
        }
    }
    let Some((_, view, item)) = best else {
        return Ok(None);
    };

    let mut parts = texts(item, &|_| Ok(false))?;
    match guide()? {
        Some(guide) => parts.push(guide),
        // Some menus and questions have their own explanation.
        None => parts.extend(texts(view, &|control| {
            control.is_a("via.gui.ItemsControl")
        })?),
    }
    Ok(Some(parts.join("\n")))
}

/// The selected item, if this list is the one that the player uses.
fn active_item(list: Object) -> Result<Option<Object>> {
    for property in ["get_ActualVisible", "get_Interactive", "get_UseFocus"] {
        if !list.call(property, &[])?.bool() {
            return Ok(None);
        }
    }
    // Tabs stay selected while the player is in the list below them.
    let name = list.call("get_Name", &[])?.string().unwrap_or_default();
    if name.contains("tab") {
        return Ok(None);
    }
    let Some(item) = list.get("get_SelectedItem")? else {
        return Ok(None);
    };
    let state = item.call("get_PlayState", &[])?.string();
    Ok((state.as_deref() == Some("SELECT")).then_some(item))
}

fn depth(control: Object) -> Result<usize> {
    let mut depth = 0;
    let mut parent = control.get("get_Parent")?;
    while let Some(control) = parent {
        depth += 1;
        parent = control.get("get_Parent")?;
    }
    Ok(depth)
}

/// The explanation at the bottom of the screen.
fn guide() -> Result<Option<String>> {
    for guide in components("offline.gui.GeneralGuideBehavior")? {
        if !is_drawn(guide)? {
            continue;
        }
        let named = message(guide.guid_field("MsgId")?)?;
        let own = guide.field("MsgStr")?.map(Object::to_text);
        let text = clean(&if named.is_empty() {
            own.unwrap_or_default()
        } else {
            named
        });
        if !text.is_empty() {
            return Ok(Some(text));
        }
    }
    Ok(None)
}

fn is_drawn(component: Object) -> Result<bool> {
    let object = component.get("get_GameObject")?;
    object.map_or(Ok(false), |object| Ok(object.call("get_Draw", &[])?.bool()))
}
