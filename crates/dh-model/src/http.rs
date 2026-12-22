use std::io::Read;
use std::time::Duration;

use base64::Engine;
use serde_json::{json, Value};

use dh_ports::{Audio, ChatReply, ChatRequest, ChatRole, ModelTransport, Part, PortError, PortResult, Secret};

const PORT: &str = "ModelTransport";
const MAX_REPLY: u64 = 4 << 20;
const MAX_AUDIO: u64 = 32 << 20;

/// `ModelTransport` on a provider's OpenAI-compatible routes.
pub struct HttpTransport {
    agent: ureq::Agent,
    base_url: String,
    key: Secret,
}

fn port_error(e: ureq::Error) -> PortError {
    match e {
        // 401 and 403 mean the key is refused; retrying will not help.
        ureq::Error::Status(code, _) => PortError::new(PORT, code == 429 || code >= 500, format!("HTTP {code}")),
        ureq::Error::Transport(t) => PortError::new(PORT, true, t.to_string()),
    }
}

impl HttpTransport {
    pub fn new(base_url: &str, key: Secret) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(90))
            .user_agent("deskhelper")
            .build();
        Self { agent, base_url: base_url.trim_end_matches('/').to_string(), key }
    }

    fn post(&self, route: &str) -> ureq::Request {
        self.agent
            .post(&format!("{}/{route}", self.base_url))
            .set("Authorization", &format!("Bearer {}", self.key.expose()))
    }

    fn read(response: ureq::Response, limit: u64) -> PortResult<Vec<u8>> {
        let mut body = Vec::new();
        response
            .into_reader()
            .take(limit + 1)
            .read_to_end(&mut body)
            .map_err(|e| PortError::new(PORT, true, e.to_string()))?;
        if body.len() as u64 > limit {
            return Err(PortError::new(PORT, false, "reply too large"));
        }
        Ok(body)
    }
}

/// The OpenAI chat body for a request.
pub fn chat_body(request: &ChatRequest) -> Value {
    let messages: Vec<Value> = request
        .messages
        .iter()
        .map(|m| {
            let role = match m.role {
                ChatRole::System => "system",
                ChatRole::User => "user",
                ChatRole::Assistant => "assistant",
            };
            let content: Vec<Value> = m
                .parts
                .iter()
                .map(|p| match p {
                    Part::Text(t) => json!({"type": "text", "text": t}),
                    Part::Png(png) => {
                        let data = base64::engine::general_purpose::STANDARD.encode(png);
                        json!({"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{data}")}})
                    }
                })
                .collect();
            json!({"role": role, "content": content})
        })
        .collect();
    let mut body = json!({"model": request.model, "messages": messages});
    if request.json {
        body["response_format"] = json!({"type": "json_object"});
    }
    body
}

impl ModelTransport for HttpTransport {
    fn chat(&self, request: &ChatRequest) -> PortResult<ChatReply> {
        let response = self.post("chat/completions").send_json(chat_body(request)).map_err(port_error)?;
        let body: Value = serde_json::from_slice(&Self::read(response, MAX_REPLY)?)
            .map_err(|e| PortError::new(PORT, false, format!("reply is not JSON: {e}")))?;
        let text = body["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| PortError::new(PORT, false, "reply has no message content"))?;
        Ok(ChatReply { text: text.to_string() })
    }

    fn transcribe(&self, model: &str, audio: &Audio) -> PortResult<String> {
        let boundary = "deskhelper-boundary-7d1f";
        let mut body = Vec::new();
        let field = |name: &str, value: &str| {
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").into_bytes()
        };
        body.extend(field("model", model));
        body.extend(field("language", "fr"));
        body.extend(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: {}\r\n\r\n",
                audio.mime
            )
            .into_bytes(),
        );
        body.extend(&audio.bytes);
        body.extend(format!("\r\n--{boundary}--\r\n").into_bytes());
        let response = self
            .post("audio/transcriptions")
            .set("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
            .send_bytes(&body)
            .map_err(port_error)?;
        let body: Value = serde_json::from_slice(&Self::read(response, MAX_REPLY)?)
            .map_err(|e| PortError::new(PORT, false, format!("reply is not JSON: {e}")))?;
        body["text"].as_str().map(str::to_string).ok_or_else(|| PortError::new(PORT, false, "reply has no text"))
    }

    fn speech(&self, model: &str, text: &str) -> PortResult<Audio> {
        let response = self
            .post("audio/speech")
            .send_json(json!({"model": model, "input": text, "voice": "alloy", "response_format": "wav"}))
            .map_err(port_error)?;
        Ok(Audio { mime: "audio/wav".into(), bytes: Self::read(response, MAX_AUDIO)? })
    }
}
