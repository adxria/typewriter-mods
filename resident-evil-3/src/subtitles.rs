//! Sends subtitles when they appear, and says when they are over.
//!
//! The game hands over all subtitles of a cutscene at once and then turns their
//! pages, so every page has to wait for its turn.

use std::{
    ffi::{c_int, c_void},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use re_engine::{
    Feature, Result, Spoken,
    api::{self, Kept, Method, Object},
    message,
    text::{Page, pages},
};

use crate::{SUBTITLE, speak};

const SUBTITLES: &str = "offline.gui.SubTitleBehavior";

/// A place on the screen for subtitles. The game has a few and reuses them.
const PLACE: &str = "offline.gui.SubTitleBehavior.Element";

static FEATURE: Feature = Feature::new("sending subtitles");

/// The subtitles on the screen. Most of the time there are none.
static SHOWN: Mutex<Vec<Subtitle>> = Mutex::new(Vec::new());

struct Subtitle {
    place: Kept,
    pages: Vec<Page>,
    progress: Progress,
    last_frame: Instant,
    /// The page that was sent last.
    line: Option<Spoken>,
}

pub fn start() {
    FEATURE.start(|| {
        let start = |text| Method::find(SUBTITLES, &format!("startDisp({PLACE}, {text})"));
        start("System.Guid")?.hook(Some(before_named), None)?;
        start("System.String")?.hook(Some(before_unnamed), None)?;
        api::on_application_entry(c"UpdateBehavior", before_update)
    });
}

/// The text comes by the name of its message.
extern "C" fn before_named(
    _: c_int,
    arguments: *const usize,
    _: *const *mut c_void,
    _: u64,
) -> c_int {
    before_start(arguments, || {
        message(unsafe { api::hooked_guid(arguments, 3) })
    })
}

/// The text comes directly.
extern "C" fn before_unnamed(
    _: c_int,
    arguments: *const usize,
    _: *const *mut c_void,
    _: u64,
) -> c_int {
    before_start(arguments, || {
        let text = unsafe { api::hooked_object(arguments, 3, "System.String") }?;
        Ok(text.map(Object::to_text).unwrap_or_default())
    })
}

fn before_start(arguments: *const usize, text: impl FnOnce() -> Result<String>) -> c_int {
    FEATURE.run(|| {
        let Some(place) = unsafe { api::hooked_object(arguments, 2, PLACE) }? else {
            return Ok(());
        };
        let subtitle = Subtitle {
            place: Kept::new(place)?,
            pages: pages(&text()?),
            progress: Progress::default(),
            last_frame: Instant::now(),
            line: None,
        };
        let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
        shown.retain(|other| other.place.object() != place);
        shown.push(subtitle);
        Ok(())
    });
    api::CALL_ORIGINAL
}

/// Runs on every frame.
extern "C" fn before_update() {
    FEATURE.run(|| {
        let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
        let mut result = Ok(());
        shown.retain_mut(|subtitle| {
            subtitle.update().unwrap_or_else(|error| {
                result = Err(error);
                false
            })
        });
        result
    });
}

impl Subtitle {
    /// Sends the page that has appeared, and what happens to it. Returns whether
    /// the subtitle is still on the screen.
    fn update(&mut self) -> Result<bool> {
        let place = self.place.object();
        if !place.call("get_IsUse", &[])?.bool() {
            return Ok(false);
        }
        let Some(text) = place.get("get_TextElem")? else {
            return Ok(false);
        };
        let passed = self.last_frame.elapsed();
        self.last_frame = Instant::now();
        // The game hides subtitles while it is paused.
        let is_paused = !text.call("get_ActualVisible", &[])?.bool();
        if let Some(line) = &mut self.line {
            line.set_paused(is_paused);
        }
        if is_paused {
            return Ok(true);
        }
        let page = page_number(text)?;
        if page != self.progress.page {
            self.line = None;
        }
        if let Some(text) = self.progress.appeared(&self.pages, page, passed) {
            self.line = speak(SUBTITLE, text);
            FEATURE.succeeded();
        }
        Ok(true)
    }
}

fn page_number(text: Object) -> Result<usize> {
    // The upper half of the value is not part of the number.
    let page = text.call("get_PageIndex", &[])?.int() as u16;
    Ok(usize::from(page))
}

/// Which page the game has turned to.
#[derive(Default)]
struct Progress {
    page: usize,
    /// How long ago the page was turned, without the time in the pause menu.
    age: Duration,
    sent: bool,
}

impl Progress {
    /// The text of `page` if it has just appeared. `passed` is the time since
    /// the last frame.
    fn appeared(&mut self, pages: &[Page], page: usize, passed: Duration) -> Option<String> {
        if page == self.page {
            self.age += passed;
        } else {
            *self = Self {
                page,
                ..Self::default()
            };
        }
        let shown = pages.get(page)?;
        if self.sent || self.age.as_secs_f32() < shown.delay {
            return None;
        }
        self.sent = true;
        Some(shown.text.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_every_page_once_when_it_appears() {
        let pages = pages("<TIME 2,3><TIME 3,4><TIME 5,6>一つ<PAGE>二つ<PAGE>三つ");
        let mut progress = Progress::default();
        let mut after =
            |seconds, page| progress.appeared(&pages, page, Duration::from_secs_f32(seconds));
        assert_eq!(after(1.5, 0), None);
        assert_eq!(after(0.5, 0).as_deref(), Some("一つ"));
        assert_eq!(after(0.5, 0), None);
        assert_eq!(after(0.5, 1).as_deref(), Some("二つ"));
        assert_eq!(after(0.5, 1), None);
        // The third page is turned early.
        assert_eq!(after(0.5, 2), None);
        assert_eq!(after(0.9, 2), None);
        assert_eq!(after(0.1, 2).as_deref(), Some("三つ"));
        // After the last page, the game turns to one that does not exist.
        assert_eq!(after(1.0, 3), None);
    }
}
