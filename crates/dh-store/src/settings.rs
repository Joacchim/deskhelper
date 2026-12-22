//! `config.json` and `profile.json` in the person's folder. The Guide runner is their only writer.

use std::path::{Path, PathBuf};

use dh_ports::KeyStore;
use dh_types::{Config, Profile};

use crate::{read_versioned, write_versioned, Error};

pub const CONFIG_FILE: &str = "config.json";
pub const PROFILE_FILE: &str = "profile.json";

#[derive(Debug, Clone)]
pub struct Settings {
    dir: PathBuf,
}

impl Settings {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// The provider setup, or `None` before setup has run (it then opens setup).
    pub fn config(&self) -> Result<Option<Config>, Error> {
        let path = self.path(CONFIG_FILE);
        let config: Option<Config> = read_versioned(&path)?;
        if let Some(c) = &config {
            c.validate().map_err(|source| invalid(&path, source))?;
        }
        Ok(config)
    }

    /// Writes the whole file; a config breaking its rules is never written.
    pub fn save_config(&self, config: &Config) -> Result<(), Error> {
        let path = self.path(CONFIG_FILE);
        config.validate().map_err(|source| invalid(&path, source))?;
        write_versioned(&path, config)
    }

    /// The profile, or an empty one before the profile questions are answered.
    pub fn profile(&self) -> Result<Profile, Error> {
        Ok(read_versioned(&self.path(PROFILE_FILE))?.unwrap_or_default())
    }

    pub fn save_profile(&self, profile: &Profile) -> Result<(), Error> {
        write_versioned(&self.path(PROFILE_FILE), profile)
    }
}

fn invalid(path: &Path, source: dh_types::Error) -> Error {
    Error::Invalid { path: path.to_path_buf(), source }
}

/// Removes a provider and then its key (D17). The config is written first, so a failed key
/// deletion leaves an unused key, never a provider without its key.
pub fn remove_provider(settings: &Settings, keys: &mut dyn KeyStore, id: &str) -> Result<(), Error> {
    let mut config = settings.config()?.ok_or(Error::Provider(id.to_string(), "no setup yet"))?;
    let Some(i) = config.providers.iter().position(|p| p.id == id) else {
        return Err(Error::Provider(id.to_string(), "not in the list"));
    };
    if config.providers[i].active {
        return Err(Error::Provider(id.to_string(), "it is the active provider; choose another first"));
    }
    config.providers.remove(i);
    settings.save_config(&config)?;
    keys.delete(id)?;
    Ok(())
}
