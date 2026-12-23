//! Only selected canonical references cross the private/public boundary. Regenerate
//! prose from a closed vocabulary; the private view can contain arbitrary source.
use super::{PublicBundle, PublicPolicy, canonical_json, policy};
use crate::{
    PathScope,
    review_overview::delivery::{check_summary, topic},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const FILE: &str = "story.json";
const INVALID: &str = "Invalid public story binding";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pin {
    side: String,
    path: String,
    blob: String,
    range: [usize; 4],
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fact {
    id: String,
    claim: String,
    classification: String,
    evidence: Vec<Pin>,
}

fn valid_id(value: &str) -> bool {
    value.len() == 64 && policy::oid(value)
}

fn check_fact(
    fact: &Fact,
    nodes: &BTreeMap<&str, &Value>,
    scope: &PathScope,
) -> Result<(), String> {
    let class = match fact.claim.as_str() {
        "name_only_candidate" => "INFERRED",
        "ambiguous_target" | "unresolved_target" | "qualified_target_unknown" => "UNKNOWN",
        _ => "VERIFIED",
    };
    if topic(&fact.claim).is_none()
        || fact.classification != class
        || !valid_id(&fact.id)
        || fact.evidence.is_empty()
        || fact.evidence.len() > 16
    {
        return Err(INVALID.into());
    }
    for p in &fact.evidence {
        let key = match p.side.as_str() {
            "before" => "blobBefore",
            "after" => "blobAfter",
            _ => return Err(INVALID.into()),
        };
        let [a, b, c, d] = p.range;
        policy::safe_path(&p.path)?;
        if !scope.allows(&p.path)
            || crate::sensitive_path(&p.path)
            || !policy::oid(&p.blob)
            || nodes
                .get(p.path.as_str())
                .is_none_or(|node| node[key] != p.blob)
            || a == 0
            || b == 0
            || d == 0
            || (a, b) >= (c, d)
            || p.range.iter().any(|v| *v > u32::MAX as usize)
        {
            return Err(INVALID.into());
        }
    }
    Ok(())
}

fn render(artifact: &Value, mode: &str, facts: &[Fact], limited: bool) -> Result<Value, String> {
    if !matches!(mode, "exact" | "merge-base")
        || mode == "exact" && artifact["baseline"] != artifact["selected_baseline"]
    {
        return Err(INVALID.into());
    }
    let mut pairs = Vec::new();
    let mut focus = Vec::new();
    let mut headline = None;
    let mut chapter = |area: &str, label: &str, limit: &str| {
        let selected = facts
            .iter()
            .filter(|f| topic(&f.claim).is_some_and(|t| t.0 == area))
            .collect::<Vec<_>>();
        let refs = selected.iter().map(|f| &f.id).collect::<Vec<_>>();
        let mut heading = "Not established within the published evidence";
        let mut text = "No selected observation is available for this perspective.".to_owned();
        if let Some(first) = selected.first() {
            let (_, title, question) = topic(&first.claim).expect("selected topic");
            headline.get_or_insert(title);
            heading = title;
            text = format!(
                "Inspect the cited locations in {}. The public projection omits private names and excerpts.",
                first.evidence[0].path
            );
            focus.push(json!({"title":question,"reason":limit,"refs":refs}));
            let sides = ["before", "after"].map(|side| {
                // Only the runtime chapter can also contain the other half of
                // a paired call. Build references can be unrelated declarations.
                let pin = selected
                    .iter()
                    .take(if area == "runtime" { selected.len() } else { 1 })
                    .flat_map(|fact| &fact.evidence)
                    .find(|p| p.side == side);
                let term = pin.map_or_else(
                    || "No selected pin".into(),
                    |p| format!("{}:{}", p.path, p.range[0]),
                );
                let detail = match (first.claim.as_str(), side, pin.is_some()) {
                    ("declaration_added", "before", false)
                    | ("declaration_removed", "after", false) => "Not declared here",
                    (_, _, false) => "Not proof of absence",
                    ("declaration_added", _, _) => "New declaration",
                    ("declaration_removed", _, _) => "Removed declaration",
                    ("signature_changed", "before", _) => "Previous signature",
                    ("signature_changed", _, _) => "Revised signature",
                    ("branch_or_loop_syntax_changed", "before", _) => "Previous decision",
                    ("branch_or_loop_syntax_changed", _, _) => "Revised decision",
                    (_, "before", _) => "Baseline source location",
                    _ => "Proposed source location",
                };
                json!({"term":term,"detail":detail})
            });
            pairs.push(json!({"label":label,"sides":sides,"note":limit,"refs":refs}));
        }
        json!({"heading":heading,"text":text,"limit":limit,"refs":refs})
    };
    let build = chapter(
        "build",
        "Written contract",
        "Source contracts do not establish a successful build or compiler binding.",
    );
    let runtime = chapter(
        "runtime",
        "Written operation",
        "Written calls and decisions do not establish execution, dispatch or equivalence.",
    );
    if focus.is_empty() {
        focus.push(json!({"title":"What is outside this published comparison?","reason":"Check scope and available design evidence before concluding that behavior is unchanged.","refs":[]}));
    }
    let first = |area: &str| {
        facts
            .iter()
            .find(|f| topic(&f.claim).is_some_and(|t| t.0 == area))
            .map(|f| f.claim.as_str())
    };
    let summary = check_summary(first("build"), first("runtime"));
    Ok(
        json!({"schema_version":"csb-public-story-v1","analysis_review_id":artifact["analysis_review_id"],"check_summary":summary,
        "mode":mode,"selected_baseline":artifact["selected_baseline"],"baseline":artifact["baseline"],"proposal":artifact["proposal"],
        "title":headline.unwrap_or("Architectural direction not established"),"lead":"Compare the selected source observations before reviewing the detailed design and code.",
        "limited":limited,"limit":if limited {"Analysis was limited. This is a selection, not a complete inventory."} else {"Selected public evidence only. No compilation or execution was measured."},
        "build":build,"runtime":runtime,"focus":focus,"pairs":pairs,"evidence":facts}),
    )
}

fn inventory(artifact: &Value) -> Result<BTreeMap<&str, &Value>, String> {
    let mut nodes = BTreeMap::new();
    for node in artifact["architecture"]["nodes"]
        .as_array()
        .ok_or(INVALID)?
    {
        if nodes
            .insert(node["path"].as_str().ok_or(INVALID)?, node)
            .is_some()
        {
            return Err(INVALID.into());
        }
    }
    Ok(nodes)
}

pub(super) fn project(
    private: &Value,
    selected: &Value,
    public: &Value,
    policy: &PublicPolicy,
    scope: &PathScope,
) -> Result<Value, String> {
    let report = &private["canonical"];
    let mode = private["comparison_mode"].as_str().ok_or(INVALID)?;
    if selected["schema_version"] != "csb-private-story-v1"
        || report["version"] != "csb-findings-v1"
        || report["input_id"] != private["review_id"]
        || report["repository"] != private["scope_manifest"]["primary_repository"]
        || selected["analysis_review_id"] != private["review_id"]
        || selected["canonical_sha256"] != private["canonical_sha256"]
        || !selected["canonical_sha256"].as_str().is_some_and(valid_id)
        || selected["mode"] != mode
        || report["comparison_mode"] != mode
        || mode != policy.baseline_mode.replace('_', "-")
    {
        return Err(INVALID.into());
    }
    for key in ["selected_baseline", "baseline", "proposal"] {
        let pin = if key == "baseline" {
            "effective_baseline"
        } else {
            key
        };
        if selected[key] != private[key] || report[pin] != private[key] {
            return Err(INVALID.into());
        }
    }
    let nodes = inventory(public)?;
    let mut indices = BTreeMap::new();
    let all = report["findings"].as_array().ok_or(INVALID)?;
    if all.len() > 3000 {
        return Err(INVALID.into());
    }
    for f in all {
        if indices
            .insert(f["id"].as_str().ok_or(INVALID)?, f)
            .is_some()
        {
            return Err(INVALID.into());
        }
    }
    let mut facts = Vec::new();
    let mut seen = BTreeSet::new();
    for area in ["build", "runtime"] {
        for id in selected[area]["refs"]
            .as_array()
            .ok_or(INVALID)?
            .iter()
            .take(4)
        {
            let id = id.as_str().ok_or(INVALID)?;
            if !seen.insert(id) {
                return Err(INVALID.into());
            }
            let f = indices.get(id).ok_or(INVALID)?;
            let claim = f["claim"].as_str().ok_or(INVALID)?;
            if topic(claim).is_none_or(|t| t.0 != area) {
                return Err(INVALID.into());
            }
            let mut evidence = Vec::new();
            for p in f["evidence"].as_array().ok_or(INVALID)? {
                let side = p["side"].as_str().ok_or(INVALID)?;
                if p["commit"]
                    != private[if side == "before" {
                        "baseline"
                    } else {
                        "proposal"
                    }]
                {
                    return Err(INVALID.into());
                }
                evidence.push(Pin {
                    side: side.into(),
                    path: p["path"].as_str().ok_or(INVALID)?.into(),
                    blob: p["blob"].as_str().ok_or(INVALID)?.into(),
                    range: serde_json::from_value(p["range"].clone()).map_err(|_| INVALID)?,
                });
            }
            let fact = Fact {
                id: id.into(),
                claim: claim.into(),
                classification: f["classification"].as_str().ok_or(INVALID)?.into(),
                evidence,
            };
            check_fact(&fact, &nodes, scope)?;
            facts.push(fact);
        }
    }
    let limited = !matches!(
        report["outcome"].as_str(),
        Some("SUCCESS_WITH_FINDINGS" | "SUCCESS_NO_FINDINGS")
    ) || report["truncated"] != false
        || public["warnings"].as_array().is_none_or(|w| !w.is_empty());
    render(public, mode, &facts, limited)
}

pub(super) fn validate(
    bundle: &PublicBundle,
    artifact: &Value,
    scope: &PathScope,
) -> Result<(), String> {
    let Some(bytes) = bundle.files.get(FILE) else {
        return Ok(());
    };
    if bytes.len() > 256 * 1024 {
        return Err(INVALID.into());
    }
    let mut v: Value = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let facts: Vec<Fact> = serde_json::from_value(v["evidence"].take()).map_err(|_| INVALID)?;
    let mut ids = BTreeSet::new();
    let nodes = inventory(artifact)?;
    if facts.len() > 8 {
        return Err(INVALID.into());
    }
    for f in &facts {
        if !ids.insert(&f.id) {
            return Err(INVALID.into());
        }
        check_fact(f, &nodes, scope)?;
    }
    let expected = render(
        artifact,
        v["mode"].as_str().ok_or(INVALID)?,
        &facts,
        v["limited"].as_bool().ok_or(INVALID)?,
    )?;
    if &canonical_json(&expected)? != bytes {
        return Err(INVALID.into());
    }
    Ok(())
}
