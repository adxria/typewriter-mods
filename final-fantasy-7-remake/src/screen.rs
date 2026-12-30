//! Decides which text of the windows is worth sending, and when.

use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

use crate::{
    engine::Engine,
    markup,
    memory::Memory,
    widgets::{Block, Widgets, Window},
};

/// Where a text is sent when it appears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Subtitle,
    Message,
    Tip,
}

/// What a text is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Shown(Place),
    /// It is something to read, which is sent when the key is pressed.
    Page,
    /// It belongs to the frame of the menu, which explains what is selected.
    Menu,
}

/// The windows that matter, and the names of the blocks in them. Without names, every
/// block counts.
const WINDOWS: &[(&str, Role, &[&str])] = &[
    ("EndSubtitle", Role::Shown(Place::Subtitle), &[]),
    ("EndMessageWindow", Role::Shown(Place::Message), &[]),
    (
        "EndLoadingScreen",
        Role::Shown(Place::Tip),
        &["Txt_TipsTitle", "Txt_Info"],
    ),
    ("EndMainManualDetailMenu", Role::Page, &[]),
    ("EndStoryDetailWindow", Role::Page, &[]),
    ("EndEnemyDetailWindow", Role::Page, &[]),
    ("EndMainMenu", Role::Menu, &[]),
];

/// The block in the frame of the menu with the explanation.
const EXPLANATION: &str = "HelpText";

