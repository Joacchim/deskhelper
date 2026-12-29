//! The panel: the help button window and the panel window, in look B. It decides nothing:
//! it shows what deskhelper sends and calls its commands.

mod tauri;

use dh_text::{fr, TextKey};
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

/// Taps on the version that reveal the channel switch (D43).
const TAPS_TO_REVEAL: u32 = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Channel {
    Pilot,
    Group,
}

#[derive(Debug, Clone, Deserialize)]
struct About {
    version: String,
    channel: Channel,
}

#[derive(Serialize)]
struct SetChannel {
    channel: Channel,
}

fn main() {
    if tauri::view() == "button" {
        if let Some(root) = document().document_element() {
            root.set_class_name("button-view");
        }
        mount_to_body(HelpButton);
        tauri::watch_view();
    } else {
        mount_to_body(Panel);
    }
}

#[component]
fn HelpButton() -> impl IntoView {
    let press = move |_| spawn_local(async { tauri::call("press_help", &()).await });
    view! { <button class="help-button" on:click=press>{fr(TextKey::HelpButton)}</button> }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Caption,
    About,
}

#[component]
fn Panel() -> impl IntoView {
    let caption = RwSignal::new(String::new());
    let screen = RwSignal::new(Screen::Caption);
    tauri::listen("caption", move |text: String| {
        caption.set(text);
        screen.set(Screen::Caption);
    });
    view! {
        <main class="panel">
            <Show when=move || screen.get() == Screen::Caption fallback=move || view! { <AboutScreen screen /> }>
                <div class="caption">{move || caption.get()}</div>
                <div class="row">
                    <button class="big quiet" on:click=move |_| screen.set(Screen::About)>
                        {fr(TextKey::AboutTitle)}
                    </button>
                </div>
            </Show>
        </main>
    }
}

#[component]
fn AboutScreen(screen: RwSignal<Screen>) -> impl IntoView {
    let about = RwSignal::new(None::<About>);
    let taps = RwSignal::new(0u32);
    spawn_local(async move { about.set(tauri::call_for::<_, About>("about", &()).await) });
    let choose = move |channel: Channel| {
        spawn_local(async move {
            if tauri::call_for::<_, ()>("set_channel", &SetChannel { channel: channel.clone() }).await.is_some() {
                about.update(|a| {
                    if let Some(a) = a {
                        a.channel = channel;
                    }
                });
            }
        })
    };
    let chosen = move |c: Channel| about.with(|a| a.as_ref().is_some_and(|a| a.channel == c));
    view! {
        <h1>{fr(TextKey::AboutTitle)}</h1>
        <button class="version" on:click=move |_| taps.update(|t| *t += 1)>
            {fr(TextKey::AboutVersion)} " "
            {move || about.with(|a| a.as_ref().map(|a| a.version.clone()).unwrap_or_default())}
        </button>
        <Show when=move || { taps.get() >= TAPS_TO_REVEAL }>
            <p class="caption">{fr(TextKey::ChannelLabel)}</p>
            <div class="row">
                <button class="big quiet" class:chosen=move || chosen(Channel::Group) on:click=move |_| choose(Channel::Group)>
                    {fr(TextKey::ChannelGroup)}
                </button>
                <button class="big quiet" class:chosen=move || chosen(Channel::Pilot) on:click=move |_| choose(Channel::Pilot)>
                    {fr(TextKey::ChannelPilot)}
                </button>
            </div>
        </Show>
        <div class="row">
            <button class="big" on:click=move |_| screen.set(Screen::Caption)>{fr(TextKey::BackButton)}</button>
        </div>
    }
}
