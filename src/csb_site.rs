//! Deterministic local review site. The site is self-contained so it renders
//! from `file://` as well as through `csb serve`; every emitted artifact is
//! listed in a content-addressed manifest that `csb verify` rechecks.

use crate::analysis::FileReview;
use crate::core::{AnalysisResult, Coverage};
use crate::review_overview::Story;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

mod manifest;
pub(crate) use manifest::Inventory;
pub use manifest::{ManifestEntry, SiteManifest, verify};

#[derive(Clone, Debug)]
pub struct DesignArtifacts {
    pub markdown: String,
    pub json: Value,
    pub report: DesignReport,
}

/// Plain, bounded design presentation data. No design types cross into the
/// always-compiled site and report modules.
#[derive(Clone, Debug, Default)]
pub struct DesignReport {
    pub authority: String,
    pub hld_status: String,
    pub lld_status: String,
    pub hld_rows: Vec<DesignRow>,
    pub hld_questions: Vec<String>,
    pub hld_gaps: Vec<String>,
    pub hld_mermaid: String,
    pub lld_rows: Vec<DesignRow>,
    pub lld_gaps: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct DesignRow {
    pub kind: String,
    pub before: String,
    pub after: String,
    pub detail: String,
}

pub const SITE_SCHEMA: &str = "csb-local-review-v1";
pub const MANIFEST_SCHEMA: &str = "csb-local-manifest-v1";

pub fn sha256(bytes: &[u8]) -> String {
    crate::findings::digest(bytes)
}

pub fn check_output(directory: &Path) -> Result<(), String> {
    if directory.is_symlink() {
        return Err("Refusing a linked output directory".into());
    }
    if directory.exists()
        && (!directory.is_dir()
            || fs::read_dir(directory)
                .map_err(|error| format!("Cannot inspect output: {error}"))?
                .next()
                .is_some())
    {
        return Err(format!(
            "{} already exists and is not empty. Choose a new --out-dir.",
            directory.display()
        ));
    }
    Ok(())
}

pub fn emit(
    directory: &Path,
    result: &AnalysisResult,
    grants: &[crate::Grant],
) -> Result<(SiteManifest, String), String> {
    emit_with_design(directory, result, grants, None)
}

pub fn emit_with_design(
    directory: &Path,
    result: &AnalysisResult,
    grants: &[crate::Grant],
    design: Option<&DesignArtifacts>,
) -> Result<(SiteManifest, String), String> {
    result
        .authorize_site(grants)
        .map_err(|error| format!("export refused: {error}"))?;
    // The local site contains full source. It is never a delivery path for
    // hosted or credential-scoped artifacts, even with a matching review ID.
    if result.scope().primary_repository.provider() != "local-git" {
        return Err("Local site export requires a local comparison".into());
    }
    for file in &result.review.files {
        for action in [crate::Action::Source, crate::Action::Export] {
            result.authorize(action, grants, Some(&file.path))?;
        }
    }
    if !result.canonical.matches(result) {
        return Err("Canonical input does not match the local comparison".into());
    }
    check_output(directory)?;
    fs::create_dir_all(directory)
        .and_then(|()| fs::create_dir(directory.join("sources")))
        .map_err(|error| format!("Cannot create review directory: {error}"))?;
    let review = &result.review;
    let story = Story::new(review, &result.canonical);
    let summary = restricted_summary(result, &story);
    let mut writer = manifest::Writer::new(directory);
    writer.add(
        "index.html",
        crate::report::html_document(review, Some(&story), true, false, design.map(|d| &d.report))
            .as_bytes(),
    )?;
    writer.add(
        "review.md",
        crate::report::markdown_document(review, Some(&story), false).as_bytes(),
    )?;
    writer.add("summary.md", summary.as_bytes())?;
    writer.add(
        "canonical.json",
        &serde_json::to_vec(&result.canonical).map_err(|_| "Cannot encode canonical findings")?,
    )?;
    let paths = source_paths(review.files.iter().map(|file| file.path.as_str()));
    writer.add("review.json", &encode(&review_json(result, &paths))?)?;
    for (file, name) in review.files.iter().zip(paths) {
        writer.add(&format!("sources/{name}"), &encode(&source_json(file))?)?;
    }
    let mut index = index_json(result, &story.digest);
    if let Some(design) = design {
        writer.add("design.md", design.markdown.as_bytes())?;
        writer.add("artifact.json", &encode(&design.json)?)?;
        index["routes"]["design"] = json!("design.md");
        index["routes"]["artifact"] = json!("artifact.json");
    }
    let index = encode(&index)?;
    writer.add("index.json", &index)?;
    Ok((writer.finish(result, sha256(&index))?, summary))
}

pub fn incomplete(result: &AnalysisResult) -> bool {
    let coverage = &result.coverage;
    !coverage.enumeration_complete
        || coverage.unsupported > 0
        || coverage.failed > 0
        || coverage.deferred > 0
        || !result.review.warnings.is_empty()
        || matches!(result.canonical.outcome(), "FAILED" | "PARTIAL_FAILURE")
        || result
            .review
            .context
            .iter()
            .any(|source| !source.notes.is_empty())
        || result
            .review
            .files
            .iter()
            .any(|file| !file.notes.is_empty())
        || result.canonical.truncated()
}

pub fn verdict(result: &AnalysisResult) -> (&'static str, &'static str) {
    let review = &result.review;
    if incomplete(result) {
        ("incomplete", "Analysis incomplete · Review required")
    } else if review.flow_edits() == 0 && review.impacts.is_empty() {
        (
            "no_change_detected",
            "No edited flow landmarks or impact candidates detected",
        )
    } else {
        (
            "change_detected",
            "Written flow or impact candidates changed · Review required",
        )
    }
}

pub fn coverage_line(result: &AnalysisResult) -> String {
    let coverage = &result.coverage;
    let mut parts = vec![format!("{} files analyzed", coverage.indexed)];
    for (count, label) in [
        (coverage.unsupported, "unsupported"),
        (coverage.excluded, "excluded"),
        (coverage.failed, "failed"),
        (coverage.deferred, "deferred"),
    ] {
        if count > 0 {
            parts.push(format!("{count} {label}"));
        }
    }
    if !coverage.enumeration_complete {
        parts.push("enumeration incomplete".into());
    }
    format!("csb: {}", parts.join(" · "))
}

pub fn summary_markdown(result: &AnalysisResult) -> String {
    restricted_summary(result, &Story::new(&result.review, &result.canonical))
}

fn restricted_summary(result: &AnalysisResult, story: &Story<'_>) -> String {
    // A CI comment may be more visible than the source-rich local site.
    let limit = if incomplete(result) {
        "Coverage is incomplete; treat missing evidence as unknown."
    } else {
        "Static observations only; inspect the report for coverage limits."
    };
    format!(
        "## CodeShouldBehave Review\n\n{}\n\n**Baseline:** `{}` → **Proposal:** `{}` ({})\n\n\
         Selected baseline: `{}`\n\n**Coverage:** {} · {}\n\n_{limit}_\n",
        story.check_summary(),
        result.baseline.as_str(),
        result.proposal.as_str(),
        result.comparison.as_str(),
        result.selected_baseline.as_str(),
        coverage_line(result).trim_start_matches("csb: "),
        result.canonical.outcome()
    )
}

fn index_json(result: &AnalysisResult, digest: &str) -> Value {
    let review = &result.review;
    let (kind, label) = verdict(result);
    json!({
        "schema": SITE_SCHEMA,
        "generated_by": {"name": "csb", "version": env!("CARGO_PKG_VERSION")},
        "canonical_sha256": digest,
        "comparison_mode": result.comparison.as_str(),
        "title": review.title,
        "analysis_review_id": result.review_id.as_str(),
        "baseline": result.baseline.as_str(),
        "selected_baseline": result.selected_baseline.as_str(),
        "proposal": result.proposal.as_str(),
        "scope_version": result.scope_version.as_str(),
        "coverage": coverage_json(&result.coverage),
        "verdict": {"kind": kind, "label": label},
        "incomplete": incomplete(result),
        "counts": {
            "files": review.files.len(),
            "flow_edits": review.flow_edits(),
            "impacts": review.impacts.len(),
            "warnings": review.warnings.len(),
        },
        "files": review.files.iter().map(|file| json!({
            "path": file.path,
            "status": file.status,
            "additions": file.additions,
            "deletions": file.deletions,
        })).collect::<Vec<_>>(),
        "routes": {"report":"index.html", "markdown":"review.md", "summary":"summary.md",
                   "review":"review.json", "manifest":"manifest.json", "canonical":"canonical.json"},
    })
}

fn review_json(result: &AnalysisResult, source_paths: &[String]) -> Value {
    let review = &result.review;
    let architecture = &review.architecture;
    json!({
        "schema": SITE_SCHEMA,
        "artifact_version": "csb-local-artifact-v1",
        "analysis_review_id": result.review_id.as_str(),
        "title": review.title,
        "baseline": result.baseline.as_str(),
        "selected_baseline": result.selected_baseline.as_str(),
        "proposal": result.proposal.as_str(),
        "scope_version": result.scope_version.as_str(),
        "coverage": coverage_json(&result.coverage),
        "files": review.files.iter().zip(source_paths).map(|(file, source)| json!({
            "path": file.path,
            "status": file.status,
            "additions": file.additions,
            "deletions": file.deletions,
            "removed_landmarks": file.removed,
            "added_landmarks": file.added,
            "notes": file.notes,
            "evidence": format!("sources/{source}"),
        })).collect::<Vec<_>>(),
        "architecture": {
            "before": architecture.before.iter().map(file_node_json).collect::<Vec<_>>(),
            "after": architecture.after.iter().map(file_node_json).collect::<Vec<_>>(),
            "edges": architecture.edges.iter().map(|(from, to, name, status)| json!({
                "from": from, "to": to, "name": name, "status": status,
            })).collect::<Vec<_>>(),
            "notes": architecture.notes,
            "excluded": architecture.excluded,
            "unsupported": architecture.unsupported,
            "failed": architecture.failed,
            "deferred": architecture.deferred,
            "enumeration_complete": architecture.enumeration_complete,
        },
        "impacts": review.impacts.iter().map(|impact| json!({
            "from": impact.from, "to": impact.to, "reason": impact.reason, "change": impact.change,
        })).collect::<Vec<_>>(),
        "warnings": review.warnings,
    })
}

fn file_node_json(node: &crate::architecture::FileNode) -> Value {
    json!({
        "path": node.path,
        "oid": node.oid,
        "definitions": node.definitions,
        "calls": node.calls,
    })
}

fn source_json(file: &FileReview) -> Value {
    json!({
        "path": file.path,
        "status": file.status,
        "patch": file.patch,
        "additions": file.additions,
        "deletions": file.deletions,
        "notes": file.notes,
        "removed_landmarks": file.removed,
        "added_landmarks": file.added,
        "before": flow_json(&file.before),
        "after": flow_json(&file.after),
    })
}

fn flow_json(flow: &crate::analysis::Flow) -> Value {
    json!({
        "source": flow.source,
        "nodes": flow.nodes.iter().map(|node| json!({
            "kind": node.kind, "label": node.label, "line": node.line,
        })).collect::<Vec<_>>(),
        "definitions": flow.definitions,
        "calls": flow.calls,
        "imports": flow.imports,
        "supported": flow.supported,
        "truncated": flow.truncated,
    })
}

fn coverage_json(coverage: &Coverage) -> Value {
    json!({
        "indexed": coverage.indexed,
        "unsupported": coverage.unsupported,
        "excluded": coverage.excluded,
        "failed": coverage.failed,
        "deferred": coverage.deferred,
        "enumeration_complete": coverage.enumeration_complete,
    })
}

fn source_paths<'a>(paths: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    paths
        .map(|path| {
            let mut digest = sha256(path.as_bytes());
            if let Some(count) = seen.get_mut(&digest) {
                *count += 1;
                digest.push_str(&format!("-{count}"));
            } else {
                seen.insert(digest.clone(), 0);
            }
            format!("{digest}.json")
        })
        .collect()
}

fn encode(value: &Value) -> Result<Vec<u8>, String> {
    serde_json::to_vec(value).map_err(|_| "Cannot encode review value".into())
}