/// Finds out what the text of a block is for, and which of its windows decides it.
/// `tutorials` are the classes of the windows with tutorials.
pub fn role(block: &str, windows: &[Window], tutorials: &[Rc<str>]) -> Option<(Role, usize)> {
    let is_tutorial = |window: &Window| {
        let mut family = window.family.iter();
        family.any(|name| tutorials.contains(name) || name.contains("Tutorial"))
    };
    // The outermost one, so that all parts of a tutorial stay together.
    if let Some(window) = windows.iter().rposition(is_tutorial) {
        return Some((Role::Shown(Place::Tip), window));
    }
    WINDOWS.iter().find_map(|(class, role, names)| {
        let window = windows
            .iter()
            .position(|window| window.family.iter().any(|name| &**name == *class))?;
        (names.is_empty() || names.contains(&block)).then_some((*role, window))
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// A new text has appeared.
    Text(usize, Place, String),
    /// The text of this window is gone.
    End(usize),
    /// The window of a subtitle has disappeared for now, or is back.
    Hidden(usize, bool),
}

/// What a window shows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct View {
    place: Place,
    text: String,
    is_shown: bool,
}

#[derive(Default)]
pub struct Screen {
    windows: HashMap<usize, Follower>,
}

/// Follows the text of a window.
#[derive(Default)]
struct Follower {
    /// What a closed window had when it was found. It can be from the time when the
    /// window was designed, so it does not count before the window is shown.
    design: Option<String>,
    /// A text counts when it stays the same for two looks, because the game can fill
    /// the blocks one after the other.
    last: String,
    sent: String,
    /// Nobody could check yet whether the mod sees right if a window is shown. So this
    /// is empty until the player has seen the text.
    is_hidden: Option<bool>,
}

impl Screen {
    pub fn tick(&mut self, engine: &Engine<impl Memory>, widgets: &Widgets) -> Vec<Event> {
        self.follow(&views(engine, widgets))
    }

    fn follow(&mut self, views: &BTreeMap<usize, View>) -> Vec<Event> {
        let mut events = Vec::new();
        self.windows.retain(|window, follower| {
            let is_there = views.contains_key(window);
            if !is_there && !follower.sent.is_empty() {
                events.push(Event::End(*window));
            }
            is_there
        });
        for (&window, view) in views {
            let follower = self.windows.entry(window).or_insert_with(|| Follower {
                design: Some(view.text.clone()),
                ..Follower::default()
            });
            if view.is_shown || follower.design.as_ref() != Some(&view.text) {
                follower.design = None;
            }
            // A closed window can still have its last text. But a new subtitle always
            // counts, see above.
            let is_subtitle = view.place == Place::Subtitle;
            let text = if view.is_shown || (is_subtitle && follower.design.is_none()) {
                &*view.text
            } else {
                ""
            };
            if follower.last != text {
                text.clone_into(&mut follower.last);
                continue;
            }
            if follower.sent != text {
                if !follower.sent.is_empty() {
                    events.push(Event::End(window));
                }
                text.clone_into(&mut follower.sent);
                follower.is_hidden = None;
                if !text.is_empty() {
                    events.push(Event::Text(window, view.place, text.to_owned()));
                }
            }
            let is_hidden = !view.is_shown;
            if view.is_shown || follower.is_hidden.is_some() {
                let was_hidden = follower.is_hidden.replace(is_hidden).unwrap_or(false);
                if is_subtitle && !text.is_empty() && was_hidden != is_hidden {
                    events.push(Event::Hidden(window, is_hidden));
                }
            }
        }
        events
    }
}

fn views(engine: &Engine<impl Memory>, widgets: &Widgets) -> BTreeMap<usize, View> {
    let mut parts: BTreeMap<usize, (Place, bool, Vec<String>)> = BTreeMap::new();
    for block in widgets.blocks() {
        let Some((Role::Shown(place), window)) = block.role() else {
            continue;
        };
        let (_, is_shown, texts) =
            parts
                .entry(window.address)
                .or_insert((place, false, Vec::new()));
        if let Some(text) = readable(engine, widgets, block, window) {
            *is_shown |= widgets.is_shown(engine, block);
            texts.push(text);
        }
    }
    parts
        .into_iter()
        .map(|(window, (place, is_shown, texts))| {
            let view = View {
                place,
                text: join(texts),
                is_shown,
            };
            (window, view)
        })
        .collect()
}

/// Returns the text for the key: the page that is open, or else the explanation of what
/// is selected in the menu.
pub fn describe(engine: &Engine<impl Memory>, widgets: &Widgets) -> Option<String> {
    let page = widgets
        .blocks()
        .filter_map(|block| match block.role()? {
            (Role::Page, window) if widgets.is_shown(engine, block) => {
                readable(engine, widgets, block, window)
            }
            _ => None,
        })
        .collect();
    let page = join(page);
    if !page.is_empty() {
        return Some(page);
    }
    let menu = widgets.blocks().find_map(|block| match block.role()? {
        (Role::Menu, window) if widgets.is_shown(engine, block) => Some(window),
        _ => None,
    })?;
    let block = widgets.named(engine, menu, EXPLANATION)?;
    readable(engine, widgets, block, menu)
}

fn readable(
    engine: &Engine<impl Memory>,
    widgets: &Widgets,
    block: &Block,
    window: &Window,
) -> Option<String> {
    let text = widgets.text(engine, block)?;
    if text.is_empty() || markup::is_id(&text) || widgets.is_hidden(engine, block, window) {
        return None;
    }
    Some(markup::plain(&text)).filter(|text| !text.is_empty())
}

/// Leaves out what is there twice, such as the shadow of a text.
fn join(texts: Vec<String>) -> String {
    let mut different: Vec<String> = Vec::new();
    for text in texts {
        if !different.contains(&text) {
            different.push(text);
        }
    }
    different.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        engine::Places,
        world::{self, COLLAPSED, Globals, VISIBLE, World},
    };

    /// The memory of the test itself.
    struct Own;

    impl Memory for Own {
        fn read(&self, address: usize, buffer: &mut [u8]) -> bool {
            // Only addresses of the world are read, or small ones.
            let is_right = address > 0x1_0000;
            if is_right {
                let source = address as *const u8;
                unsafe { source.copy_to(buffer.as_mut_ptr(), buffer.len()) };
            }
            is_right
        }
    }

    const WINDOW: usize = 1;

    fn look(screen: &mut Screen, place: Place, text: &str, is_shown: bool) -> Vec<Event> {
        let view = View {
            place,
            text: text.to_owned(),
            is_shown,
        };
        let views = BTreeMap::from([(WINDOW, view)]);
        // The first look only notices the text.
        let mut events = screen.follow(&views);
        events.extend(screen.follow(&views));
        events
    }

    fn text(place: Place, text: &str) -> Event {
        Event::Text(WINDOW, place, text.to_owned())
    }

    #[test]
    fn follows_subtitles() {
        let mut screen = Screen::default();
        let mut look = |text, is_shown| look(&mut screen, Place::Subtitle, text, is_shown);
        assert_eq!(look("Design", false), []);
        assert_eq!(look("一", true), [text(Place::Subtitle, "一")]);
        assert_eq!(look("一", true), []);
        // The game is paused.
        assert_eq!(look("一", false), [Event::Hidden(WINDOW, true)]);
        assert_eq!(look("一", true), [Event::Hidden(WINDOW, false)]);
        assert_eq!(
            look("二", true),
            [Event::End(WINDOW), text(Place::Subtitle, "二")]
        );
        assert_eq!(look("", true), [Event::End(WINDOW)]);
        assert_eq!(look("二", true), [text(Place::Subtitle, "二")]);
        assert_eq!(screen.follow(&BTreeMap::new()), [Event::End(WINDOW)]);
    }

    #[test]
    fn sends_subtitles_that_seem_to_be_hidden() {
        let mut screen = Screen::default();
        look(&mut screen, Place::Subtitle, "", false);
        assert_eq!(
            look(&mut screen, Place::Subtitle, "一", false),
            // It is not paused, because nobody has seen it yet.
            [text(Place::Subtitle, "一")]
        );
        assert_eq!(look(&mut screen, Place::Subtitle, "一", true), []);
        assert_eq!(
            look(&mut screen, Place::Subtitle, "一", false),
            [Event::Hidden(WINDOW, true)]
        );
    }

    #[test]
    fn sends_the_first_subtitle_of_a_window_that_opens_late() {
        let mut screen = Screen::default();
        assert_eq!(look(&mut screen, Place::Subtitle, "一", false), []);
        assert_eq!(
            look(&mut screen, Place::Subtitle, "一", true),
            [text(Place::Subtitle, "一")]
        );
    }

    #[test]
    fn waits_until_messages_are_shown() {
        let mut screen = Screen::default();
        let mut look = |text, is_shown| look(&mut screen, Place::Message, text, is_shown);
        assert_eq!(look("一", false), []);
        assert_eq!(look("一", true), [text(Place::Message, "一")]);
        assert_eq!(look("一", false), [Event::End(WINDOW)]);
        assert_eq!(look("一", true), [text(Place::Message, "一")]);
    }

    #[test]
    fn joins_different_texts() {
        let texts = ["名前", "文", "文"].map(str::to_owned).to_vec();
        assert_eq!(join(texts), "名前\n文");
    }

    #[test]
    fn describes_what_is_selected() {
        let globals = Box::leak(Box::new(Globals::NEW));
        let places = Places::at(globals.objects(), globals.names());
        let mut world = World::new(globals);
        let menu = world.window("EndMainMenu");
        let title = world.block(&menu, "Title");
        let help = world.block(&menu, "Help");
        world::set_help_text(&menu, help);
        world::set_text(title, "アイテム");
        world::set_text(help, "HPを<color=green>回復</color>する");
        let engine = Engine::new(Own, &places).ok().unwrap();
        let mut widgets = Widgets::default();
        widgets.search(&engine);

        assert_eq!(describe(&engine, &widgets), None);
        world::open(title);
        world::open(help);
        let expected = Some("HPを回復する".to_owned());
        assert_eq!(describe(&engine, &widgets), expected);
        world::set_visibility(menu.panel, COLLAPSED);
        assert_eq!(describe(&engine, &widgets), None);
        world::set_visibility(menu.panel, VISIBLE);
        assert_eq!(describe(&engine, &widgets), expected);
        world::close(help);
        world::close(title);
        assert_eq!(describe(&engine, &widgets), None);
    }
}
