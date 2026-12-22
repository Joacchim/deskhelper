use dh_types::{Assigned, ModelRoles, ProviderConfig};

/// Blade's OpenAI-compatible endpoint (D8).
pub const BLADE_BASE_URL: &str = "https://api.models.blade.sh/v1";

fn assigned(model: &str) -> Assigned {
    Assigned { model: model.into(), tested_ok: false }
}

/// The providers setup lists, none active: the person picks (D8). Model names are a starting
/// point; setup tests each one (D18) and a helper may change them in settings.
pub fn presets() -> Vec<ProviderConfig> {
    vec![
        ProviderConfig {
            id: "blade".into(),
            label: "Blade".into(),
            base_url: BLADE_BASE_URL.into(),
            models: ModelRoles {
                text: assigned("qwen3-vl-30b-a3b"),
                vision: Some(assigned("qwen3-vl-30b-a3b")),
                transcribe: None,
                speak: None,
            },
            active: false,
        },
        ProviderConfig {
            id: "mistral".into(),
            label: "Mistral AI".into(),
            base_url: "https://api.mistral.ai/v1".into(),
            models: ModelRoles {
                text: assigned("mistral-small-latest"),
                vision: Some(assigned("mistral-small-latest")),
                transcribe: None,
                speak: None,
            },
            active: false,
        },
        ProviderConfig {
            id: "openai".into(),
            label: "OpenAI".into(),
            base_url: "https://api.openai.com/v1".into(),
            models: ModelRoles {
                text: assigned("gpt-4.1-mini"),
                vision: Some(assigned("gpt-4.1-mini")),
                transcribe: Some(assigned("whisper-1")),
                speak: Some(assigned("tts-1")),
            },
            active: false,
        },
    ]
}
