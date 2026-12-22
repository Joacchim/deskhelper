use std::fs;
use std::path::Path;

use time::{format_description::FormatItem, macros::format_description, Date, Duration};

use crate::Error;

/// How long dated logs are kept (D13).
pub const RETENTION_DAYS: i64 = 30;

const DAY: &[FormatItem<'static>] = format_description!("[year]-[month]-[day]");

/// Deletes every `YYYY-MM-DD.log` in `dir` dated more than `days` days before `today`,
/// and returns how many. Other files are never touched.
pub fn prune_dated(dir: &Path, today: Date, days: i64) -> Result<usize, Error> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(source) => return Err(Error::Io { path: dir.to_path_buf(), source }),
    };
    let oldest_kept = today - Duration::days(days);
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".log") else { continue };
        let Ok(date) = Date::parse(stem, DAY) else { continue };
        if date < oldest_kept {
            let path = entry.path();
            fs::remove_file(&path).map_err(|source| Error::Io { path, source })?;
            removed += 1;
        }
    }
    Ok(removed)
}
