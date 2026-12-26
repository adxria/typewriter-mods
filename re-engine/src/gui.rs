//! Reads the interface that the engine draws.

use std::sync::OnceLock;

use crate::{
    Result,
    api::{self, Argument, Guid, Method, Object},
    text::clean,
};

/// Deeper than any interface, in case of a loop.
const MAX_DEPTH: u32 = 32;

/// All components of a type in the current scene.
pub fn components(type_name: &str) -> Result<Vec<Object>> {
    let scene = api::call_native_singleton("via.SceneManager", "get_CurrentScene")?
        .object()
        .ok_or("there is no scene")?;
    let wanted = api::type_of(type_name)?;
    scene
        .call("findComponents(System.Type)", &[Argument::Object(wanted)])?
        .object()
        .map_or(Ok(Vec::new()), Object::items)
}

/// The text with this name in the language of the game.
pub fn message(name: Guid) -> Result<String> {
    static GET: OnceLock<Method> = OnceLock::new();
    if name.is_empty() {
        return Ok(String::new());
    }
    let get = match GET.get() {
        Some(get) => *get,
        None => {
            let found = Method::find("via.gui.message", "get(System.Guid)")?;
            *GET.get_or_init(|| found)
        }
    };
    let text = get.call_static(&[Argument::Guid(&name)])?.string();
    Ok(text.unwrap_or_default())
}

/// The text that a `via.gui.Text` shows, with its marks.
pub fn message_of_text(text: Object) -> Result<String> {
    let named = message(text.call("get_MessageId", &[])?.guid())?;
    // Texts with gaps for numbers are filled in by the game. In all others, the
    // own text can be a leftover from the design of the interface.
    if named.is_empty() || named.contains("{0") {
        return Ok(text.call("get_Message", &[])?.string().unwrap_or_default());
    }
    Ok(named)
}

/// Whether the engine really draws a `via.gui.Text`. A text that is hidden,
/// empty or waiting for its time has no size.
pub fn is_shown(text: Object) -> Result<bool> {
    Ok(text.call("get_ActualVisible", &[])?.bool()
        && text.call("get_DisplaySize", &[])?.width() > 0.0)
}

/// All texts that a control shows, from top to bottom. `skip` leaves out a
/// part of the interface.
pub fn texts(control: Object, skip: &dyn Fn(Object) -> Result<bool>) -> Result<Vec<String>> {
    let mut found = Vec::new();
    collect(control, skip, 0, &mut found)?;
    // The engine lists what it draws last first.
    found.reverse();
    Ok(found)
}

fn collect(
    control: Object,
    skip: &dyn Fn(Object) -> Result<bool>,
    depth: u32,
    found: &mut Vec<String>,
) -> Result<()> {
    if depth == MAX_DEPTH {
        return Ok(());
    }
    let mut next = control.get("get_Child")?;
    while let Some(child) = next {
        if child.call("get_Visible", &[])?.bool() && !skip(child)? {
            if child.is_a("via.gui.Text")? {
                if is_shown(child)? {
                    let text = clean(&message_of_text(child)?);
                    if !text.is_empty() {
                        found.push(text);
                    }
                }
            } else if child.is_a("via.gui.Control")? {
                collect(child, skip, depth + 1, found)?;
            }
        }
        next = child.get("get_Next")?;
    }
    Ok(())
}
