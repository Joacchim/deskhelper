#![allow(clippy::unwrap_used, clippy::expect_used)]

//! The helper summary and its PDF (D45).

use dh_guide::summary::{lines, pdf, win_ansi};
use dh_types::{LogEntry, LogEvent};

fn entry(event: LogEvent, text: &str) -> LogEntry {
    LogEntry { at: String::new(), session: "s".into(), event, text: text.into(), route_id: None, goal_kind: None }
}

#[test]
fn the_summary_names_the_goal_and_each_route_with_its_steps_done_and_where_it_stopped() {
    let entries = [
        entry(LogEvent::Goal, "Payer la facture d'eau."),
        entry(LogEvent::RouteChosen, "proposed: Par le site de la compagnie."),
        entry(LogEvent::StepShown, "Cliquez sur Continuer."),
        entry(LogEvent::StepDone, "Cliquez sur Continuer."),
        entry(LogEvent::StepShown, "Cliquez sur Payer."),
        entry(LogEvent::RouteFailed, "step 1"),
        entry(LogEvent::RouteChosen, "learned"),
        entry(LogEvent::StepShown, "Cliquez sur Mes factures."),
    ];
    assert_eq!(
        lines(&entries, "Marie"),
        [
            "Résumé pour Marie",
            "Ce que je voulais faire : Payer la facture d'eau.",
            "",
            "Chemin essayé : Par le site de la compagnie.",
            "Étapes réussies : 1",
            "Arrêté à l'étape : Cliquez sur Payer.",
            "",
            "Chemin essayé : un chemin qui avait déjà marché",
            "Étapes réussies : 0",
            "Arrêté à l'étape : Cliquez sur Mes factures.",
        ]
    );
}

#[test]
fn french_letters_take_their_win_ansi_codes() {
    assert_eq!(
        win_ansi("é à « » ’ … œ €"),
        [0xE9, 32, 0xE0, 32, 0xAB, 32, 0xBB, 32, 0x92, 32, 0x85, 32, 0x9C, 32, 0x80]
    );
    assert_eq!(win_ansi("✓"), b"?");
}

#[test]
fn a_long_summary_wraps_and_runs_onto_more_pages() {
    // 200 short lines at 17 pt on an A4 page with 56 pt margins: 42 lines a page, so 5 pages.
    let many: Vec<String> = (0..200).map(|i| format!("ligne {i}")).collect();
    let doc = String::from_utf8_lossy(&pdf(&many)).to_string();
    assert!(doc.starts_with("%PDF-"));
    assert!(doc.contains("/Count 5"), "{}", &doc[..400.min(doc.len())]);

    let long = vec!["mot ".repeat(50).trim().to_string()];
    let doc = String::from_utf8_lossy(&pdf(&long)).to_string();
    let shown: Vec<&str> = doc.lines().filter(|l| l.ends_with("Tj")).collect();
    assert_eq!(shown.len(), 3, "200 characters wrap at 75 into 3 lines: {shown:?}");
}
