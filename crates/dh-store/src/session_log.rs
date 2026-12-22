use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use dh_types::LogEntry;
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

    /// Deletes day files older than 30 days (F28).
    pub fn prune(&self, today: Date) -> Result<usize, Error> {
        prune_dated(&self.dir, today, RETENTION_DAYS)
    }
}
