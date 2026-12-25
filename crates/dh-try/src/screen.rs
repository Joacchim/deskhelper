//! A screen made of recorded pages: clicking an element moves to the page its `clicks` entry names.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use dh_ports::{Hit, PortError, PortResult, ScreenReader};
use dh_types::{Filled, Point, Rect, Snapshot};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub name: String,
    pub snapshot: Snapshot,
    /// Element ref, as text, to the name of the page that clicking it shows.
    #[serde(default)]
    pub clicks: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pages {
    pub start: String,
    pub pages: Vec<Page>,
}

impl Pages {
    /// Parses a pages file and checks that every page it names exists.
    pub fn parse(text: &str) -> Result<Self, String> {
        let pages: Pages = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let known = |name: &str| pages.pages.iter().any(|p| p.name == name);
        if !known(&pages.start) {
            return Err(format!("start page {} is not in the file", pages.start));
        }
        for page in &pages.pages {
            for (element, target) in &page.clicks {
                if !known(target) {
                    return Err(format!("page {}: clicking {element} leads to unknown page {target}", page.name));
                }
                let id: u32 = element.parse().map_err(|_| format!("page {}: {element} is not a ref", page.name))?;
                if !page.snapshot.elements.iter().any(|e| e.id == id) {
                    return Err(format!("page {}: no element {id} to click", page.name));
                }
            }
        }
        Ok(pages)
    }
}

/// What clicking did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Clicked {
    MovedTo(String),
    NothingHappens,
    NoSuchElement,
}

/// What typing into an element did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    Filled,
    /// A password field: it holds text, which Windows does not report (D29).
    Hidden,
    NotAField,
    NoSuchElement,
}

#[derive(Debug)]
struct State {
    pages: Pages,
    current: String,
}

/// The pages and the one currently shown, shared by the runner's ports and the keyboard thread.
#[derive(Debug, Clone)]
pub struct PageScreen(Arc<Mutex<State>>);

impl PageScreen {
    pub fn new(pages: Pages) -> Self {
        let current = pages.start.clone();
        Self(Arc::new(Mutex::new(State { pages, current })))
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut state)
    }

    pub fn page(&self) -> Page {
        self.with(|s| s.pages.pages.iter().find(|p| p.name == s.current).cloned()).unwrap_or_else(|| Page {
            name: String::new(),
            snapshot: empty(),
            clicks: BTreeMap::new(),
        })
    }

    /// Gives the keyboard focus to element `id` of the current page, and runs `f` on it.
    fn focus<T>(&self, id: u32, f: impl FnOnce(&mut dh_types::Element) -> T) -> Option<T> {
        self.with(|s| {
            let current = s.current.clone();
            let page = s.pages.pages.iter_mut().find(|p| p.name == current)?;
            page.snapshot.elements.iter().find(|e| e.id == id)?;
            for e in &mut page.snapshot.elements {
                e.focused = e.id == id;
            }
            page.snapshot.elements.iter_mut().find(|e| e.id == id).map(f)
        })
    }

    pub fn click(&self, id: u32) -> Clicked {
        let page = self.page();
        if self.focus(id, |_| ()).is_none() {
            return Clicked::NoSuchElement;
        }
        match page.clicks.get(&id.to_string()) {
            Some(target) => {
                self.go(target);
                Clicked::MovedTo(target.clone())
            }
            None => Clicked::NothingHappens,
        }
    }

    /// Types into field `id`, which takes the focus, as the person would.
    pub fn type_into(&self, id: u32) -> Typed {
        let editable = self.page().snapshot.elements.iter().find(|e| e.id == id).map(|e| e.editable);
        match editable {
            None => Typed::NoSuchElement,
            Some(false) => Typed::NotAField,
            Some(true) => self
                .focus(id, |e| {
                    if e.is_password {
                        e.filled = Filled::Unknown;
                        Typed::Hidden
                    } else {
                        e.filled = Filled::True;
                        Typed::Filled
                    }
                })
                .unwrap_or(Typed::NoSuchElement),
        }
    }

    /// Shows `name`; false when the file has no such page.
    pub fn go(&self, name: &str) -> bool {
        self.with(|s| {
            let exists = s.pages.pages.iter().any(|p| p.name == name);
            if exists {
                s.current = name.to_string();
            }
            exists
        })
    }

    /// The element whose rectangle is exactly `rect` on the current page, for naming a box.
    pub fn element_with_rect(&self, rect: Rect) -> Option<dh_types::Element> {
        self.page().snapshot.elements.into_iter().find(|e| e.rect == rect)
    }
}

fn empty() -> Snapshot {
    Snapshot {
        taken_at: 0,
        windows_build: 0,
        window_title: String::new(),
        process_name: String::new(),
        process_elevated: false,
        elements: Vec::new(),
        unreadable: 0,
    }
}

impl ScreenReader for PageScreen {
    fn snapshot(&self) -> PortResult<Snapshot> {
        let mut snapshot = self.page().snapshot;
        if snapshot.elements.is_empty() {
            return Err(PortError::new("ScreenReader", true, "no page shown"));
        }
        snapshot.taken_at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        Ok(snapshot)
    }

    fn element_at(&self, point: Point) -> PortResult<Option<Hit>> {
        let snapshot = self.page().snapshot;
        let probe = Rect { left: point.x, top: point.y, right: point.x + 1, bottom: point.y + 1 };
        // The innermost element is the smallest one containing the point.
        let hit = snapshot
            .elements
            .iter()
            .filter(|e| e.on_screen() && e.rect.contains(&probe))
            .min_by_key(|e| i64::from(e.rect.width()) * i64::from(e.rect.height()));
        Ok(hit.map(|e| Hit { element: e.clone(), window_title: snapshot.window_title.clone() }))
    }
}
