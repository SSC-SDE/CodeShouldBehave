//! The broker gets inert presentation data, not a second analysis or an HTML document.
#[cfg(feature = "server")]
use super::pairs;
use super::{Story, direction, story::Chapter};
#[cfg(feature = "server")]
use crate::findings::Finding;
#[cfg(feature = "server")]
use serde_json::{Value, json};

#[cfg(feature = "server")]
fn refs(facts: &[&Finding]) -> Vec<String> {
    facts.iter().map(|fact| fact.id.clone()).collect()
}

#[cfg(feature = "server")]
fn chapter(section: &Chapter<'_>) -> Value {
    json!({"heading":section.heading, "text":section.text, "limit":section.limit,
        "refs":refs(&section.facts)})
}

impl Story<'_> {
    #[cfg(feature = "server")]
    pub(crate) fn workspace_value(&self) -> Result<Value, String> {
        let pairs = self
            .pairs
            .iter()
            .map(|pair| {
                let sides = pair.sides.each_ref().map(|cell| {
                    json!({"term":cell.term,"detail":cell.detail,
                    "source":cell.source.map(pairs::preview),
                    "location":cell.pin.map(|p|format!("{}:{}",p.path,p.range[0]))})
                });
                json!({"label":pair.label,"sides":sides,"note":pair.note,"refs":refs(&pair.facts)})
            })
            .collect::<Vec<_>>();
        let focus = self
            .focus
            .iter()
            .map(|q| {
                json!({"title":q.title,"reason":q.reason,
            "refs":q.fact.map(|f|&f.id).into_iter().collect::<Vec<_>>() })
            })
            .collect::<Vec<_>>();
        let value = json!({"schema_version":"csb-private-story-v1",
            "analysis_review_id":self.report.comparison_id(),"canonical_sha256":self.digest,
            "mode":self.report.comparison_mode(),"selected_baseline":self.report.selected_baseline(),
            "baseline":self.report.effective_baseline(),"proposal":self.report.proposal(),
            "title":self.title,"lead":self.lead,"limit":self.limit,"central":self.central,
            "design_limits":self.design_limits().collect::<Vec<_>>(),
            "build":chapter(&self.build),"runtime":chapter(&self.runtime),"pairs":pairs,"focus":focus});
        let bytes = serde_json::to_vec(&value).map_err(|_| "Cannot encode private story")?;
        if bytes.len() > 256 * 1024 {
            return Err("Private story exceeds 256 KiB".into());
        }
        Ok(value)
    }

    pub(crate) fn check_summary(&self) -> String {
        let first = |chapter: &Chapter<'_>| chapter.facts.first().map(|fact| fact.claim);
        check_summary(first(&self.build), first(&self.runtime))
    }
}

// Closed vocabulary for restricted surfaces. Never interpolate a path, name, source
// excerpt, reviewer label, or warning into a Check, even if it looks innocuous.
pub(crate) fn topic(claim: &str) -> Option<(&'static str, &'static str, &'static str)> {
    let (area, question) = match claim {
        "declaration_added" | "proposal_declaration_presence" => {
            ("build", "Which consumers need the proposed declaration?")
        }
        "declaration_removed" => (
            "build",
            "Which consumers still refer to the removed declaration?",
        ),
        "declaration_modified" | "signature_changed" | "module_modified" | "visibility_changed" => {
            ("build", "Which consumers rely on the previous contract?")
        }
        "branch_or_loop_syntax_changed" => {
            ("runtime", "Which inputs reach a different branch or loop?")
        }
        "error_propagation_syntax_changed" => {
            ("runtime", "Which errors can leave the enclosing operation?")
        }
        "return_syntax_changed" => ("runtime", "Which paths reach the changed return?"),
        "flow_construct_observed" => (
            "runtime",
            "Is there a corresponding decision on the other side?",
        ),
        "local_call_added"
        | "local_call_removed"
        | "local_call_retained"
        | "local_call_observed" => (
            "runtime",
            "Under what conditions is this written call reached?",
        ),
        "name_only_candidate"
        | "ambiguous_target"
        | "unresolved_target"
        | "qualified_target_unknown" => ("runtime", "Which implementation receives the call?"),
        _ => return None,
    };
    Some((area, direction::title(claim, ""), question))
}

pub(crate) fn check_summary(build: Option<&str>, runtime: Option<&str>) -> String {
    let b = build.and_then(topic);
    let r = runtime.and_then(topic);
    let headline = b
        .or(r)
        .map_or("Architectural direction not established", |t| t.1);
    let construction = b.map_or("No selected contract observation", |t| t.1);
    let operation = r.map_or("No selected execution-path observation", |t| t.1);
    let question = r
        .or(b)
        .map_or("What remains outside the analysis scope?", |t| t.2);
    format!(
        "**{headline}**\n\n- Build time: {construction}. Compilation was not measured.\n- Runtime: {operation}. Execution is not established.\n- Review: {question}"
    )
}
