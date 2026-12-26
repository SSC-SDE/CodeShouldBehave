use super::{Result, SetupError};
use crate::public_report::PublicBundle;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

const ROWS: usize = 5;

pub(super) fn review_summary(bundle: &PublicBundle) -> Result<String> {
    bundle.validate().map_err(|_| SetupError::Invalid)?;
    let routes = &bundle.manifest.routes;
    if !routes.sources.is_empty()
        || !routes.file_sources.is_empty()
        || !routes.lld_details.is_empty()
        || routes.lld_catalog.is_some()
    {
        return Err(SetupError::Denied);
    }
    let path = bundle
        .manifest
        .routes
        .hld
        .as_deref()
        .ok_or(SetupError::Invalid)?;
    let bytes = bundle.files.get(path).ok_or(SetupError::Invalid)?;
    let hld: Value = serde_json::from_slice(bytes).map_err(|_| SetupError::Invalid)?;
    let story: Option<Value> = bundle
        .files
        .get("story.json")
        .map(|bytes| serde_json::from_slice(bytes).map_err(|_| SetupError::Invalid))
        .transpose()?;
    render(&hld, story.as_ref())
}

fn render(hld: &Value, story: Option<&Value>) -> Result<String> {
    let before = Side::read(&hld["baseline"])?;
    let after = Side::read(&hld["proposal"])?;
    let changes = hld["delta"]["changes"]
        .as_array()
        .ok_or(SetupError::Invalid)?;
    let coverage = hld["delta"]["coverage"]["complete"]
        .as_bool()
        .ok_or(SetupError::Invalid)?;
    let mut out = String::from(
        "## Architecture: before → after\n\n| Merge base | PR head |\n| --- | --- |\n",
    );
    writeln!(
        out,
        "| {} components · {} relations | {} components · {} relations |",
        before.components.len(),
        before.edges.len(),
        after.components.len(),
        after.edges.len()
    )
    .unwrap();
    writeln!(
        out,
        "| {} | {} |",
        inventory(&before.components),
        inventory(&after.components)
    )
    .unwrap();

    out.push_str("\n### Added, removed and modified architecture\n");
    let mut kinds = [Vec::new(), Vec::new(), Vec::new()];
    let mut contract_changes = false;
    for change in changes {
        if change["relation_id"].is_string() {
            continue;
        }
        let kind = match change["kind"].as_str() {
            Some("added") => 0,
            Some("removed") => 1,
            Some("modified") => 2,
            _ => return Err(SetupError::Invalid),
        };
        let id = text(change, "element_id")?;
        if id.starts_with("contract-") {
            contract_changes = true;
        }
        let name = change["after_name"]
            .as_str()
            .or_else(|| change["before_name"].as_str())
            .ok_or(SetupError::Invalid)?;
        kinds[kind].push(label(name));
    }
    for (kind, mut names) in ["Added", "Removed", "Modified"].into_iter().zip(kinds) {
        names.sort_unstable();
        writeln!(out, "- **{kind} ({}):** {}", names.len(), inventory(&names)).unwrap();
    }

    out.push_str("\n### Dependencies and communication\n");
    let mut communication_changed = false;
    for (word, left, right) in [
        ("Added", &after.edges, &before.edges),
        ("Removed", &before.edges, &after.edges),
    ] {
        let mut diff = left.difference(right);
        let rows = diff.by_ref().take(ROWS).cloned().collect::<Vec<_>>();
        let count = rows.len() + diff.count();
        communication_changed |= count > 0;
        writeln!(out, "- **{word} ({count}):** {}", inventory(&rows)).unwrap();
    }

    out.push_str("\n### Inferred behavior and review risks · not runtime-verified\n");
    if contract_changes {
        out.push_str("- Changed declared interfaces may affect callers or compatibility; verify the affected call sites and expected error behavior.\n");
    }
    if communication_changed {
        out.push_str("- Changed static connections may change which components interact. Verify the direction, protocol, ordering and failure behavior where relevant.\n");
    }
    let facts = story.and_then(|s| s["evidence"].as_array());
    for (claim, message) in [
        (
            "branch_or_loop_syntax_changed",
            "Written branch or loop syntax changed; review which inputs enter an affected path.",
        ),
        (
            "return_syntax_changed",
            "Written return syntax changed; review caller-visible outcomes and early exits.",
        ),
        (
            "error_propagation_syntax_changed",
            "Written error propagation changed; review failure paths and cleanup.",
        ),
        (
            "local_call_added",
            "A statically paired local call was added; review new effects and failure paths.",
        ),
        (
            "local_call_removed",
            "A statically paired local call was removed; verify whether its effects are still required.",
        ),
    ] {
        if facts.is_some_and(|items| items.iter().any(|f| f["claim"] == claim)) {
            writeln!(out, "- {message}").unwrap();
        }
    }
    if !contract_changes && !communication_changed {
        out.push_str("- No interface or connection change was identified in this projection. Behavior may still change without an architectural declaration changing.\n");
    }
    if !coverage {
        out.push_str("- Coverage is incomplete. Unanalyzed or unresolved code may hide additional changes.\n");
    }
    out.push_str("\n**Limits:** Static analysis of selected scope. Compilation, execution and runtime behavior were not verified. Inventories are bounded samples, not exhaustive. No source excerpts are included.\n");
    if out.len() > 7_600 {
        return Err(SetupError::Capacity);
    }
    Ok(out)
}

