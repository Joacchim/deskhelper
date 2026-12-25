//! Plays a deskhelper session in a terminal, on recorded pages, with a real provider: the Guide,
//! the Model Gateway, the stores and provider speech are the shipped ones; the screen, the box
//! and the panel are the terminal. Usage: `cargo run -p dh-try -- --help`.

mod screen;
mod term;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

use dh_guide::{Event, Guide, Ports, Runner};
use dh_model::{presets, role_tests, HttpTransport};
use dh_ports::{MailDraft, ModelTransport, Secret, SpeechIn, SpeechOut, SystemClock};
use dh_speech_provider::{CpalPlayer, CpalRecorder, ProviderSpeechIn, ProviderSpeechOut};
use dh_store::{RouteStore, SessionLog, Settings};
use dh_types::{Assigned, LearnedRoute, ModelRoles, Role};

use screen::{PageScreen, Pages};
use term::{show_page, Control, Queue, TermBox, TermCaptions, TermMail, COMMANDS};

const KEY_VAR: &str = "DH_TRY_KEY";

const USAGE: &str = "usage: dh-try [options]
  --provider <id>     blade, mistral or openai; the key is read from DH_TRY_KEY
  --base-url <url>    another OpenAI-compatible endpoint, with --model
  --model <name>      the text and vision model, replacing the preset's
  --voice             speak and listen through the provider (needs speech and transcription models)
  --no-mail           act as a PC without a mail program: the helper summary's sending is guided
  --show-replies      print every reply of the model, as it came
  --route <file>      play a written step list instead, with no model (M2)
  --pages <file>      the recorded pages [scenarios/pay-bill.pages.json]
  --dir <folder>      learned routes, log and profile.json [~/.local/share/dh-try]";

#[derive(Debug, Default)]
struct Args {
    provider: Option<String>,
    base_url: Option<String>,
    model: Option<String>,
    voice: bool,
    no_mail: bool,
    show_replies: bool,
    route: Option<PathBuf>,
    pages: Option<PathBuf>,
    dir: Option<PathBuf>,
}

fn parse_args(raw: &[String]) -> Result<Args, String> {
    let mut args = Args::default();
    let mut it = raw.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--provider" => args.provider = Some(value()?),
            "--base-url" => args.base_url = Some(value()?),
            "--model" => args.model = Some(value()?),
            "--voice" => args.voice = true,
            "--no-mail" => args.no_mail = true,
            "--show-replies" => args.show_replies = true,
            "--route" => args.route = Some(value()?.into()),
            "--pages" => args.pages = Some(value()?.into()),
            "--dir" => args.dir = Some(value()?.into()),
            "--help" | "-h" => return Err(USAGE.into()),
            other => return Err(format!("unknown option {other}\n{USAGE}")),
        }
    }
    if args.route.is_none() && args.provider.is_none() && args.base_url.is_none() {
        return Err(format!("choose --provider, --base-url or --route\n{USAGE}"));
    }
    if args.base_url.is_some() && args.model.is_none() {
        return Err("--base-url needs --model".into());
    }
    Ok(args)
}

/// The endpoint and the models to test, from a preset or from `--base-url`.
fn provider(args: &Args) -> Result<(String, String, ModelRoles), String> {
    let (id, base_url, mut roles) = match (&args.base_url, &args.provider) {
        (Some(url), _) => {
            let none = ModelRoles { text: assigned(""), vision: None, transcribe: None, speak: None };
            ("custom".to_string(), url.clone(), none)
        }
        (None, Some(id)) => {
            let preset = presets().into_iter().find(|p| &p.id == id).ok_or(format!("no preset {id}"))?;
            (preset.id, preset.base_url, preset.models)
        }
        (None, None) => return Err(USAGE.into()),
    };
    if let Some(model) = &args.model {
        roles.text = assigned(model);
        roles.vision = Some(assigned(model));
    }
    if !args.voice {
        roles.transcribe = None;
        roles.speak = None;
    }
    Ok((id, base_url, roles))
}

/// The provider's transport, printing each chat reply when asked: what the model sent when
/// a reply is rejected as malformed.
struct ShowReplies<T> {
    inner: T,
    show: bool,
}

impl<T: ModelTransport> ModelTransport for ShowReplies<T> {
    fn chat(&self, request: &dh_ports::ChatRequest) -> dh_ports::PortResult<dh_ports::ChatReply> {
        let reply = self.inner.chat(request)?;
        if self.show {
            println!("  · model {} reply: {}", request.kind, reply.text);
        }
        Ok(reply)
    }
    fn transcribe(&self, model: &str, audio: &dh_ports::Audio) -> dh_ports::PortResult<String> {
        self.inner.transcribe(model, audio)
    }
    fn speech(&self, model: &str, text: &str) -> dh_ports::PortResult<dh_ports::Audio> {
        self.inner.speech(model, text)
    }
}

fn assigned(model: &str) -> Assigned {
    Assigned { model: model.into(), tested_ok: false }
}

