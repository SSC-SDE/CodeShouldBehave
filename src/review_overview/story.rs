//! A read-only projection: references into the canonical report, never new findings.
use super::{
    construction,
    direction::{self, Observation},
    pairs::{self, Pair, short},
};
use crate::{
    Review,
    findings::{CanonicalReport, Finding},
};

pub(crate) struct Chapter<'a> {
    pub heading: String,
    pub text: String,
    pub limit: &'static str,
    pub facts: Vec<&'a Finding>,
}

pub(crate) struct Question<'a> {
    pub title: String,
    pub reason: String,
    pub fact: Option<&'a Finding>,
}

pub(crate) struct Story<'a> {
    pub report: &'a CanonicalReport,
    pub digest: String,
    pub(super) items: Vec<Observation<'a>>,
    pub title: String,
    pub lead: String,
    pub limit: &'static str,
    pub(super) pairs: Vec<Pair<'a>>,
    pub build: Chapter<'a>,
    pub runtime: Chapter<'a>,
    pub central: Option<(String, &'static str)>,
    pub focus: Vec<Question<'a>>,
}

fn flow_rank(item: &Observation<'_>) -> Option<u8> {
    Some(match item.finding.claim {
        "error_propagation_syntax_changed" => 0,
        "branch_or_loop_syntax_changed" => 1,
        "return_syntax_changed" => 2,
        "local_call_added" | "local_call_removed" => 3,
        "flow_construct_observed" | "local_call_observed" => 4,
        _ => return None,
    })
}

fn limits(review: &Review, report: &CanonicalReport) -> &'static str {
    match report.outcome() {
        "FAILED" => "Analysis failed. The available source does not support a reliable comparison.",
        "PARTIAL_FAILURE" => {
            "Some files could not be read or parsed. The comparison is incomplete."
        }
        "UNSUPPORTED" => {
            "The available files are outside the supported analysis. This is not a clean review."
        }
        _ if report.truncated() => {
            "The finding limit was reached. This story covers only the retained evidence."
        }
        _ if !review.warnings.is_empty() => {
            "The comparison has warnings. Check coverage before relying on the selected excerpts."
        }
        "LIMITED" => "Coverage is limited. Missing observations do not rule out other changes.",
        _ => "This comparison covers written source, not a build or a running system.",
    }
}

