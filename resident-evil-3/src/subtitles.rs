//! Sends subtitles when they appear.
//!
//! The game hands over all subtitles of a cutscene at once and then turns their
//! pages, so every page has to wait for its turn.

use std::{
    ffi::{c_int, c_void},
    sync::{Mutex, PoisonError},
    time::Instant,
};

use re_engine::{
    Feature, Result,
    api::{self, Kept, Method, Object},
    message_of_text,
    text::{Page, pages},
};

use crate::send;

const SUBTITLES: &str = "offline.gui.SubTitleBehavior";

/// A place on the screen for subtitles. The game has a few and reuses them.
const PLACE: &str = "offline.gui.SubTitleBehavior.Element";

static FEATURE: Feature = Feature::new("sending subtitles");

/// The subtitles on the screen. Most of the time there are none.
static SHOWN: Mutex<Vec<Subtitle>> = Mutex::new(Vec::new());

struct Subtitle {
    place: Kept,
    started: Instant,
    /// Empty until the game has set the text.
    pages: Vec<Page>,
    /// The first page that has not been sent.
    next: usize,
}

pub fn start() {
    FEATURE.start(|| {
        // The text comes by its name or directly.
        for text in ["System.Guid", "System.String"] {
            Method::find(SUBTITLES, &format!("startDisp({PLACE}, {text})"))?
                .hook(Some(before_start), None)?;
        }
        api::on_application_entry(c"UpdateBehavior", before_update)
    });
}

extern "C" fn before_start(
    _: c_int,
    arguments: *const usize,
    _: *const *mut c_void,
    _: u64,
) -> c_int {
    FEATURE.run(|| {
        let place = unsafe { api::hooked_object(arguments, 2, PLACE) }?;
        let subtitle = Subtitle {
            place: Kept::new(place)?,
            started: Instant::now(),
            pages: Vec::new(),
            next: 0,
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
    /// Sends the page that has appeared. Returns whether the subtitle is still
    /// on the screen.
    fn update(&mut self) -> Result<bool> {
        let place = self.place.object();
        if !place.call("get_IsUse", &[])?.bool() {
            return Ok(false);
        }
        let Some(text) = place.get("get_TextElem")? else {
            return Ok(false);
        };
        if self.pages.is_empty() {
            self.pages = pages(&message_of_text(text)?);
        }
        let page = page_number(text)?;
        let elapsed = self.started.elapsed().as_secs_f32();
        if let Some(text) = appeared(&self.pages, &mut self.next, page, elapsed) {
            send("subtitle", text);
        }
        Ok(true)
    }
}

fn page_number(text: Object) -> Result<usize> {
    // The upper half of the value is not part of the number.
    let page = text.call("get_PageIndex", &[])?.int() as u16;
    Ok(usize::from(page))
}

/// The text of `page` if it has just appeared. `next` is the first page that has
/// not been sent, `elapsed` the time in seconds since the subtitle started.
fn appeared(pages: &[Page], next: &mut usize, page: usize, elapsed: f32) -> Option<String> {
    let shown = pages.get(page).filter(|_| page >= *next)?;
    // The first page can begin with a pause.
    let start = shown.time.map_or(0.0, |(start, _)| start);
    if page == 0 && elapsed < start {
        return None;
    }
    *next = page + 1;
    Some(shown.text.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_every_page_once_when_it_appears() {
        let pages = pages("<TIME 2,3><TIME 3,4>一つ<PAGE>二つ");
        let mut next = 0;
        assert_eq!(appeared(&pages, &mut next, 0, 0.5), None);
        assert_eq!(appeared(&pages, &mut next, 0, 2.0).as_deref(), Some("一つ"));
        assert_eq!(appeared(&pages, &mut next, 0, 2.5), None);
        assert_eq!(appeared(&pages, &mut next, 1, 3.0).as_deref(), Some("二つ"));
        assert_eq!(appeared(&pages, &mut next, 1, 3.5), None);
        assert_eq!(appeared(&pages, &mut next, 2, 4.0), None);
    }
}
