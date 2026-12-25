use serde::{Deserialize, Serialize};

/// A point in physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// A screen rectangle in physical pixels, `[left, top, right, bottom]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "[i32; 4]", into = "[i32; 4]")]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<[i32; 4]> for Rect {
    fn from([left, top, right, bottom]: [i32; 4]) -> Self {
        Self { left, top, right, bottom }
    }
}

impl From<Rect> for [i32; 4] {
    fn from(r: Rect) -> Self {
        [r.left, r.top, r.right, r.bottom]
    }
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
    pub fn has_area(&self) -> bool {
        self.width() > 0 && self.height() > 0
    }
    pub fn centre(&self) -> Point {
        Point { x: self.left + self.width() / 2, y: self.top + self.height() / 2 }
    }
    pub fn contains(&self, other: &Rect) -> bool {
        other.left >= self.left && other.top >= self.top && other.right <= self.right && other.bottom <= self.bottom
    }
}

/// UI Automation control types deskhelper distinguishes; any other reads as `Other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlType {
    Button,
    CheckBox,
    ComboBox,
    Document,
    Edit,
    Group,
    Hyperlink,
    Image,
    List,
    ListItem,
    Menu,
    MenuBar,
    MenuItem,
    Pane,
    RadioButton,
    ScrollBar,
    Tab,
    TabItem,
    Text,
    TitleBar,
    ToolBar,
    Tree,
    TreeItem,
    Window,
    #[serde(other)]
    Other,
}

/// Whether an editable field holds text (D29). Never the text itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Filled {
    True,
    False,
    Unknown,
}

/// One element of a snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Element {
    #[serde(rename = "ref")]
    pub id: u32,
    #[serde(default)]
    pub name: String,
    pub control_type: ControlType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation_id: Option<String>,
    pub rect: Rect,
    pub enabled: bool,
    pub offscreen: bool,
    pub is_password: bool,
    /// Accepts typing: an `Edit`, or any element whose Value or Text pattern is not read-only (D31).
    #[serde(default)]
    pub editable: bool,
    pub filled: Filled,
    /// Holds the keyboard focus (D46).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub focused: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u32>,
}

impl Element {
    pub fn on_screen(&self) -> bool {
        self.rect.has_area() && !self.offscreen
    }
}

/// The foreground window's tree, as the Observer read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    /// Milliseconds since the Unix epoch.
    pub taken_at: u64,
    pub windows_build: u32,
    pub window_title: String,
    pub process_name: String,
    /// The window's process runs as administrator (D25).
    #[serde(default)]
    pub process_elevated: bool,
    pub elements: Vec<Element>,
    pub unreadable: u32,
}

impl Snapshot {
    /// The window's own rectangle: its first element when that is the window.
    pub fn window_rect(&self) -> Option<Rect> {
        self.elements.first().filter(|e| e.control_type == ControlType::Window).map(|e| e.rect)
    }
}

/// The stable description of an element (Contracts: Selector).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selector {
    pub control_type: ControlType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_pattern: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation_id: Option<String>,
    pub window_pattern: String,
}

fn pattern(text: &str) -> Option<regex::Regex> {
    regex::RegexBuilder::new(text).case_insensitive(true).build().ok()
}

impl Selector {
    pub fn validate(&self) -> Result<(), crate::Error> {
        if self.name.is_none() && self.name_pattern.is_none() {
            return Err(crate::Error::Invalid { field: "selector", reason: "name or name_pattern is required".into() });
        }
        for (field, p) in
            [("name_pattern", self.name_pattern.as_deref()), ("window_pattern", Some(&self.window_pattern))]
        {
            if let Some(p) = p {
                if pattern(p).is_none() {
                    return Err(crate::Error::Invalid { field, reason: format!("bad pattern {p}") });
                }
            }
        }
        Ok(())
    }

    /// Whether the snapshot's window is the one this selector lives in.
    pub fn matches_window(&self, snapshot: &Snapshot) -> bool {
        pattern(&self.window_pattern).is_some_and(|r| r.is_match(&snapshot.window_title))
    }

    /// Whether the element matches type and name; `automation_id` is only a hint.
    pub fn matches(&self, element: &Element) -> bool {
        if element.control_type != self.control_type {
            return false;
        }
        if let Some(name) = &self.name {
            if &element.name != name {
                return false;
            }
        }
        if let Some(p) = &self.name_pattern {
            if !pattern(p).is_some_and(|r| r.is_match(&element.name)) {
                return false;
            }
        }
        true
    }

    /// Every element of the snapshot it matches, none when the window does not match.
    pub fn find<'a>(&self, snapshot: &'a Snapshot) -> Vec<&'a Element> {
        if !self.matches_window(snapshot) {
            return Vec::new();
        }
        snapshot.elements.iter().filter(|e| self.matches(e)).collect()
    }
}
