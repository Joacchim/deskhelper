//! The French text catalogue: every fixed sentence, by key.
//! Sentences written by the model are not in it.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

const CATALOGUE: &str = include_str!("../fr.toml");

macro_rules! text_keys {
    ($($variant:ident => $key:literal),* $(,)?) => {
        /// A fixed sentence of the catalogue.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum TextKey { $($variant),* }

        impl TextKey {
            pub const ALL: &'static [TextKey] = &[$(TextKey::$variant),*];

            pub fn key(self) -> &'static str {
                match self { $(TextKey::$variant => $key),* }
            }
        }
    };
}

text_keys! {
    HelpNotYet => "help_not_yet",
    AboutVersion => "about_version",
    ChannelLabel => "channel_label",
    HelpButton => "help_button",
    AboutTitle => "about_title",
    BackButton => "back_button",
    ChannelGroup => "channel_group",
    ChannelPilot => "channel_pilot",
    RevealBringForward => "reveal_bring_forward",
    RevealScroll => "reveal_scroll",
    RevealOpenMenu => "reveal_open_menu",
    RevealWiden => "reveal_widen",
    DidItWork => "did_it_work",
    FieldFilled => "field_filled",
    FinishedTyping => "finished_typing",
    GoalReached => "goal_reached",
    RouteFailed => "route_failed",
    StuckNoted => "stuck_noted",
    OffPcPressDone => "off_pc_press_done",
    WarnGiftCard => "warn_gift_card",
    WarnCrypto => "warn_crypto",
    WarnPhoneOnScreen => "warn_phone_on_screen",
    WarnPaymentOutsideGoal => "warn_payment_outside_goal",
    RemoteWhoAsked => "remote_who_asked",
    RemoteHelperReminder => "remote_helper_reminder",
    WarnRemoteScam => "warn_remote_scam",
    WarnRemoteUnsure => "warn_remote_unsure",
    AdminExpected => "admin_expected",
    AdminUnexpected => "admin_unexpected",
    InstallVerified => "install_verified",
    InstallUnverified => "install_unverified",
    AskHelperFirst => "ask_helper_first",
    AskHelperNone => "ask_helper_none",
    GoOnAnyway => "go_on_anyway",
    WhatToDo => "what_to_do",
    IsThatRight => "is_that_right",
    WhatExactly => "what_exactly",
    PlanSteps => "plan_steps",
    PlanHasAdmin => "plan_has_admin",
    ShallWeStart => "shall_we_start",
    NoRouteLeft => "no_route_left",
    ModelUnavailable => "model_unavailable",
    Thinking => "thinking",
    PersonalInfoQuestion => "personal_info_question",
    ComeBackLater => "come_back_later",
    DidNotHear => "did_not_hear",
    WaitingForYou => "waiting_for_you",
    MicLost => "mic_lost",
    StepOf => "step_of",
    KnownRoute => "known_route",
    ResumeOffer => "resume_offer",
    ThanksDone => "thanks_done",
    NoRouteFound => "no_route_found",
    RetryButton => "retry_button",
    AbandonButton => "abandon_button",
    AskHelperButton => "ask_helper_button",
    TrustedPerson => "trusted_person",
    AskHelperSummary => "ask_helper_summary",
    AskHelperGuided => "ask_helper_guided",
    AskHelperShow => "ask_helper_show",
    Abandoned => "abandoned",
    SummaryTitle => "summary_title",
    SummaryGoal => "summary_goal",
    SummaryRoute => "summary_route",
    SummaryLearnedRoute => "summary_learned_route",
    SummaryStepsDone => "summary_steps_done",
    SummaryStoppedAt => "summary_stopped_at",
    MailSubject => "mail_subject",
    MailBody => "mail_body",
    SendSummaryGoal => "send_summary_goal",
}

fn catalogue() -> &'static HashMap<String, String> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| toml::from_str(CATALOGUE).unwrap_or_default())
}

/// The French sentence for `key`. A key missing from the catalogue returns its own name,
/// which the catalogue test forbids.
pub fn fr(key: TextKey) -> &'static str {
    catalogue().get(key.key()).map(String::as_str).unwrap_or(key.key())
}

/// The sentence for `key` with each `{name}` replaced by its value.
pub fn fr_with(key: TextKey, values: &[(&str, &str)]) -> String {
    let mut text = fr(key).to_string();
    for (name, value) in values {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

/// Every key the catalogue file holds, for the completeness test.
pub fn catalogue_keys() -> Vec<String> {
    let parsed: Result<HashMap<String, String>, _> = toml::from_str(CATALOGUE);
    parsed.map(|m| m.into_keys().collect()).unwrap_or_default()
}
