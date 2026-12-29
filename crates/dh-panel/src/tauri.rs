//! Calls into deskhelper through the global Tauri object (`withGlobalTauri`).

use serde::de::DeserializeOwned;
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = invoke, catch)]
    async fn invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen)]
    fn listen_js(event: &str, handler: &Closure<dyn FnMut(JsValue)>) -> JsValue;
}

async fn invoke_raw(cmd: &str, args: &impl Serialize) -> Option<JsValue> {
    let args = serde_wasm_bindgen::to_value(args).ok()?;
    match invoke(cmd, args).await {
        Ok(value) => Some(value),
        Err(e) => {
            web_sys_console(&format!("{cmd} failed: {e:?}"));
            None
        }
    }
}

/// Calls a command whose answer is ignored.
pub async fn call(cmd: &str, args: &impl Serialize) {
    let _ = invoke_raw(cmd, args).await;
}

/// Calls a command and reads its answer.
pub async fn call_for<A: Serialize, T: DeserializeOwned>(cmd: &str, args: &A) -> Option<T> {
    serde_wasm_bindgen::from_value(invoke_raw(cmd, args).await?).ok()
}

/// Runs `on_payload` with each payload of `event`, for the life of the page.
pub fn listen<T: DeserializeOwned + 'static>(event: &str, mut on_payload: impl FnMut(T) + 'static) {
    let handler = Closure::<dyn FnMut(JsValue)>::new(move |message: JsValue| {
        let payload = js_get(&message, "payload");
        if let Ok(value) = serde_wasm_bindgen::from_value(payload) {
            on_payload(value);
        }
    });
    let _ = listen_js(event, &handler);
    handler.forget();
}

#[wasm_bindgen(inline_js = "export function js_get(o, k) { return o[k]; } \
export function web_sys_console(m) { console.error(m); } \
export function dh_view() { return window.__DH_VIEW || ''; } \
export function dh_watch_view() { \
  let frames = 0; const tick = () => { frames++; requestAnimationFrame(tick); }; requestAnimationFrame(tick); \
  const report = (why) => { const start = frames; setTimeout(() => { \
    const b = document.querySelector('.help-button'); const r = b && b.getBoundingClientRect(); \
    window.__TAURI__.core.invoke('report_view', { report: { why, visibility: document.visibilityState, \
      width: innerWidth, height: innerHeight, ratio: devicePixelRatio, frames: frames - start, \
      button: r ? Math.round(r.width) + 'x' + Math.round(r.height) : 'none' } }).catch(() => {}); }, 1000); }; \
  report('start'); \
  document.addEventListener('visibilitychange', () => report('visibility')); \
  addEventListener('resize', () => report('resize')); \
  setInterval(() => report('periodic'), 300000); \
}")]
extern "C" {
    fn js_get(object: &JsValue, key: &str) -> JsValue;
    fn web_sys_console(message: &str);
    fn dh_view() -> String;
    fn dh_watch_view();
}

/// Which window this page is: `button` for the help button, empty for the panel.
pub fn view() -> String {
    dh_view()
}

/// Reports what the help button's page sees to deskhelper's diagnostics: whether the page is
/// visible, its size and pixel ratio, how many frames it drew in a second, and the button's size.
pub fn watch_view() {
    dh_watch_view();
}
