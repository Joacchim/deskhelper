use std::collections::BTreeMap;

use regex::{Regex, RegexBuilder};
use serde::Deserialize;

const RULES: &str = include_str!("../rules.toml");

#[derive(Debug, thiserror::Error)]
pub enum RulesError {
    #[error("rules.toml: {0}")]
    Parse(String),
    #[error("rules.toml lacks rule {0}")]
    Missing(&'static str),
}

#[derive(Deserialize)]
struct File {
    rules: BTreeMap<String, Vec<String>>,
}

/// The compiled danger rules.
#[derive(Debug)]
pub struct RuleSet {
    rules: BTreeMap<String, Vec<Regex>>,
}

pub(crate) const REQUIRED: &[&str] =
    &["gift_card", "crypto", "remote_access", "call_or_text", "payment", "phone_number", "payment_goal"];

impl RuleSet {
    /// The rules shipped with the program.
    pub fn shipped() -> Result<Self, RulesError> {
        Self::parse(RULES)
    }

    pub fn parse(text: &str) -> Result<Self, RulesError> {
        let file: File = toml::from_str(text).map_err(|e| RulesError::Parse(e.to_string()))?;
        let mut rules = BTreeMap::new();
        for (name, patterns) in file.rules {
            let compiled = patterns
                .iter()
                .map(|p| RegexBuilder::new(p).case_insensitive(true).build())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| RulesError::Parse(format!("{name}: {e}")))?;
            rules.insert(name, compiled);
        }
        for name in REQUIRED {
            if !rules.contains_key(*name) {
                return Err(RulesError::Missing(name));
            }
        }
        Ok(Self { rules })
    }

    /// Whether any text matches rule `name`.
    pub fn hits(&self, name: &str, texts: &[&str]) -> bool {
        self.rules.get(name).is_some_and(|patterns| patterns.iter().any(|p| texts.iter().any(|t| p.is_match(t))))
    }
}
