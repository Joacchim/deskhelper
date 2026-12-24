//! The helper summary: what the session tried, from its log entries only, so it holds no field
//! value (D45, F25); and its PDF.

use dh_text::{fr, fr_with, TextKey};
use dh_types::{LogEntry, LogEvent};
use pdf_writer::{Content, Name, Pdf, Rect, Ref, Str};

/// The prefix of a `route_chosen` line for a route the model proposed; the route's summary follows.
pub(crate) const PROPOSED: &str = "proposed: ";

/// The summary's lines: a title, the goal, then each route tried with its steps done and the
/// step where it stopped.
pub fn lines(entries: &[LogEntry], helper: &str) -> Vec<String> {
    let mut out = vec![fr_with(TextKey::SummaryTitle, &[("helper", helper)])];
    if let Some(goal) = entries.iter().rev().find(|e| e.event == LogEvent::Goal) {
        out.push(fr_with(TextKey::SummaryGoal, &[("goal", &goal.text)]));
    }
    let starts: Vec<usize> =
        entries.iter().enumerate().filter(|(_, e)| e.event == LogEvent::RouteChosen).map(|(i, _)| i).collect();
    for (n, &start) in starts.iter().enumerate() {
        let end = starts.get(n + 1).copied().unwrap_or(entries.len());
        let segment = &entries[start..end];
        let route = match segment[0].text.strip_prefix(PROPOSED) {
            Some(summary) => summary.to_string(),
            None => fr(TextKey::SummaryLearnedRoute).to_string(),
        };
        let done = segment.iter().filter(|e| matches!(e.event, LogEvent::StepDone | LogEvent::StepUnconfirmed)).count();
        out.push(String::new());
        out.push(fr_with(TextKey::SummaryRoute, &[("route", &route)]));
        out.push(fr_with(TextKey::SummaryStepsDone, &[("count", &done.to_string())]));
        if let Some(step) = segment.iter().rev().find(|e| e.event == LogEvent::StepShown) {
            out.push(fr_with(TextKey::SummaryStoppedAt, &[("step", &step.text)]));
        }
    }
    out
}

const PAGE_W: f32 = 595.0;
const PAGE_H: f32 = 842.0;
const MARGIN: f32 = 56.0;
const SIZE: f32 = 12.0;
const LEADING: f32 = 17.0;
/// Characters per line at 12 pt Helvetica across the page, with room to spare.
const WRAP: usize = 75;

/// The summary as an A4 PDF in Helvetica, wrapped and paginated.
pub fn pdf(lines: &[String]) -> Vec<u8> {
    let wrapped: Vec<Vec<u8>> = lines.iter().flat_map(|l| wrap(l, WRAP)).map(|l| win_ansi(&l)).collect();
    let per_page = ((PAGE_H - 2.0 * MARGIN) / LEADING) as usize;
    let pages: Vec<&[Vec<u8>]> = if wrapped.is_empty() { vec![&[][..]] } else { wrapped.chunks(per_page).collect() };

    let catalog = Ref::new(1);
    let tree = Ref::new(2);
    let font = Ref::new(3);
    let ids: Vec<(Ref, Ref)> = (0..pages.len() as i32).map(|i| (Ref::new(4 + 2 * i), Ref::new(5 + 2 * i))).collect();
    let mut doc = Pdf::new();
    doc.catalog(catalog).pages(tree);
    doc.pages(tree).kids(ids.iter().map(|(page, _)| *page)).count(pages.len() as i32);
    doc.type1_font(font).base_font(Name(b"Helvetica")).encoding_predefined(Name(b"WinAnsiEncoding"));
    for (chunk, (page, contents)) in pages.iter().zip(&ids) {
        let mut text = Content::new();
        text.begin_text();
        text.set_font(Name(b"F1"), SIZE);
        text.set_leading(LEADING);
        text.next_line(MARGIN, PAGE_H - MARGIN);
        for line in chunk.iter() {
            text.show(Str(line));
            text.next_line_using_leading();
        }
        text.end_text();
        let stream = text.finish();
        let mut p = doc.page(*page);
        p.parent(tree).media_box(Rect::new(0.0, 0.0, PAGE_W, PAGE_H)).contents(*contents);
        p.resources().fonts().pair(Name(b"F1"), font);
        drop(p);
        doc.stream(*contents, stream.as_slice());
    }
    doc.finish()
}

/// Splits `line` at spaces into lines of at most `width` characters; a longer word stays whole.
fn wrap(line: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for word in line.split(' ') {
        if !current.is_empty() && current.chars().count() + 1 + word.chars().count() > width {
            out.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    out.push(current);
    out
}

/// `text` in WinAnsiEncoding, the encoding of the standard Helvetica; a character outside it
/// becomes `?`.
pub fn win_ansi(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c as u32 {
            0x20..=0x7E | 0xA0..=0xFF => c as u8,
            _ => match c {
                '€' => 0x80,
                '‚' => 0x82,
                '„' => 0x84,
                '…' => 0x85,
                'Œ' => 0x8C,
                '‘' => 0x91,
                '’' => 0x92,
                '“' => 0x93,
                '”' => 0x94,
                '•' => 0x95,
                '–' => 0x96,
                '—' => 0x97,
                'œ' => 0x9C,
                'Ÿ' => 0x9F,
                _ => b'?',
            },
        })
        .collect()
}
