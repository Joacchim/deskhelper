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

    /// The latest session in the log, when it has a goal and no `session_end` (F29). Reads the
    /// two newest day files, so a session across midnight is whole; unreadable lines are skipped.
    pub fn unfinished(&self) -> Result<Option<Unfinished>, Error> {
        let mut days: Vec<PathBuf> = match fs::read_dir(&self.dir) {
            Ok(rd) => rd
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "log"))
                .collect(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(Error::Io { path: self.dir.clone(), source }),
        };
        days.sort();
        let mut entries = Vec::new();
        for path in days.iter().rev().take(2).rev() {
            let text = fs::read_to_string(path).map_err(|source| Error::Io { path: path.clone(), source })?;
            entries.extend(text.lines().filter_map(|l| serde_json::from_str::<LogEntry>(l).ok()));
        }
        let Some(last) = entries.last().map(|e| e.session.clone()) else { return Ok(None) };
        let session: Vec<&LogEntry> = entries.iter().filter(|e| e.session == last).collect();
        if session.iter().any(|e| e.event == LogEvent::SessionEnd) {
            return Ok(None);
        }
        let Some((goal, goal_kind)) = session
            .iter()
            .rev()
            .find(|e| e.event == LogEvent::Goal)
            .and_then(|e| e.goal_kind.clone().map(|k| (e.text.clone(), k)))
        else {
            return Ok(None);
        };
        let chosen = session.iter().rposition(|e| e.event == LogEvent::RouteChosen);
        let route_id = chosen.and_then(|i| session[i].route_id.clone());
        let steps_done = chosen.map_or(0, |i| {
            session[i..].iter().filter(|e| matches!(e.event, LogEvent::StepDone | LogEvent::StepUnconfirmed)).count()
        });
        Ok(Some(Unfinished { session: last, goal, goal_kind, route_id, steps_done }))
    }

    /// Deletes day files older than 30 days (F28).
    pub fn prune(&self, today: Date) -> Result<usize, Error> {
        prune_dated(&self.dir, today, RETENTION_DAYS)
    }
}
