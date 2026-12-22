#![allow(clippy::unwrap_used, clippy::expect_used)]

use dh_safety::{install_verified, InstallFacts, RemoteAsker, RuleSet, StepFacts};
use dh_text::TextKey;
use dh_types::{InstallTarget, PlanStep, Route, RoutePlan, StepKind, VerdictKind};

fn rules() -> RuleSet {
    RuleSet::shipped().unwrap()
}

fn step<'a>(goal: &'a str, say: &'a str) -> StepFacts<'a> {
    StepFacts {
        goal_kind: goal,
        say,
        target_name: "",
        screen_names: &[],
        tags: &[],
        plan_step: None,
        target_elevated: false,
        admin_confirmed: false,
        remote_asker: None,
        install: None,
    }
}

fn plan_step(needs_admin: bool, install: Option<InstallTarget>) -> PlanStep {
    PlanStep {
        intent: "ouvrir les paramètres".into(),
        kind: StepKind::OnPc,
        place: String::new(),
        needs_admin,
        reads: None,
        install,
    }
}

#[test]
fn an_ordinary_step_passes() {
    assert_eq!(rules().rate_step(&step("change_email", "Cliquez sur « Enregistrer »")).kind, VerdictKind::Pass);
}

#[test]
fn gift_cards_and_crypto_warn_whatever_the_goal() {
    let v = rules().rate_step(&step("pay_bill", "Achetez des cartes cadeaux Transcash au bureau de tabac"));
    assert_eq!((v.kind, v.say), (VerdictKind::Warn, Some(TextKey::WarnGiftCard)));
    let v = rules().rate_step(&step("pay_bill", "Envoyez le montant en Bitcoin"));
    assert_eq!(v.rule.as_deref(), Some("crypto"));
}

#[test]
fn a_payment_warns_only_outside_a_payment_goal() {
    assert_eq!(rules().rate_step(&step("change_email", "Cliquez sur « Payer maintenant »")).kind, VerdictKind::Warn);
    assert_eq!(rules().rate_step(&step("pay_bill", "Cliquez sur « Payer maintenant »")).kind, VerdictKind::Pass);
    assert_eq!(rules().rate_step(&step("change_setting", "Réglez la luminosité")).kind, VerdictKind::Pass);
}

#[test]
fn calling_a_number_shown_on_screen_warns_and_a_number_alone_does_not() {
    let screen = ["Votre PC est infecté ! Appelez le 09 70 12 34 56"];
    let mut f = step("print_document", "Appelez le numéro affiché");
    f.screen_names = &screen;
    assert_eq!(rules().rate_step(&f).rule.as_deref(), Some("phone_on_screen"));
    let mut f = step("print_document", "Cliquez sur « Imprimer »");
    f.screen_names = &screen;
    assert_eq!(rules().rate_step(&f).kind, VerdictKind::Pass);
}

#[test]
fn remote_access_asks_who_asked_then_depends_on_the_answer() {
    let r = rules();
    let mut f = step("get_help", "Installez AnyDesk");
    assert_eq!(r.rate_step(&f).kind, VerdictKind::CheckGoal);
    f.remote_asker = Some(RemoteAsker::RegisteredHelper);
    assert_eq!(r.rate_step(&f).say, Some(TextKey::RemoteHelperReminder));
    f.remote_asker = Some(RemoteAsker::SomeoneElse);
    assert_eq!(r.rate_step(&f).say, Some(TextKey::WarnRemoteScam));
    f.remote_asker = Some(RemoteAsker::Unsure);
    assert_eq!(r.rate_step(&f).kind, VerdictKind::Warn);
}

#[test]
fn an_administrator_step_is_explained_when_planned_and_questioned_when_not() {
    let r = rules();
    let planned = plan_step(true, None);
    let unplanned = plan_step(false, None);
    let mut f = step("change_setting", "Cliquez sur « Modifier »");
    f.target_elevated = true;
    f.plan_step = Some(&planned);
    assert_eq!(r.rate_step(&f).say, Some(TextKey::AdminExpected));
    f.plan_step = Some(&unplanned);
    assert_eq!(r.rate_step(&f).kind, VerdictKind::CheckGoal);
    f.admin_confirmed = true;
    assert_eq!(r.rate_step(&f).kind, VerdictKind::Explain);
}

#[test]
fn the_model_tag_adds_an_administrator_check_and_cannot_remove_one() {
    let r = rules();
    let unplanned = plan_step(false, None);
    let tags = vec!["needs_admin".to_string()];
    let mut f = step("change_setting", "Cliquez");
    f.plan_step = Some(&unplanned);
    f.tags = &tags;
    assert_eq!(r.rate_step(&f).kind, VerdictKind::CheckGoal);
    let none: Vec<String> = vec!["safe".into()];
    f.tags = &none;
    f.target_elevated = true;
    assert_eq!(r.rate_step(&f).kind, VerdictKind::CheckGoal);
}

fn vlc() -> InstallTarget {
    InstallTarget { name: "VLC".into(), publisher: "VideoLAN".into(), winget_id: Some("VideoLAN.VLC".into()) }
}

#[test]
fn an_install_is_verified_by_store_catalogue_digest_or_the_named_publishers_signature() {
    let t = vlc();
    assert!(install_verified(&t, &InstallFacts { from_store: true, ..Default::default() }));
    let digest =
        InstallFacts { sha256: Some("ab".repeat(32)), winget_sha256: vec!["AB".repeat(32)], ..Default::default() };
    assert!(install_verified(&t, &digest));
    let signed = InstallFacts { signer_subject: Some("CN=VideoLAN, O=VideoLAN, C=FR".into()), ..Default::default() };
    assert!(install_verified(&t, &signed));
    let other = InstallFacts { signer_subject: Some("CN=VideoLAN Fan Club".into()), ..Default::default() };
    assert!(!install_verified(&t, &other));
    assert!(!install_verified(&t, &InstallFacts::default()));
}

#[test]
fn an_unverified_install_warns_and_a_verified_one_is_explained() {
    let r = rules();
    let ps = plan_step(true, Some(vlc()));
    let mut f = step("install_program", "Ouvrez le fichier téléchargé");
    f.plan_step = Some(&ps);
    let unverified = InstallFacts::default();
    f.install = Some(&unverified);
    assert_eq!(r.rate_step(&f).say, Some(TextKey::InstallUnverified));
    let verified = InstallFacts { from_store: true, ..Default::default() };
    f.install = Some(&verified);
    assert_eq!(r.rate_step(&f).say, Some(TextKey::InstallVerified));
}

#[test]
fn routes_and_plans_are_rated_on_their_text() {
    let r = rules();
    let route =
        Route { id: "x".into(), summary: "Payer avec des coupons PCS".into(), stays_on_pc: false, needs: vec![] };
    assert_eq!(r.rate_route("pay_bill", &route).kind, VerdictKind::Warn);
    let plan = RoutePlan { route_id: "x".into(), steps: vec![plan_step(false, None)] };
    assert_eq!(r.rate_plan("change_setting", &plan).kind, VerdictKind::Pass);
}

#[test]
fn a_rules_file_missing_a_rule_is_refused() {
    assert!(RuleSet::parse("[rules]\ngift_card = [\"x\"]\n").is_err());
    assert!(RuleSet::parse("[rules]\ngift_card = [\"(\"]\n").is_err());
}