/// Runs setup's model tests (D18). A transcription test needs a recording: the speech model
/// makes one, so transcription passes only when it hears what speech said.
fn test_models(transport: &dyn ModelTransport, roles: &mut ModelRoles) {
    let clip =
        roles.speak.as_ref().and_then(|s| transport.speech(&s.model, "Bonjour, je voudrais payer ma facture.").ok());
    let words: &[&str] = &["bonjour", "facture"];
    for outcome in role_tests(transport, roles, clip.as_ref().map(|c| (c, words))) {
        let mark = if outcome.passed { "ok" } else { "FAILED" };
        let model = roles.get(outcome.role).map(|a| a.model.clone()).unwrap_or_default();
        println!("  model test {:?} ({model}): {mark} {}", outcome.role, outcome.detail);
    }
}

fn data_dir(args: &Args) -> PathBuf {
    args.dir.clone().unwrap_or_else(|| {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        home.join(".local/share/dh-try")
    })
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_writer(std::io::stderr)
        .init();
    let raw: Vec<String> = std::env::args().skip(1).collect();
    match parse_args(&raw).and_then(|args| run(&args)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("dh-try: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args) -> Result<(), String> {
    let pages_path = args.pages.clone().unwrap_or_else(|| PathBuf::from("scenarios/pay-bill.pages.json"));
    let screen =
        PageScreen::new(Pages::parse(&read(&pages_path)?).map_err(|e| format!("{}: {e}", pages_path.display()))?);
    let route: Option<LearnedRoute> = match &args.route {
        Some(path) => Some(serde_json::from_str(&read(path)?).map_err(|e| format!("{}: {e}", path.display()))?),
        None => None,
    };

    let dir = data_dir(args);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let profile = Settings::new(&dir).profile().map_err(|e| e.to_string())?;
    let store = RouteStore::new(&dir);
    let mut log = SessionLog::new(dir.join("log"));
    println!("data folder: {}", dir.display());

    let model = if route.is_some() {
        None
    } else {
        let key = std::env::var(KEY_VAR).map_err(|_| format!("set {KEY_VAR} to the provider key"))?;
        let (id, base_url, mut roles) = provider(args)?;
        let transport = ShowReplies { inner: HttpTransport::new(&base_url, Secret::new(key)), show: args.show_replies };
        println!("testing the models of {id} at {base_url}…");
        test_models(&transport, &mut roles);
        if roles.usable(Role::Text).is_none() {
            return Err("the text model failed its test; deskhelper cannot run with it".into());
        }
        Some((id, transport, roles))
    };

    let voice = match &model {
        Some((_, transport, roles)) if args.voice => {
            let (Some(hear), Some(speak)) = (roles.usable(Role::Transcribe), roles.usable(Role::Speak)) else {
                return Err("--voice needs speech and transcription models that passed their tests".into());
            };
            let speech_in = ProviderSpeechIn { transport, model: hear.to_string(), recorder: CpalRecorder };
            let speech_out = ProviderSpeechOut { transport, model: speak.to_string(), player: CpalPlayer::default() };
            Some((speech_in, speech_out))
        }
        _ => None,
    };
    let (mut speech_in, mut speech_out) = match voice {
        Some((i, o)) => (Some(i), Some(o)),
        None => (None, None),
    };

    let queue = Queue::default();
    let (control_tx, control_rx) = mpsc::channel();
    {
        let (screen, queue) = (screen.clone(), queue.clone());
        std::thread::spawn(move || term::keyboard(screen, queue, control_tx));
    }

    let mut boxes = TermBox(screen.clone());
    let mut captions = TermCaptions;
    let mut mail = TermMail;
    let documents = dir.join("documents");
    let mut inputs = queue.clone();
    let clock = SystemClock;
    let ports = Ports {
        screen: &screen,
        capture: None,
        boxes: &mut boxes,
        captions: &mut captions,
        speech_out: speech_out.as_mut().map(|s| s as &mut dyn SpeechOut),
        speech_in: speech_in.as_mut().map(|s| s as &mut dyn SpeechIn),
        inputs: &mut inputs,
        log: &mut log,
        clock: &clock,
        model: model.as_ref().map(|(_, t, r)| (t as &dyn ModelTransport, r)),
        provider_id: model.as_ref().map_or("none", |(id, _, _)| id.as_str()),
        installs: None,
        routes: Some(&store),
        mail: if args.no_mail { None } else { Some(&mut mail as &mut dyn MailDraft) },
        documents: Some(&documents),
    };
    let mut runner = Runner::new(Guide::new(profile, model.is_some()), ports, String::new());

    println!("\n{COMMANDS}\n");
    show_page(&screen);
    println!("type /help to start");
    while let Ok(control) = control_rx.recv() {
        if control == Control::Quit {
            break;
        }
        queue.clear();
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        runner.session_id = format!("try-{secs}");
        let event = match &route {
            Some(r) => Event::RouteStarted { route: r.clone() },
            None => Event::HelpPressed,
        };
        runner.run(event).map_err(|e| e.to_string())?;
        println!("(session over — /help to start another, /quit to leave)");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