impl<'a> Story<'a> {
    pub(crate) fn design_limits(&self) -> impl Iterator<Item = String> + '_ {
        let profiles = self.report.design_coverage();
        [("HLD", "hld_before", "hld_after"), ("LLD", "lld_before", "lld_after")]
            .into_iter()
            .map(|(name, before, after)| {
                let (Some(a), Some(b)) = (profiles.get(before), profiles.get(after)) else {
                    return format!("{name}: no paired coverage was supplied.");
                };
                format!("{name} (baseline → proposal): {} → {} indexed, {} → {} failed, {} → {} deferred, {} → {} unsupported. {}",
                    a.indexed, b.indexed, a.failed, b.failed, a.deferred, b.deferred, a.unsupported, b.unsupported,
                    if a.complete && b.complete { "Both inventories complete within scope." } else { "Coverage is incomplete." })
            })
    }

    pub fn new(review: &'a Review, report: &'a CanonicalReport) -> Self {
        let items = direction::observations(&review.architecture, report.findings());
        // observations are ordered by primary path, range and full ID, including ties.
        let construction::Construction {
            mut title,
            mut lead,
            chapter: build,
            pair,
            question,
            path: preferred,
        } = construction::select(review, &items);
        let flow = items
            .iter()
            .filter_map(|o| Some(((Some(o.pin?.path.as_str()) != preferred, flow_rank(o)?), o)))
            .min_by_key(|t| t.0)
            .map(|t| t.1);
        let limit = limits(review, report);
        let mut focus: Vec<_> = question.into_iter().collect();
        let mut central = None;
        let mut pairs: Vec<_> = pair.into_iter().collect();
        let mut runtime = Chapter {
            heading: "No execution path established".into(),
            text: "The available findings do not establish a change to calls or control flow."
                .into(),
            limit: "No runtime behavior or equivalence was measured.",
            facts: vec![],
        };
        if let Some(item) = flow {
            let name = short(item.name);
            let effect = match item.finding.claim {
                "error_propagation_syntax_changed" => "Which errors can now leave",
                "return_syntax_changed" => "Which inputs reach the changed return in",
                "branch_or_loop_syntax_changed" => {
                    "Which inputs take a different branch or loop in"
                }
                _ => "What determines whether execution reaches",
            };
            runtime.heading = format!("{} · {name}", item.title());
            runtime.text = format!(
                "Compare the pinned expressions in {}. The source alone does not establish which path runs.",
                short(&item.pin.unwrap().path)
            );
            runtime.facts.push(item.finding);
            if !lead.is_empty() {
                lead.push(' ');
            }
            lead.push_str(&format!(
                "In {name}, compare the written {}.",
                match item.finding.claim {
                    "error_propagation_syntax_changed" => "use of ?",
                    "branch_or_loop_syntax_changed" => "control flow",
                    "return_syntax_changed" => "returns",
                    _ => "call or control construct",
                }
            ));
            focus.insert(0, Question { title: format!("{effect} {name}?"), reason: "Check the enclosing conditions and exits. A source edit need not change the path taken for every input.".into(), fact: Some(item.finding) });
            pairs.push(Pair::observed(
                review,
                item,
                "Runtime · written source",
                runtime.limit,
            ));
        } else if let Some((call, targets)) = pairs::calls(review, &items, preferred) {
            let [before, after] = &call.sides;
            if call.facts.len() == 2 {
                runtime.heading = format!("The calls written inside {}", before.term);
                runtime.text = format!(
                    "The two declarations named {} contain the calls shown above. A shared name does not establish method identity or an equivalent result.",
                    before.term
                );
                if !lead.is_empty() {
                    lead.push(' ');
                }
                lead.push_str(&format!(
                    "In {}, compare the baseline call {} with the proposed call {}.",
                    before.term, before.detail, after.detail
                ));
            } else {
                let cell = if after.pin.is_some() { after } else { before };
                runtime.heading = format!("A call to inspect in {}", cell.term);
                runtime.text = format!(
                    "The {} contains {}. A corresponding call on the other side is not established.",
                    if after.pin.is_some() {
                        "proposal"
                    } else {
                        "baseline"
                    },
                    cell.source.map(short).unwrap_or_else(|| cell.term.clone())
                );
                if lead.is_empty() {
                    lead = runtime.text.clone();
                }
            }
            runtime.limit = "The target is unconfirmed. A name match cannot identify the implementation that runs.";
            runtime.facts.clone_from(&call.facts);
            let pin = after
                .pin
                .or(before.pin)
                .expect("a call comparison has a pinned site");
            let question = Question {
                title: format!("Which implementation receives the call to {}?", short(&pin.symbol)),
                reason: "Check the receiver and the available implementations. A matching name alone cannot establish dispatch.".into(),
                fact: call.facts.last().copied(),
            };
            pairs.push(call);
            if let Some(targets) = targets {
                let [a, b] = &targets.sides;
                if !a.detail.is_empty() && a.detail == b.detail {
                    central = Some((
                        format!("Is {} part of the contract?", a.detail),
                        "The same expression appears in both candidate bodies. That does not establish which implementation runs or whether callers get the same result.",
                    ));
                }
                pairs.push(targets);
            }
            focus.insert(0, question);
        } else if let Some(pair) = pairs::lexical(review, true) {
            runtime.text = pair.note.into();
            pairs.push(pair);
        }
        if title.is_empty() {
            title = if !runtime.facts.is_empty() {
                runtime.heading.clone()
            } else if !pairs.is_empty() {
                "A change in the written names".into()
            } else if report.outcome() == "SUCCESS_NO_FINDINGS" {
                "No change established within this scope".into()
            } else {
                "The architectural direction is not established".into()
            };
        }
        if lead.is_empty() {
            lead = if !build.facts.is_empty() {
                build.text.clone()
            } else {
                limit.into()
            };
        }
        if let Some(item) = items
            .iter()
            .find(|o| o.finding.claim == "responsibility_extraction_candidate")
        {
            focus.push(Question { title: format!("What should move behind {}?", short(item.name)), reason: "A call into a new inline module suggests a possible extraction. It does not establish a transfer of responsibility.".into(), fact: Some(item.finding) });
        }
        if let Some(item) = items.iter().find(|o| {
            o.kind == "mod_item"
                && o.finding.claim == "declaration_added"
                && !build.facts.contains(&o.finding)
        }) {
            focus.push(Question { title: format!("Which consumers need the {} module?", short(item.name)), reason: "The proposal declares this module. The declaration alone does not establish its effective visibility.".into(), fact: Some(item.finding) });
        }
        if focus.is_empty() {
            let first = items.first();
            let path = first
                .and_then(|o| o.pin)
                .map(|p| &p.path)
                .or_else(|| review.files.first().map(|f| &f.path));
            focus.push(Question { title: path.map_or_else(|| "What does the selected comparison cover?".into(), |path| format!("What remains unverified in {}?", short(path))), reason: first.map_or_else(|| "Inspect the included source and coverage before drawing conclusions from an empty comparison.".into(), |o| format!("{}. Check the pinned evidence and analysis limits.", o.title())), fact: first.map(|o| o.finding) });
        }
        focus.truncate(3);
        Self {
            report,
            digest: report.sha256(),
            central,
            items,
            title,
            lead,
            limit,
            pairs,
            build,
            runtime,
            focus,
        }
    }
}
