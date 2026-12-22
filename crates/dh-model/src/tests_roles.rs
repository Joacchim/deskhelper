use dh_ports::{Audio, ChatMessage, ChatRequest, ChatRole, ModelTransport, Part};
use dh_types::{Image, ModelRoles, Point, Role};

use crate::render::png_bytes;

/// The result of one role's setup test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleTestOutcome {
    pub role: Role,
    pub passed: bool,
    /// What failed, for diagnostics; never the key.
    pub detail: String,
}

fn ask(transport: &dyn ModelTransport, kind: &'static str, model: &str, parts: Vec<Part>) -> Result<String, String> {
    let request = ChatRequest {
        kind,
        model: model.into(),
        messages: vec![ChatMessage { role: ChatRole::User, parts }],
        json: false,
    };
    transport.chat(&request).map(|r| r.text.to_lowercase()).map_err(|e| e.to_string())
}

/// Tests each assigned role once, and only those (D18), writing `tested_ok`. `clip` is the
/// shipped French recording and `clip_words` words its transcript must contain.
pub fn role_tests(
    transport: &dyn ModelTransport,
    roles: &mut ModelRoles,
    clip: Option<(&Audio, &[&str])>,
) -> Vec<RoleTestOutcome> {
    let mut out = Vec::new();
    for role in [Role::Text, Role::Vision, Role::Transcribe, Role::Speak] {
        let Some(assigned) = roles.get(role) else { continue };
        let model = assigned.model.clone();
        let result: Result<(), String> = match role {
            Role::Text => ask(
                transport,
                "test_text",
                &model,
                vec![Part::Text("Réponds uniquement par un nombre : combien font deux plus trois ?".into())],
            )
            .and_then(|t| {
                if t.contains('5') || t.contains("cinq") {
                    Ok(())
                } else {
                    Err(format!("answered {t}"))
                }
            }),
            Role::Vision => {
                let red = Image::filled(16, 16, Point { x: 0, y: 0 }, [220, 20, 20, 255]);
                png_bytes(&red).and_then(|png| {
                    ask(
                        transport,
                        "test_vision",
                        &model,
                        vec![
                            Part::Text("De quelle couleur est cette image ? Réponds par un seul mot.".into()),
                            Part::Png(png),
                        ],
                    )
                    .and_then(|t| {
                        if t.contains("rouge") || t.contains("red") {
                            Ok(())
                        } else {
                            Err(format!("answered {t}"))
                        }
                    })
                })
            }
            Role::Transcribe => match clip {
                None => Err("no test recording shipped".into()),
                Some((audio, words)) => transport.transcribe(&model, audio).map_err(|e| e.to_string()).and_then(|t| {
                    let t = t.to_lowercase();
                    if words.iter().all(|w| t.contains(&w.to_lowercase())) {
                        Ok(())
                    } else {
                        Err(format!("transcribed {t}"))
                    }
                }),
            },
            Role::Speak => transport
                .speech(&model, "Bonjour, je suis votre guide.")
                .map_err(|e| e.to_string())
                .and_then(|a| if a.bytes.is_empty() { Err("no audio".into()) } else { Ok(()) }),
        };
        if let Some(a) = roles.get_mut(role) {
            a.tested_ok = result.is_ok();
        }
        out.push(RoleTestOutcome { role, passed: result.is_ok(), detail: result.err().unwrap_or_default() });
    }
    out
}
