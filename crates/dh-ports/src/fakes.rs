//! In-memory implementations of the ports, for tests.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use dh_types::Version;

use crate::{
    Asset, Cert, Clock, FeedRelease, FileTrust, PortError, PortResult, ProgramControl, RootCert, SessionId, Signer,
    Thumbprint, TrustStore, UpdateFeed,
};

/// A clock that moves only when slept on or advanced.
pub struct ManualClock {
    now: Mutex<SystemTime>,
    slept: Mutex<Duration>,
}

impl ManualClock {
    pub fn at(now: SystemTime) -> Self {
        Self { now: Mutex::new(now), slept: Mutex::new(Duration::ZERO) }
    }
    pub fn advance(&self, by: Duration) {
        if let Ok(mut now) = self.now.lock() {
            *now += by;
        }
    }
    /// Total time slept through `sleep`.
    pub fn slept(&self) -> Duration {
        self.slept.lock().map(|s| *s).unwrap_or_default()
    }
}

impl Clock for ManualClock {
    fn now(&self) -> SystemTime {
        self.now.lock().map(|n| *n).unwrap_or(SystemTime::UNIX_EPOCH)
    }
    fn sleep(&self, duration: Duration) {
        self.advance(duration);
        if let Ok(mut slept) = self.slept.lock() {
            *slept += duration;
        }
    }
}

/// A feed whose assets are byte strings held in memory.
#[derive(Default)]
pub struct FakeFeed {
    pub releases: Vec<FeedRelease>,
    pub files: BTreeMap<String, Vec<u8>>,
    pub fail: Option<PortError>,
    pub downloads: Mutex<Vec<String>>,
}

impl FakeFeed {
    /// Adds a release whose assets are the given files; asset URLs are `fake://<tag>/<name>`.
    pub fn publish(&mut self, tag: &str, files: Vec<(&str, Vec<u8>)>) {
        let mut assets = Vec::new();
        for (name, bytes) in files {
            let url = format!("fake://{tag}/{name}");
            self.files.insert(url.clone(), bytes);
            assets.push(Asset { name: name.to_string(), url });
        }
        self.releases.push(FeedRelease { tag: tag.to_string(), assets });
    }

    fn bytes(&self, asset: &Asset) -> PortResult<&Vec<u8>> {
        self.files.get(&asset.url).ok_or_else(|| PortError::new("UpdateFeed", false, format!("no asset {}", asset.url)))
    }
}

impl UpdateFeed for FakeFeed {
    fn releases(&self) -> PortResult<Vec<FeedRelease>> {
        match &self.fail {
            Some(e) => Err(e.clone()),
            None => Ok(self.releases.clone()),
        }
    }
    fn fetch(&self, asset: &Asset) -> PortResult<Vec<u8>> {
        self.bytes(asset).cloned()
    }
    fn download(&self, asset: &Asset, dest: &Path) -> PortResult<()> {
        let bytes = self.bytes(asset)?;
        if let Ok(mut d) = self.downloads.lock() {
            d.push(asset.name.clone());
        }
        std::fs::write(dest, bytes).map_err(|e| PortError::new("UpdateFeed", true, e.to_string()))
    }
}

/// File checks driven by the file's content: a file whose first line is
/// `signed-by <THUMBPRINT> version <VERSION>` is signed by that certificate and stamped
/// with that version. The SHA-256 is real.
#[derive(Default)]
pub struct FakeTrust;

impl FakeTrust {
    pub fn signed_file(thumbprint: &Thumbprint, version: &str, body: &str) -> Vec<u8> {
        format!("signed-by {} version {version}\n{body}", thumbprint.as_str()).into_bytes()
    }

    fn header(path: &Path) -> PortResult<Option<(Thumbprint, String)>> {
        let text = std::fs::read(path).map_err(|e| PortError::new("FileTrust", false, e.to_string()))?;
        let text = String::from_utf8_lossy(&text);
        let first = text.lines().next().unwrap_or_default();
        let mut words = first.split_whitespace();
        match (words.next(), words.next(), words.next(), words.next()) {
            (Some("signed-by"), Some(t), Some("version"), Some(v)) => {
                Ok(Thumbprint::parse(t).map(|t| (t, v.to_string())))
            }
            _ => Ok(None),
        }
    }
}

