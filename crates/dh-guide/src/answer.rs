//! Reading the person's spoken or typed answers.

use dh_safety::RemoteAsker;
use dh_types::Profile;

use crate::Button;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    Unsure,
    Other,
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn has_phrase(text: &str, phrases: &[&str]) -> bool {
    let joined = format!(" {} ", words(text).join(" "));
    phrases.iter().any(|p| joined.contains(&format!(" {p} ")))
}

/// Yes, no or unsure, from a French answer. Unsure wins over no, which wins over yes.
pub fn classify(text: &str) -> Answer {
    if has_phrase(text, &["sais pas", "sait pas", "pas sûr", "pas sûre", "peut être", "aucune idée", "je doute"]) {
        Answer::Unsure
    } else if has_phrase(text, &["non", "nan", "pas du tout", "surtout pas", "pas vraiment"]) {
        Answer::No
    } else if has_phrase(
        text,
        &[
            "oui",
            "ouais",
            "d'accord",
            "exactement",
            "c'est ça",
            "bien sûr",
            "vas y",
            "allez",
            "ok",
            "absolument",
            "tout à fait",
        ],
    ) {
        Answer::Yes
    } else {
        Answer::Other
    }
}

/// A spoken command while a step is shown.
pub fn command(text: &str) -> Option<Button> {
    if has_phrase(text, &["c'est fait", "j'ai fini", "c'est bon", "voilà", "fini"]) {
        Some(Button::Done)
    } else if has_phrase(text, &["répète", "répéter", "redis", "redites", "encore une fois"]) {
        Some(Button::Repeat)
    } else if has_phrase(
        text,
        &["bloqué", "bloquée", "n'y arrive pas", "trouve pas", "je suis perdu", "je suis perdue"],
    ) {
        Some(Button::Stuck)
    } else {
        None
    }
}

/// Who asked for a remote-access tool, from the person's answer (D27).
pub fn asker(text: &str, profile: &Profile) -> RemoteAsker {
    if classify(text) == Answer::Unsure {
        return RemoteAsker::Unsure;
    }
    let said = words(text).join(" ");
    let named = profile.helpers.iter().any(|h| {
        let label = words(&h.label).join(" ");
        let relation = h.relation.as_deref().map(|r| words(r).join(" ")).unwrap_or_default();
        (!label.is_empty() && said.contains(&label)) || (!relation.is_empty() && said.contains(&relation))
    });
    if named {
        RemoteAsker::RegisteredHelper
    } else {
        RemoteAsker::SomeoneElse
    }
}
