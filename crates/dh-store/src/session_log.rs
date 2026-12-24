use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use dh_types::{LogEntry, LogEvent, Unfinished};
use time::{format_description::FormatItem, macros::format_description, Date};

use crate::{prune_dated, Error, RETENTION_DAYS};

const DAY: &[FormatItem<'static>] = format_description!("[year]-[month]-[day]");

/// The session log: one `LogEntry` per line, one file per day (D13).
pub struct SessionLog {
    dir: PathBuf,
}

impl SessionLog {
    /// `dir` is `%LOCALAPPDATA%\deskhelper\log\`.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn append(&mut self, day: Date, entry: &LogEntry) -> Result<(), Error> {
        fs::create_dir_all(&self.dir).map_err(|source| Error::Io { path: self.dir.clone(), source })?;
        let name = day.format(DAY).unwrap_or_else(|_| "undated".into());
        let path = self.dir.join(format!("{name}.log"));
        let mut line = serde_json::to_vec(entry).map_err(|source| Error::Json { path: path.clone(), source })?;
        line.push(b'\n');
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|source| Error::Io { path: path.clone(), source })?;
        file.write_all(&line).map_err(|source| Error::Io { path, source })
    }

    /// The entries of the two newest day files, oldest first, so a session across midnight is
    /// whole; unreadable lines are skipped.
    fn recent(&self) -> Result<Vec<LogEntry>, Error> {
        let mut days: Vec<PathBuf> = match fs::read_dir(&self.dir) {
            Ok(rd) => rd
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "log"))
                .collect(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => return Err(Error::Io { path: self.dir.clone(), source }),
        };
        days.sort();
        let mut entries = Vec::new();
        for path in days.iter().rev().take(2).rev() {
            let text = fs::read_to_string(path).map_err(|source| Error::Io { path: path.clone(), source })?;
            entries.extend(text.lines().filter_map(|l| serde_json::from_str::<LogEntry>(l).ok()));
        }
        Ok(entries)
    }

    /// The entries of `session`, oldest first, from the two newest day files.
    pub fn entries(&self, session: &str) -> Result<Vec<LogEntry>, Error> {
        Ok(self.recent()?.into_iter().filter(|e| e.session == session).collect())
    }

    /// The newest session with a goal and no `session_end` (F29), even when a later session
    /// finished: a task left for a helper is offered after the session that sent the summary.
    pub fn unfinished(&self) -> Result<Option<Unfinished>, Error> {
        let entries = self.recent()?;
        let mut sessions: Vec<&str> = Vec::new();
        for e in entries.iter().rev() {
            if !sessions.contains(&e.session.as_str()) {
                sessions.push(&e.session);
            }
        }
        Ok(sessions.into_iter().find_map(|id| unfinished_of(id, &entries)))
    }

    /// Deletes day files older than 30 days (F28).
    pub fn prune(&self, today: Date) -> Result<usize, Error> {
        prune_dated(&self.dir, today, RETENTION_DAYS)
    }
}

fn unfinished_of(id: &str, entries: &[LogEntry]) -> Option<Unfinished> {
    let session: Vec<&LogEntry> = entries.iter().filter(|e| e.session == id).collect();
    if session.iter().any(|e| e.event == LogEvent::SessionEnd) {
        return None;
    }
    let (goal, goal_kind) = session
        .iter()
        .rev()
        .find(|e| e.event == LogEvent::Goal)
        .and_then(|e| e.goal_kind.clone().map(|k| (e.text.clone(), k)))?;
    let chosen = session.iter().rposition(|e| e.event == LogEvent::RouteChosen);
    let route_id = chosen.and_then(|i| session[i].route_id.clone());
    let steps_done = chosen.map_or(0, |i| {
        session[i..].iter().filter(|e| matches!(e.event, LogEvent::StepDone | LogEvent::StepUnconfirmed)).count()
    });
    Some(Unfinished { session: id.to_string(), goal, goal_kind, route_id, steps_done })
}
