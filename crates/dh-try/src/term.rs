//! The terminal stands in for the panel, the box and the person's clicks.

use std::collections::VecDeque;
use std::io::BufRead;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};

use dh_guide::{Button, Input, InputSource};
use dh_ports::{BoxDrawer, Captions, PortResult};
use dh_types::{PictureHint, Rect};

use crate::screen::{Clicked, PageScreen, Typed};

pub const COMMANDS: &str = "\
  <text>        answer deskhelper, as if typed in the panel
  /help         press the help button (starts a session)
  /click <ref>  click an element of the current page; a field takes the focus
  /type <ref>   type into a field, which takes the focus
  /page <name>  jump to a page
  /screen       show the current page
  /done /repeat /stuck /yes /no   press a panel button
  /thanks /retry /abandon /helper  press a button deskhelper offers
  /close        close the panel (ends the session, resumable)
  /quit         leave";

/// One line typed at the keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Input(Input),
    Help,
    Click(u32),
    Type(u32),
    Page(String),
    Screen,
    Quit,
    Unknown(String),
    Empty,
}

pub fn parse(line: &str) -> Line {
    let line = line.trim();
    let mut words = line.split_whitespace();
    let Some(first) = words.next() else { return Line::Empty };
    if !first.starts_with('/') {
        return Line::Input(Input::Text(line.to_string()));
    }
    let arg = words.next();
    match (first, arg) {
        ("/help", None) => Line::Help,
        ("/screen", None) => Line::Screen,
        ("/quit", None) => Line::Quit,
        ("/done", None) => Line::Input(Input::Button(Button::Done)),
        ("/repeat", None) => Line::Input(Input::Button(Button::Repeat)),
        ("/stuck", None) => Line::Input(Input::Button(Button::Stuck)),
        ("/yes", None) => Line::Input(Input::Button(Button::Yes)),
        ("/no", None) => Line::Input(Input::Button(Button::No)),
        ("/thanks", None) => Line::Input(Input::Button(Button::Thanks)),
        ("/retry", None) => Line::Input(Input::Button(Button::Retry)),
        ("/abandon", None) => Line::Input(Input::Button(Button::Abandon)),
        ("/helper", None) => Line::Input(Input::Button(Button::AskHelper)),
        ("/close", None) => Line::Input(Input::Closed),
        ("/click", Some(r)) => r.parse().map_or_else(|_| Line::Unknown(line.to_string()), Line::Click),
        ("/type", Some(r)) => r.parse().map_or_else(|_| Line::Unknown(line.to_string()), Line::Type),
        ("/page", Some(name)) => Line::Page(name.to_string()),
        _ => Line::Unknown(line.to_string()),
    }
}

/// What the panel received and the runner has not handled yet.
#[derive(Debug, Clone, Default)]
pub struct Queue(Arc<Mutex<VecDeque<Input>>>);

impl Queue {
    pub fn push(&self, input: Input) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push_back(input);
    }
    pub fn clear(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}

impl InputSource for Queue {
    fn poll(&mut self, _now_ms: u64) -> Option<Input> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).pop_front()
    }
}

/// Requests for the main thread, which owns the runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Help,
    Quit,
}

pub fn show_page(screen: &PageScreen) {
    let page = screen.page();
    println!("  ┌ screen: {} — page «{}»", page.snapshot.window_title, page.name);
    for e in page.snapshot.elements.iter().skip(1) {
        let leads = page.clicks.get(&e.id.to_string()).map(|p| format!("  → {p}")).unwrap_or_default();
        let field = match (e.editable, e.filled) {
            (false, _) => String::new(),
            (true, filled) => format!("  (field, filled: {filled:?})"),
        };
        let field = if e.focused { format!("{field}  ← focus") } else { field };
        println!("  │ [{}] {:?} «{}»{field}{leads}", e.id, e.control_type, e.name);
    }
    println!("  └");
}

