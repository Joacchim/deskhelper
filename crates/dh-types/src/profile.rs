use serde::{Deserialize, Serialize};

use crate::{Error, Versioned};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Helper {
    /// How the person names them, e.g. "Marie".
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<String>,
    /// Where the helper summary is addressed (D45).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSize {
    Large,
    Larger,
}

/// `profile.json`: resources the guide may suggest, never credentials (F03).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub schema_version: u32,
    pub devices: Vec<String>,
    pub helpers: Vec<Helper>,
    pub text_size: TextSize,
    pub provider_speech: bool,
}

impl Versioned for Profile {
    const SCHEMA_VERSION: u32 = 1;
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            schema_version: 1,
            devices: Vec::new(),
            helpers: Vec::new(),
            text_size: TextSize::Large,
            provider_speech: false,
        }
    }
}

impl Profile {
    pub fn first_helper(&self) -> Option<&Helper> {
        self.helpers.first()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Text,
    Vision,
    Transcribe,
    Speak,
}

/// One model assignment and whether its setup test passed (D18).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assigned {
    pub model: String,
    pub tested_ok: bool,
}

/// The model used for each role (D23). Only `text` is required.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRoles {
    pub text: Assigned,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vision: Option<Assigned>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcribe: Option<Assigned>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speak: Option<Assigned>,
}

impl ModelRoles {
    pub fn get(&self, role: Role) -> Option<&Assigned> {
        match role {
            Role::Text => Some(&self.text),
            Role::Vision => self.vision.as_ref(),
            Role::Transcribe => self.transcribe.as_ref(),
            Role::Speak => self.speak.as_ref(),
        }
    }
    pub fn get_mut(&mut self, role: Role) -> Option<&mut Assigned> {
        match role {
            Role::Text => Some(&mut self.text),
            Role::Vision => self.vision.as_mut(),
            Role::Transcribe => self.transcribe.as_mut(),
            Role::Speak => self.speak.as_mut(),
        }
    }
    /// The model for a role, only when its test passed.
    pub fn usable(&self, role: Role) -> Option<&str> {
        self.get(role).filter(|a| a.tested_ok).map(|a| a.model.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfig {
    pub id: String,
    pub label: String,
    pub base_url: String,
    pub models: ModelRoles,
    pub active: bool,
}

/// `config.json`: the provider list, without keys (D8, D17).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub schema_version: u32,
    pub providers: Vec<ProviderConfig>,
}

impl Versioned for Config {
    const SCHEMA_VERSION: u32 = 1;
}

impl Config {
    /// Exactly one active provider, unique ids, Blade present (D8).
    pub fn validate(&self) -> Result<(), Error> {
        let active = self.providers.iter().filter(|p| p.active).count();
        if active != 1 {
            return Err(Error::Invalid { field: "active", reason: format!("{active} active providers, expected 1") });
        }
        let mut ids: Vec<_> = self.providers.iter().map(|p| p.id.as_str()).collect();
        ids.sort_unstable();
        if ids.windows(2).any(|w| w[0] == w[1]) {
            return Err(Error::Invalid { field: "id", reason: "duplicate provider id".into() });
        }
        if !ids.contains(&"blade") {
            return Err(Error::Invalid { field: "providers", reason: "Blade must be in the list".into() });
        }
        Ok(())
    }

    pub fn active(&self) -> Option<&ProviderConfig> {
        self.providers.iter().find(|p| p.active)
    }
}
