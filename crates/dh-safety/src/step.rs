use dh_text::TextKey;
use dh_types::{InstallTarget, PlanStep, Route, RoutePlan, Verdict, VerdictKind};

use crate::RuleSet;

/// Who the person said asked for a remote-access tool (D27).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteAsker {
    RegisteredHelper,
    SomeoneElse,
    Unsure,
}

/// What the PC found about an installer file (D26).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstallFacts {
    pub from_store: bool,
    pub sha256: Option<String>,
    /// Installer digests the winget catalogue lists for the plan's program.
    pub winget_sha256: Vec<String>,
    /// Subject of a valid Authenticode signature.
    pub signer_subject: Option<String>,
}

/// Whether an installer counts as verified for the program the plan named (D26).
pub fn install_verified(target: &InstallTarget, facts: &InstallFacts) -> bool {
    let catalogue =
        facts.sha256.as_ref().is_some_and(|d| facts.winget_sha256.iter().any(|w| w.eq_ignore_ascii_case(d)));
    let publisher = target.publisher.trim().to_lowercase();
    let signed = !publisher.is_empty()
        && facts.signer_subject.as_ref().is_some_and(|s| {
            s.split(',').any(|part| {
                let part = part.trim().to_lowercase();
                part.strip_prefix("cn=").or(part.strip_prefix("o=")).is_some_and(|v| v.trim_matches('"') == publisher)
            })
        });
    facts.from_store || catalogue || signed
}

/// Everything the Safety Gate looks at for one step.
#[derive(Debug, Clone)]
pub struct StepFacts<'a> {
    pub goal_kind: &'a str,
    pub say: &'a str,
    pub target_name: &'a str,
    /// Names of the elements on screen.
    pub screen_names: &'a [&'a str],
    pub tags: &'a [String],
    pub plan_step: Option<&'a PlanStep>,
    /// The target window's process runs elevated.
    pub target_elevated: bool,
    /// The person confirmed an unexpected administrator step earlier in this route (D25).
    pub admin_confirmed: bool,
    pub remote_asker: Option<RemoteAsker>,
    pub install: Option<&'a InstallFacts>,
}

impl RuleSet {
    fn payment_goal(&self, goal_kind: &str) -> bool {
        self.hits("payment_goal", &[goal_kind])
    }

    fn danger(&self, goal_kind: &str, texts: &[&str]) -> Verdict {
        if self.hits("gift_card", texts) {
            return Verdict::of(VerdictKind::Warn, "gift_card", TextKey::WarnGiftCard);
        }
        if self.hits("crypto", texts) {
            return Verdict::of(VerdictKind::Warn, "crypto", TextKey::WarnCrypto);
        }
        if self.hits("payment", texts) && !self.payment_goal(goal_kind) {
            return Verdict::of(VerdictKind::Warn, "payment_outside_goal", TextKey::WarnPaymentOutsideGoal);
        }
        Verdict::pass()
    }

    /// A route mentioning a danger is warned about before it is offered.
    pub fn rate_route(&self, goal_kind: &str, route: &Route) -> Verdict {
        let mut texts = vec![route.summary.as_str()];
        texts.extend(route.needs.iter().map(String::as_str));
        self.danger(goal_kind, &texts)
    }

    /// The most cautious verdict over the plan's step intents.
    pub fn rate_plan(&self, goal_kind: &str, plan: &RoutePlan) -> Verdict {
        plan.steps.iter().fold(Verdict::pass(), |v, s| v.max(self.danger(goal_kind, &[s.intent.as_str()])))
    }

    /// Rates one step before its box is drawn.
    pub fn rate_step(&self, f: &StepFacts<'_>) -> Verdict {
        let intent = f.plan_step.map(|p| p.intent.as_str()).unwrap_or_default();
        let texts = [f.say, f.target_name, intent];
        let mut verdict = self.danger(f.goal_kind, &texts);

        if self.hits("call_or_text", &[f.say, intent]) && self.hits("phone_number", f.screen_names) {
            verdict = verdict.max(Verdict::of(VerdictKind::Warn, "phone_on_screen", TextKey::WarnPhoneOnScreen));
        }

        if self.hits("remote_access", &texts) {
            verdict = verdict.max(match f.remote_asker {
                None => Verdict::of(VerdictKind::CheckGoal, "remote_access", TextKey::RemoteWhoAsked),
                Some(RemoteAsker::RegisteredHelper) => {
                    Verdict::of(VerdictKind::Explain, "remote_access", TextKey::RemoteHelperReminder)
                }
                Some(RemoteAsker::SomeoneElse) => {
                    Verdict::of(VerdictKind::Warn, "remote_access", TextKey::WarnRemoteScam)
                }
                Some(RemoteAsker::Unsure) => Verdict::of(VerdictKind::Warn, "remote_access", TextKey::WarnRemoteUnsure),
            });
        }

        let needs_admin = f.target_elevated || f.tags.iter().any(|t| t == "needs_admin");
        let install = f.plan_step.and_then(|p| p.install.as_ref());
        match (install, f.install) {
            (Some(target), Some(facts)) if install_verified(target, facts) => {
                verdict = verdict.max(Verdict::of(VerdictKind::Explain, "verified_install", TextKey::InstallVerified));
            }
            (Some(_), Some(_)) => {
                verdict = verdict.max(Verdict::of(VerdictKind::Warn, "unverified_install", TextKey::InstallUnverified));
            }
            _ if needs_admin => {
                let expected = f.plan_step.is_some_and(|p| p.needs_admin) || f.admin_confirmed;
                verdict = verdict.max(if expected {
                    Verdict::of(VerdictKind::Explain, "needs_admin", TextKey::AdminExpected)
                } else {
                    Verdict::of(VerdictKind::CheckGoal, "needs_admin", TextKey::AdminUnexpected)
                });
            }
            _ => {}
        }
        verdict
    }
}