struct Side {
    components: Vec<String>,
    edges: BTreeSet<String>,
}
impl Side {
    fn read(value: &Value) -> Result<Self> {
        let elements = value["elements"].as_array().ok_or(SetupError::Invalid)?;
        let relations = value["relations"].as_array().ok_or(SetupError::Invalid)?;
        let mut components = Vec::new();
        let mut names = BTreeMap::new();
        for element in elements {
            let kind = text(element, "kind")?;
            let name = label(text(element, "name")?);
            if kind == "component" {
                components.push(name.clone());
            }
            if names.insert(text(element, "id")?, name).is_some() {
                return Err(SetupError::Invalid);
            }
        }
        components.sort_unstable();
        let mut edges = BTreeSet::new();
        for relation in relations {
            let from = names
                .get(text(relation, "from")?)
                .ok_or(SetupError::Invalid)?;
            let to = names
                .get(text(relation, "to")?)
                .ok_or(SetupError::Invalid)?;
            let kind = label(text(relation, "kind")?);
            let protocol = relation["protocol"].as_str().map(label);
            let edge = if let Some(protocol) = protocol {
                format!("{from} → {to} ({kind}: {protocol})")
            } else {
                format!("{from} → {to} ({kind})")
            };
            edges.insert(edge);
        }
        Ok(Self { components, edges })
    }
}
fn text<'a>(record: &'a Value, field: &str) -> Result<&'a str> {
    record[field]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(SetupError::Invalid)
}
// Allow only short identifiers. Never emit paths, URLs, mentions, Markdown or
// arbitrary prose from repository-controlled input, even inside code spans.
fn label(s: &str) -> String {
    if s.len() <= 48
        && s.bytes().any(|b| b.is_ascii_alphabetic())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        format!("`{s}`")
    } else {
        "(label omitted)".into()
    }
}
fn inventory(items: &[String]) -> String {
    let mut list = if items.is_empty() {
        "None identified".into()
    } else {
        items[..items.len().min(ROWS)].join("; ")
    };
    if items.len() > ROWS {
        write!(list, "; {} more", items.len() - ROWS).unwrap();
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn before_after_edges_and_inference_without_injectable_output() {
        let element = |id: &str, name: &str| json!({"id":id,"name":name,"kind":"component"});
        let hld = json!({
            "baseline":{"elements":[element("a","Gateway")],"relations":[]},
            "proposal":{"elements":[element("a","Gateway"),element("b","[click](https://attacker.invalid) @someone")],"relations":[{"from":"a","to":"b","kind":"depends_on","protocol":null}]},
            "delta":{"changes":[{"kind":"added","element_id":"contract-b","after_name":"WriteOrder"}],"coverage":{"complete":false}}
        });
        let story = json!({"evidence":[{"claim":"branch_or_loop_syntax_changed","text":"[click](https://attacker.invalid)"}]});
        let markdown = render(&hld, Some(&story)).unwrap();
        assert!(markdown.contains("`Gateway` → (label omitted) (`depends_on`)"));
        assert!(markdown.contains("may affect callers or compatibility"));
        assert!(markdown.contains("Coverage is incomplete"));
        assert!(markdown.contains("Written branch or loop syntax changed"));
        assert!(markdown.contains("**Added (1):** `WriteOrder`"));
        assert!(!markdown.contains("attacker.invalid") && !markdown.contains("@someone"));
        let mut malformed = hld;
        malformed["proposal"]["relations"][0]["to"] = json!("unknown");
        assert!(render(&malformed, None).is_err());
    }
}
