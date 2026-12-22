use std::fs;
use std::io::Write;
use std::path::Path;

use dh_types::Versioned;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::Error;

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io { path: path.to_path_buf(), source }
}

/// Writes `bytes` to a temporary file in the same folder, then replaces `path` with it,
/// so a crash never leaves half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(io(dir))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.tmp"));
    let mut file = fs::File::create(&tmp).map_err(io(&tmp))?;
    file.write_all(bytes).map_err(io(&tmp))?;
    file.sync_all().map_err(io(&tmp))?;
    drop(file);
    fs::rename(&tmp, path).map_err(io(path))
}

pub fn write_versioned<T: Serialize>(path: &Path, value: &T) -> Result<(), Error> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|source| Error::Json { path: path.to_path_buf(), source })?;
    write_atomic(path, &bytes)
}

#[derive(Deserialize)]
struct Header {
    schema_version: u32,
}

/// Reads a versioned file. A missing file, or one with a newer `schema_version` than this
/// program knows, reads as `None`; the newer file is left untouched.
pub fn read_versioned<T: DeserializeOwned + Versioned>(path: &Path) -> Result<Option<T>, Error> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(Error::Io { path: path.to_path_buf(), source }),
    };
    let json = |source| Error::Json { path: path.to_path_buf(), source };
    let header: Header = serde_json::from_slice(&bytes).map_err(json)?;
    if header.schema_version > T::SCHEMA_VERSION {
        tracing::warn!(path = %path.display(), found = header.schema_version, known = T::SCHEMA_VERSION,
            "file written by a newer deskhelper, read as absent");
        return Ok(None);
    }
    serde_json::from_slice(&bytes).map(Some).map_err(json)
}
