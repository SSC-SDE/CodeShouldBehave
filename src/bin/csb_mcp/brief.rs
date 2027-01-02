use flowdiff::{
    AnalysisResult, Coverage,
    findings::{Classification, Finding},
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub(super) struct Brief {
    base: String,
    head: String,
    outcome: &'static str,
    incomplete: bool,
    coverage: Coverage,
    components: String,
    dependencies: String,
    behaviour: String,
}

impl Brief {
    pub(super) fn from_review(result: &AnalysisResult) -> Self {
        let graph = &result.review.architecture;
        let before: BTreeMap<_, _> = graph
            .before
            .iter()
            .filter(|node| node.path.ends_with(".rs"))
            .map(|node| (node.path.as_str(), node))
            .collect();
        let after: BTreeMap<_, _> = graph
            .after
            .iter()
            .filter(|node| node.path.ends_with(".rs"))
            .map(|node| (node.path.as_str(), node))
            .collect();
        let added = after.keys().filter(|p| !before.contains_key(*p));
        let removed = before.keys().filter(|p| !after.contains_key(*p));
        let modified = before.iter().filter_map(|(path, old)| {
            after
                .get(path)
                .filter(|new| new.oid != old.oid)
                .map(|_| path)
        });
        let mut changes = Vec::new();
        for (label, paths) in [
            ("+", sample(added, 2)),
            ("−", sample(removed, 1)),
            ("~", sample(modified, 1)),
        ] {
            if let Some(paths) = paths {
                changes.push(format!("{label}{paths}"));
            }
        }
        let components = format!(
            "{}→{} Rust components observed{}",
            before.len(),
            after.len(),
            if changes.is_empty() {
                String::new()
            } else {
                format!("; {}", changes.join("; "))
            }
        );

        // Unknown edges can still be observed on one side. Report only unique name
        // candidates; a shared method name doesn't identify a receiver.
        let candidates = graph.edges.iter().filter_map(|(from, to, name, status)| {
            if *status == "retained" || !safe_label(from) || !safe_label(to) || !safe_label(name) {
                return None;
            }
            let [old, new] = [&before, &after].map(|side| {
                side.get(from.as_str())
                    .is_some_and(|node| node.calls.contains(name))
                    && side
                        .get(to.as_str())
                        .is_some_and(|node| node.definitions.contains(name))
            });
            if old == new {
                return None;
            }
            let side = if old { &before } else { &after };
            (side
                .values()
                .filter(|node| node.definitions.contains(name))
                .take(2)
                .count()
                == 1)
                .then_some((old, (from, to, name)))
        });
        let lost = candidates
            .clone()
            .find_map(|(old, edge)| old.then_some(edge));
        let mut gained = candidates.filter_map(|(old, edge)| (!old).then_some(edge));
        let replacement =
            lost.and_then(|(source, _, _)| gained.clone().find(|(from, _, _)| *from == source));
        let edge_label =
            |(from, to, name): (&String, &String, &String)| format!("{from} → {to} ({name})");
        let dependencies = match (
            lost.map(edge_label),
            replacement.or_else(|| gained.next()).map(edge_label),
        ) {
            (Some(old), Some(new)) => format!("−{old}; +{new}"),
            (Some(old), None) => format!("−{old}"),
            (None, Some(new)) => format!("+{new}"),
            (None, None) => "No unambiguous name-match change observed".into(),
        };

        let behaviour = behaviour_signal(result)
            .map(|(finding, observation, question)| {
                let location = finding
                    .evidence
                    .iter()
                    .rev()
                    .find(|e| e.side == "after" && safe_label(&e.path))
                    .or_else(|| finding.evidence.iter().find(|e| safe_label(&e.path)))
                    .map_or_else(String::new, |e| {
                        format!(" at {}:{} ({})", e.path, e.range[0], e.side)
                    });
                format!("{observation}{location}; {question}")
            })
            .unwrap_or_else(|| "No supported signal surfaced; behaviour may still differ".into());

        Self {
            base: result.baseline.as_str().into(),
            head: result.proposal.as_str().into(),
            outcome: result.canonical.outcome(),
            incomplete: super::incomplete(result),
            coverage: result.coverage.clone(),
            components,
            dependencies,
            behaviour,
        }
    }

    pub(super) fn text(&self) -> String {
        let coverage = match self.outcome {
            _ if !self.incomplete => "within engine scope",
            "FAILED" => "analysis failed; no reliable conclusions",
            "PARTIAL_FAILURE" => "partial failure; inspect manually",
            "UNSUPPORTED" => "unsupported input; no reliable conclusions",
            _ => "incomplete; inspect manually",
        };
        format!(
            "**Architecture:** {}\n**Dependency candidates:** {}\n**Behaviour signal:** {}\n**Coverage:** {coverage} ({} unsupported, {} failed, {} deferred). Static only; runtime not verified.",
            self.components,
            self.dependencies,
            self.behaviour,
            self.coverage.unsupported,
            self.coverage.failed,
            self.coverage.deferred
        )
    }
}

pub(super) fn behaviour_signal(
    result: &AnalysisResult,
) -> Option<(&Finding, &'static str, &'static str)> {
    [
        (
            "error_propagation_syntax_changed",
            "Error propagation syntax changed",
            "check failure paths",
        ),
        (
            "return_syntax_changed",
            "Return syntax changed",
            "check caller-visible outcomes",
        ),
        (
            "branch_or_loop_syntax_changed",
            "Branch/loop syntax changed",
            "check which inputs reach it",
        ),
        (
            "local_call_added",
            "Local call added",
            "check ordering and effects",
        ),
        (
            "local_call_removed",
            "Local call removed",
            "check whether its effects are still needed",
        ),
    ]
    .into_iter()
    .find_map(|(claim, observation, question)| {
        result
            .canonical
            .findings()
            .iter()
            .find(|f| f.claim == claim && f.classification != Classification::Unknown)
            .map(|finding| (finding, observation, question))
    })
}

fn sample<'a>(paths: impl Iterator<Item = &'a &'a str>, limit: usize) -> Option<String> {
    let mut count = 0;
    let mut shown = 0;
    let mut labels = String::new();
    for &path in paths {
        count += 1;
        if shown < limit && safe_label(path) {
            if shown > 0 {
                labels.push_str(", ");
            }
            labels.push_str(path);
            shown += 1;
        }
    }
    if count == 0 {
        None
    } else if shown == 0 {
        Some(format!("{count} paths"))
    } else if count > shown {
        Some(format!("{labels} (+{} more)", count - shown))
    } else {
        Some(labels)
    }
}

fn safe_label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 56
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/'))
}