/// Reads the keyboard until it closes, routing each line.
pub fn keyboard(screen: PageScreen, queue: Queue, control: Sender<Control>) {
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        match parse(&line) {
            Line::Input(input) => queue.push(input),
            Line::Help => {
                let _ = control.send(Control::Help);
            }
            Line::Click(id) => match screen.click(id) {
                Clicked::MovedTo(_) => show_page(&screen),
                Clicked::NothingHappens => println!("  ([{id}] has the focus; the page stays)"),
                Clicked::NoSuchElement => println!("  (no element [{id}] on this page)"),
            },
            Line::Type(id) => match screen.type_into(id) {
                Typed::Filled => println!("  ([{id}] is filled and has the focus)"),
                Typed::Hidden => println!("  ([{id}] holds text Windows does not report, and has the focus)"),
                Typed::NotAField => println!("  ([{id}] is not a field)"),
                Typed::NoSuchElement => println!("  (no element [{id}] on this page)"),
            },
            Line::Page(name) => {
                if screen.go(&name) {
                    show_page(&screen);
                } else {
                    println!("  (no page «{name}»)");
                }
            }
            Line::Screen => show_page(&screen),
            Line::Quit => {
                let _ = control.send(Control::Quit);
                // A session may be running: leave at once rather than wait for it.
                std::process::exit(0);
            }
            Line::Unknown(l) => println!("  (unknown command {l})\n{COMMANDS}"),
            Line::Empty => {}
        }
    }
    let _ = control.send(Control::Quit);
}

/// Prints the box instead of drawing it.
pub struct TermBox(pub PageScreen);

impl BoxDrawer for TermBox {
    fn show(&mut self, rect: Rect, label: &str) -> PortResult<()> {
        let on = match self.0.element_with_rect(rect) {
            Some(e) => format!("[{}] {:?} «{}»", e.id, e.control_type, e.name),
            None => format!("{:?}", <[i32; 4]>::from(rect)),
        };
        println!("  ▭ box on {on}  label: {label}");
        Ok(())
    }
    fn hide(&mut self) -> PortResult<()> {
        println!("  ▭ box hidden");
        Ok(())
    }
}

/// Prints each sentence deskhelper says.
pub struct TermCaptions;

impl Captions for TermCaptions {
    fn show(&mut self, text: &str) -> PortResult<()> {
        println!("deskhelper › {text}");
        Ok(())
    }
    fn picture(&mut self, hint: &PictureHint) -> PortResult<()> {
        println!("  🖼 picture of a {}: {}", hint.device, hint.label);
        Ok(())
    }
    fn document(&mut self, text: &str) -> PortResult<()> {
        println!("  ┌ document");
        for line in text.lines() {
            println!("  │ {line}");
        }
        println!("  └");
        Ok(())
    }
    fn offer(&mut self, buttons: &[(Button, String)]) -> PortResult<()> {
        for (button, label) in buttons {
            println!("  [{label}]  type {}", button_command(*button));
        }
        Ok(())
    }
    fn close(&mut self) -> PortResult<()> {
        println!("  panel closed");
        Ok(())
    }
}

/// Prints the draft a mail program would open, and answers that it is open.
pub struct TermMail;

impl dh_ports::MailDraft for TermMail {
    fn open(&mut self, draft: &dh_ports::Draft) -> PortResult<dh_ports::Drafted> {
        println!("  ✉ draft to {}", draft.to.as_deref().unwrap_or("(nobody yet)"));
        println!("    subject: {}", draft.subject);
        println!("    attached: {}", draft.attachment.display());
        for line in draft.body.lines() {
            println!("    {line}");
        }
        Ok(dh_ports::Drafted::Opened)
    }
}

/// The command that presses `button`.
pub fn button_command(button: Button) -> &'static str {
    match button {
        Button::Done => "/done",
        Button::Repeat => "/repeat",
        Button::Stuck => "/stuck",
        Button::Yes => "/yes",
        Button::No => "/no",
        Button::Thanks => "/thanks",
        Button::Retry => "/retry",
        Button::Abandon => "/abandon",
        Button::AskHelper => "/helper",
    }
}
