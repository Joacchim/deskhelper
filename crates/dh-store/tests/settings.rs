#![allow(clippy::unwrap_used, clippy::expect_used)]

use dh_ports::fakes::MemoryKeys;
use dh_ports::{KeyStore, Secret};
use dh_store::{remove_provider, Error, Settings};
use dh_types::{Assigned, Config, Helper, ModelRoles, Profile, ProviderConfig};

fn provider(id: &str, active: bool) -> ProviderConfig {
    ProviderConfig {
        id: id.into(),
        label: id.into(),
        base_url: format!("https://{id}.example/v1"),
        models: ModelRoles {
            text: Assigned { model: "m".into(), tested_ok: true },
            vision: None,
            transcribe: None,
            speak: None,
        },
        active,
    }
}

fn config() -> Config {
    Config {
        schema_version: 1,
        providers: vec![provider("blade", false), provider("mistral", true), provider("openai", false)],
    }
}

#[test]
fn before_setup_there_is_no_config_and_an_empty_profile() {
    let dir = tempfile::tempdir().unwrap();
    let s = Settings::new(dir.path());
    assert_eq!(s.config().unwrap(), None);
    assert_eq!(s.profile().unwrap(), Profile::default());
}

#[test]
fn config_and_profile_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let s = Settings::new(dir.path());
    s.save_config(&config()).unwrap();
    let mut p = Profile::default();
    p.helpers.push(Helper { label: "Marie".into(), relation: None, email: None });
    s.save_profile(&p).unwrap();
    assert_eq!(s.config().unwrap(), Some(config()));
    assert_eq!(s.profile().unwrap(), p);
}

#[test]
fn a_config_with_two_active_providers_is_never_written() {
    let dir = tempfile::tempdir().unwrap();
    let s = Settings::new(dir.path());
    let mut c = config();
    c.providers[0].active = true;
    assert!(matches!(s.save_config(&c), Err(Error::Invalid { .. })));
    assert!(!dir.path().join("config.json").exists());
}

#[test]
fn removing_a_provider_deletes_its_key_and_keeps_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let s = Settings::new(dir.path());
    s.save_config(&config()).unwrap();
    let mut keys = MemoryKeys::default();
    keys.set("openai", Secret::new("sk-a")).unwrap();
    keys.set("mistral", Secret::new("sk-b")).unwrap();
    remove_provider(&s, &mut keys, "openai").unwrap();
    assert!(keys.get("openai").unwrap().is_none());
    assert!(keys.get("mistral").unwrap().is_some());
    assert!(s.config().unwrap().unwrap().providers.iter().all(|p| p.id != "openai"));
}

#[test]
fn the_active_provider_and_blade_cannot_be_removed() {
    let dir = tempfile::tempdir().unwrap();
    let s = Settings::new(dir.path());
    s.save_config(&config()).unwrap();
    let mut keys = MemoryKeys::default();
    assert!(matches!(remove_provider(&s, &mut keys, "mistral"), Err(Error::Provider(..))));
    assert!(matches!(remove_provider(&s, &mut keys, "blade"), Err(Error::Invalid { .. })));
    assert_eq!(s.config().unwrap(), Some(config()));
}
