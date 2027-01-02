//! A read-only projection: references into the canonical report, never new findings.
use super::{
    construction,
    direction::{self, Observation},
    guard,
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
    pub perspectives: Option<[String; 2]>,
}

pub(crate) struct Story<'a> {
    pub report: &'a CanonicalReport,
    pub digest: String,
    pub(super) items: Vec<Observation<'a>>,
    pub title: String,
    pub lead: String,
    pub limit: &'static str,
    pub(super) pairs: Vec<Pair<'a>>,
    pub(super) sequence: Option<guard::Sequence<'a>>,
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
        "LIMITED" => "Coverage is limited. Other changes may be missing.",
        _ => "Source comparison only. No build or runtime tests.",
    }
}

fn comparison_status(review: &Review, report: &CanonicalReport) -> &'static str {
    if report.outcome().starts_with("SUCCESS_") && review.warnings.is_empty() {
        if review.base == review.head {
            "No change"
        } else {
            "No change detected"
        }
    } else {
        "Not determined"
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
            chapter: mut build,
            pair,
            question,
            path: preferred,
            owner,
        } = construction::select(review, &items);
        let flow = items
            .iter()
            .filter_map(|o| {
                let rank = flow_rank(o)?;
                let other_file = Some(o.pin?.path.as_str()) != preferred;
                let other_owner = owner.is_some_and(|key| key != (o.scope, o.name));
                Some(((rank == 4, other_file, other_owner, rank), o))
            })
            .min_by_key(|t| t.0)
            .map(|t| t.1);
        let limit = limits(review, report);
        let mut focus: Vec<_> = question.into_iter().collect();
        let mut central = None;
        let mut sequence = None;
        let mut pairs: Vec<_> = pair.into_iter().collect();
        let mut runtime = Chapter {
            heading: String::new(),
            text: String::new(),
            limit: "",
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
            let path = short(&item.pin.unwrap().path);
            runtime.heading = "Not determined".into();
            runtime.text = format!("No matching version of {name} to compare.");
            runtime.facts.push(item.finding);
            let mut question = Question {
                title: format!("{effect} {name}?"),
                reason: path,
                fact: Some(item.finding),
                perspectives: None,
            };
            let mut pair = Pair::observed(review, item, "Runtime · written source", runtime.limit);
            if !name.is_empty() {
                let direct_return = pair.sides[1]
                    .source
                    .filter(|_| {
                        item.finding.claim == "branch_or_loop_syntax_changed"
                            && item.finding.classification
                                == crate::findings::Classification::Verified
                    })
                    .and_then(guard::early_return);
                if let Some((condition, value)) = direct_return {
                    let call = pairs.first().and_then(|signature| {
                        let fact = signature.facts.first()?;
                        let [before, after] = &signature.sides;
                        let pin = after.pin?;
                        let branch = pair.sides[1].pin?;
                        if fact.claim != "signature_changed"
                            || pin.path != branch.path
                            || pin.blob != branch.blob
                            || pin.range[..2] > branch.range[..2]
                            || pin.range[2..] < branch.range[2..]
                        {
                            return None;
                        }
                        guard::guarded_call(before.source?, after.source?, pair.sides[1].source?)
                    });
                    if let Some(call) = call {
                        let (expression, target) = (call.expression, call.target);
                        title = format!("{name} adds a check before {target}");
                        lead = format!(
                            "When {condition}, {name} returns {value} instead of calling {target}."
                        );
                        pair.sides[0].term = expression.into();
                        pair.sides[1].term = format!("if {condition} {{ return {value}; }}");
                        runtime.heading = "Changed".into();
                        runtime.text = format!(
                            "Before, {name} called {target} immediately. Now, when {condition}, it returns {value} instead."
                        );
                        question.title = format!("How should callers handle {value}?");
                        question.reason =
                            format!("Check whether callers still assume {target} ran.");
                        if let Some(policy) =
                            super::policy::blank_input(review, &items, &pairs[0], condition)
                        {
                            pair.sides[1].related = Some(policy);
                            question.perspectives = Some([
                                format!("Does nonblank input still reach {target} exactly once?"),
                                format!(
                                    "Could whitespace-only input be reported as a success if the caller ignores {value}?"
                                ),
                            ]);
                            title = format!("Blank input no longer reaches {target}");
                            lead = format!(
                                "{name} now returns {value} for empty or whitespace-only input."
                            );
                            runtime.text = format!(
                                "Before, {name} called {target} immediately. Now it checks for blank input first."
                            );
                            question.reason =
                                format!("Compare how {name} handles blank and nonblank input.");
                        } else {
                            question.perspectives = Some([
                                format!(
                                    "When the check passes, does {name} still call {target} exactly once?"
                                ),
                                format!("Can a caller ignore {value} and assume {target} ran?"),
                            ]);
                        }
                        sequence = Some(guard::Sequence {
                            call,
                            entry: item.name,
                            condition,
                            exit: value,
                            blank: pair.sides[1].related.is_some(),
                        });
                        focus.clear();
                    } else {
                        if !lead.is_empty() {
                            lead.push_str(" · ");
                        }
                        runtime.text =
                            format!("The proposed {name} returns {value} when {condition}.");
                        lead.push_str(&runtime.text);
                        question.title = format!("Should {name} return {value} when {condition}?");
                        question.perspectives = Some([
                            format!("Does {name} return {value} for the intended inputs?"),
                            format!("Could {condition} make {name} return {value} too early?"),
                        ]);
                    }
                } else if let Some(change) = match item.finding.claim {
                    "error_propagation_syntax_changed" => Some("changes how it uses ?"),
                    "return_syntax_changed" => Some("changes how it returns"),
                    "branch_or_loop_syntax_changed" => Some("changes a branch or loop"),
                    "local_call_added" => Some("adds a call"),
                    "local_call_removed" => Some("removes a call"),
                    _ => None,
                } {
                    if !lead.is_empty() {
                        lead.push_str(" · ");
                    }
                    let [before, after] = &pair.sides;
                    runtime.text = match item.finding.claim {
                        "local_call_added" => format!("Added a call to {name}."),
                        "local_call_removed" => format!("Removed a call to {name}."),
                        _ if before.term != after.term
                            && before.source.is_some()
                            && after.source.is_some() =>
                        {
                            format!("{name}: {} → {}", before.term, after.term)
                        }
                        _ => format!("{name} {change}."),
                    };
                    lead.push_str(&format!("{name} {change}."));
                }
            }
            question
                .perspectives
                .get_or_insert_with(|| super::modes::prompts(item, &name));
            focus.insert(0, question);
            pairs.push(pair);
        } else if let Some((call, targets)) = pairs::calls(review, &items, preferred) {
            let [before, after] = &call.sides;
            if call.facts.len() == 2 {
                runtime.heading = "Not determined".into();
                runtime.text = format!("{}: {} → {}", before.term, before.detail, after.detail);
                if !lead.is_empty() {
                    lead.push(' ');
                }
                lead.push_str(&format!(
                    "In {}, compare the baseline call {} with the proposed call {}.",
                    before.term, before.detail, after.detail
                ));
            } else {
                let cell = if after.pin.is_some() { after } else { before };
                runtime.heading = "Not determined".into();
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
                perspectives: Some([
                    format!("Which implementation should handle {}?", short(&pin.symbol)),
                    format!("Could {} resolve to a different implementation than intended?", short(&pin.symbol)),
                ]),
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
            pairs.push(pair);
        }
        for chapter in [&mut build, &mut runtime] {
            if chapter.facts.is_empty() {
                chapter.heading = comparison_status(review, report).into();
            }
        }
        if title.is_empty() {
            title = if !runtime.facts.is_empty() {
                match flow {
                    Some(item) if !item.name.is_empty() => {
                        let topic = match item.finding.claim {
                            "return_syntax_changed" => "Return changed",
                            "branch_or_loop_syntax_changed" => "Control flow changed",
                            "error_propagation_syntax_changed" => "Error handling changed",
                            "local_call_added" => "New call",
                            "local_call_removed" => "Removed call",
                            _ => "Unpaired source",
                        };
                        format!("{topic}: {}", short(item.name))
                    }
                    _ => "Call target not confirmed".into(),
                }
            } else if !pairs.is_empty() {
                "Names changed in the source".into()
            } else if report.outcome() == "SUCCESS_NO_FINDINGS" {
                "No architectural changes detected".into()
            } else {
                "Not enough evidence to compare architecture".into()
            };
        }
        if lead.is_empty() {
            lead = if !build.facts.is_empty() {
                build.text.clone()
            } else if !runtime.facts.is_empty() {
                runtime.text.clone()
            } else if !pairs.is_empty() {
                "Names alone do not confirm a dependency or a call.".into()
            } else {
                String::new()
            };
        }
        if let Some(item) = items
            .iter()
            .find(|o| o.finding.claim == "responsibility_extraction_candidate")
        {
            let name = short(item.name);
            focus.push(Question {
                title: format!("What should move behind {name}?"),
                reason: "A call into a new inline module suggests a possible extraction. It does not establish a transfer of responsibility.".into(),
                fact: Some(item.finding),
                perspectives: Some([
                    format!("Which responsibility can {name} now handle on its own?"),
                    format!("Could the caller and {name} both perform the same work?"),
                ]),
            });
        }
        if focus.is_empty() {
            let first = items.first();
            let path = first
                .and_then(|o| o.pin)
                .map(|p| &p.path)
                .or_else(|| review.files.first().map(|f| &f.path));
            focus.push(Question { title: path.map_or_else(|| "What does the selected comparison cover?".into(), |path| format!("What remains unverified in {}?", short(path))), reason: first.map_or_else(|| "Inspect the included source and coverage before drawing conclusions from an empty comparison.".into(), |o| format!("{}. Check the pinned evidence and analysis limits.", o.title())), fact: first.map(|o| o.finding), perspectives: None });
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
            sequence,
            build,
            runtime,
            focus,
        }
    }
}