impl FileTrust for FakeTrust {
    fn signer(&self, path: &Path) -> PortResult<Option<Signer>> {
        Ok(Self::header(path)?.map(|(thumbprint, _)| Signer { thumbprint, subject: "CN=fake".into() }))
    }
    fn sha256(&self, path: &Path) -> PortResult<String> {
        let bytes = std::fs::read(path).map_err(|e| PortError::new("FileTrust", false, e.to_string()))?;
        Ok(sha256_hex(&bytes))
    }
    fn product_version(&self, path: &Path) -> PortResult<Option<Version>> {
        Ok(Self::header(path)?.and_then(|(_, v)| Version::parse(&v).ok()))
    }
}

/// SHA-256 in lowercase hex, implemented here so the fakes need no extra dependency.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
        0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
        0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
        0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for (a, b) in h.iter_mut().zip(v) {
            *a = a.wrapping_add(b);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

/// A Trusted Root store in memory.
#[derive(Default)]
pub struct MemoryTrust {
    pub roots: Vec<RootCert>,
}

impl TrustStore for MemoryTrust {
    fn add_root(&mut self, cert: &Cert) -> PortResult<()> {
        if !self.roots.iter().any(|r| r.thumbprint == cert.thumbprint) {
            self.roots.push(RootCert { thumbprint: cert.thumbprint.clone(), subject: cert.subject.clone() });
        }
        Ok(())
    }
    fn remove_root(&mut self, thumbprint: &Thumbprint) -> PortResult<()> {
        self.roots.retain(|r| &r.thumbprint != thumbprint);
        Ok(())
    }
    fn roots(&self) -> PortResult<Vec<RootCert>> {
        Ok(self.roots.clone())
    }
}

/// deskhelper processes per session, scripted over successive `running_sessions` calls.
#[derive(Default)]
pub struct FakePrograms {
    /// Answers to successive `running_sessions` calls; the last one repeats.
    pub sessions_over_time: Vec<Vec<SessionId>>,
    pub calls: std::cell::Cell<usize>,
    pub installer_exit: i32,
    pub installed: Vec<PathBuf>,
    pub opened: Vec<SessionId>,
    /// A file whose presence each `running_sessions` call records in `watched`.
    pub watch: Option<PathBuf>,
    pub watched: std::cell::RefCell<Vec<bool>>,
}

impl ProgramControl for FakePrograms {
    fn running_sessions(&self) -> PortResult<Vec<SessionId>> {
        if let Some(path) = &self.watch {
            self.watched.borrow_mut().push(path.exists());
        }
        let i = self.calls.get().min(self.sessions_over_time.len().saturating_sub(1));
        self.calls.set(self.calls.get() + 1);
        Ok(self.sessions_over_time.get(i).cloned().unwrap_or_default())
    }
    fn run_installer(&mut self, path: &Path) -> PortResult<i32> {
        self.installed.push(path.to_path_buf());
        Ok(self.installer_exit)
    }
    fn open_in(&mut self, session: SessionId) -> PortResult<()> {
        self.opened.push(session);
        Ok(())
    }
}

/// One state of the fake screen, from `at_ms` on.
#[derive(Debug, Clone)]
pub struct Frame {
    pub at_ms: u64,
    pub snapshot: dh_types::Snapshot,
    /// Another window on top of this rectangle, with its title.
    pub cover: Option<(dh_types::Rect, String)>,
}

/// A screen that plays frames on the clock's timeline, measured from `start`.
pub struct FakeScreen {
    pub frames: Vec<Frame>,
    pub clock: std::sync::Arc<ManualClock>,
    pub start: SystemTime,
}

impl FakeScreen {
    fn current(&self) -> Option<&Frame> {
        let now = self.clock.now().duration_since(self.start).map(|d| d.as_millis() as u64).unwrap_or(0);
        self.frames.iter().rfind(|f| f.at_ms <= now)
    }
}

impl crate::ScreenReader for FakeScreen {
    fn snapshot(&self) -> PortResult<dh_types::Snapshot> {
        self.current().map(|f| f.snapshot.clone()).ok_or_else(|| PortError::new("ScreenReader", true, "no frame yet"))
    }
    fn element_at(&self, point: dh_types::Point) -> PortResult<Option<crate::Hit>> {
        let Some(frame) = self.current() else { return Ok(None) };
        let probe = dh_types::Rect { left: point.x, top: point.y, right: point.x + 1, bottom: point.y + 1 };
        if let Some((rect, title)) = &frame.cover {
            if rect.contains(&probe) {
                let element = dh_types::Element {
                    id: u32::MAX,
                    name: String::new(),
                    control_type: dh_types::ControlType::Pane,
                    automation_id: None,
                    rect: *rect,
                    enabled: true,
                    offscreen: false,
                    is_password: false,
                    editable: false,
                    filled: dh_types::Filled::Unknown,
                    focused: false,
                    parent: None,
                };
                return Ok(Some(crate::Hit { element, window_title: title.clone() }));
            }
        }
        let inner = frame.snapshot.elements.iter().rfind(|e| e.on_screen() && e.rect.contains(&probe));
        Ok(inner.map(|e| crate::Hit { element: e.clone(), window_title: frame.snapshot.window_title.clone() }))
    }
}

/// Records every box shown and hidden.
#[derive(Debug, Default)]
pub struct RecordingBox {
    pub calls: Vec<Option<(dh_types::Rect, String)>>,
}

impl RecordingBox {
    pub fn visible(&self) -> Option<&(dh_types::Rect, String)> {
        self.calls.last().and_then(Option::as_ref)
    }
}

impl crate::BoxDrawer for RecordingBox {
    fn show(&mut self, rect: dh_types::Rect, label: &str) -> PortResult<()> {
        self.calls.push(Some((rect, label.to_string())));
        Ok(())
    }
    fn hide(&mut self) -> PortResult<()> {
        self.calls.push(None);
        Ok(())
    }
}

/// Records every caption, picture and button offer shown, and each closing.
#[derive(Debug, Default)]
pub struct RecordingCaptions {
    pub shown: Vec<String>,
    pub pictures: Vec<dh_types::PictureHint>,
    pub offers: Vec<Vec<(dh_types::Button, String)>>,
    pub documents: Vec<String>,
    pub closed: usize,
}

impl crate::Captions for RecordingCaptions {
    fn show(&mut self, text: &str) -> PortResult<()> {
        self.shown.push(text.to_string());
        Ok(())
    }
    fn picture(&mut self, hint: &dh_types::PictureHint) -> PortResult<()> {
        self.pictures.push(hint.clone());
        Ok(())
    }
    fn document(&mut self, text: &str) -> PortResult<()> {
        self.documents.push(text.to_string());
        Ok(())
    }
    fn offer(&mut self, buttons: &[(dh_types::Button, String)]) -> PortResult<()> {
        self.offers.push(buttons.to_vec());
        Ok(())
    }
    fn close(&mut self) -> PortResult<()> {
        self.closed += 1;
        Ok(())
    }
}

/// Records every draft and answers `answer`; the attachment's bytes are kept, since the file
/// may be replaced later.
#[derive(Debug)]
pub struct RecordingDrafts {
    pub answer: crate::Drafted,
    pub drafts: Vec<(crate::Draft, Vec<u8>)>,
}

impl RecordingDrafts {
    pub fn answering(answer: crate::Drafted) -> Self {
        Self { answer, drafts: Vec::new() }
    }
}

impl crate::MailDraft for RecordingDrafts {
    fn open(&mut self, draft: &crate::Draft) -> PortResult<crate::Drafted> {
        let bytes = std::fs::read(&draft.attachment)
            .map_err(|e| crate::PortError::new("MailDraft", false, format!("attachment unreadable: {e}")))?;
        self.drafts.push((draft.clone(), bytes));
        Ok(self.answer)
    }
}

/// A capture that is always the same image.
pub struct FakeCapture(pub dh_types::Image);

impl crate::ScreenCapture for FakeCapture {
    fn capture_foreground(&self) -> PortResult<dh_types::Image> {
        Ok(self.0.clone())
    }
}

/// Installer checks that return fixed facts.
#[derive(Default)]
pub struct FakeInstalls(pub dh_types::InstallFacts);

impl crate::InstallInspector for FakeInstalls {
    fn inspect(&self, _target: &dh_types::InstallTarget) -> PortResult<dh_types::InstallFacts> {
        Ok(self.0.clone())
    }
}

/// A model whose replies are queued per request kind; every request is recorded.
#[derive(Default)]
pub struct ScriptedModel {
    pub replies: Mutex<BTreeMap<&'static str, std::collections::VecDeque<String>>>,
    pub requests: Mutex<Vec<crate::ChatRequest>>,
    pub transcript: Option<String>,
}

impl ScriptedModel {
    pub fn reply(&self, kind: &'static str, text: impl Into<String>) {
        if let Ok(mut r) = self.replies.lock() {
            r.entry(kind).or_default().push_back(text.into());
        }
    }
    pub fn requests(&self) -> Vec<crate::ChatRequest> {
        self.requests.lock().map(|r| r.clone()).unwrap_or_default()
    }
    /// The next request of `kind` finds the model unreachable; later ones get their replies.
    pub fn unreachable_once(&self, kind: &'static str) {
        self.reply(kind, UNREACHABLE);
    }
}

const UNREACHABLE: &str = "\u{0}unreachable";

impl crate::ModelTransport for ScriptedModel {
    fn chat(&self, request: &crate::ChatRequest) -> PortResult<crate::ChatReply> {
        if let Ok(mut r) = self.requests.lock() {
            r.push(request.clone());
        }
        let text = self.replies.lock().ok().and_then(|mut r| r.get_mut(request.kind).and_then(|q| q.pop_front()));
        match text {
            Some(text) if text == UNREACHABLE => Err(PortError::new("ModelTransport", true, "unreachable")),
            Some(text) => Ok(crate::ChatReply { text }),
            None => Err(PortError::new("ModelTransport", false, format!("no scripted reply for {}", request.kind))),
        }
    }
    fn transcribe(&self, _model: &str, _audio: &crate::Audio) -> PortResult<String> {
        self.transcript.clone().ok_or_else(|| PortError::new("ModelTransport", false, "no transcript"))
    }
    fn speech(&self, _model: &str, _text: &str) -> PortResult<crate::Audio> {
        Ok(crate::Audio { mime: "audio/wav".into(), bytes: vec![0; 16] })
    }
}

/// Keys in memory.
#[derive(Default)]
pub struct MemoryKeys {
    pub keys: BTreeMap<String, crate::Secret>,
}

impl crate::KeyStore for MemoryKeys {
    fn get(&self, provider: &str) -> PortResult<Option<crate::Secret>> {
        Ok(self.keys.get(provider).cloned())
    }
    fn set(&mut self, provider: &str, key: crate::Secret) -> PortResult<()> {
        self.keys.insert(provider.to_string(), key);
        Ok(())
    }
    fn delete(&mut self, provider: &str) -> PortResult<()> {
        self.keys.remove(provider);
        Ok(())
    }
}

/// Records what was spoken.
#[derive(Debug, Default)]
pub struct RecordingSpeech {
    pub spoken: Vec<String>,
}

impl crate::SpeechOut for RecordingSpeech {
    fn speak(&mut self, text: &str) -> PortResult<()> {
        self.spoken.push(text.to_string());
        Ok(())
    }
    fn stop(&mut self) -> PortResult<()> {
        Ok(())
    }
}

/// Returns queued answers, then silence.
#[derive(Debug, Default)]
pub struct ScriptedListener {
    pub answers: std::collections::VecDeque<String>,
}

impl crate::SpeechIn for ScriptedListener {
    fn listen(&mut self, _timeout: Duration) -> PortResult<Option<String>> {
        Ok(self.answers.pop_front())
    }
}
