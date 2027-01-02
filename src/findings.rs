//! Canonical v1: scoped Rust syntax observations, not compiler bindings or runtime effects.
//! Evidence inherits the report's repository and the commit pinned for its side.
use crate::{Review, ReviewId, ReviewRequest, SideCoverage, SnapshotId, parser::SourceSpan};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

mod rust_delta;

const VERSION: &str = "csb-findings-v1";
const PROFILE: &str = "rust-written-deltas-and-qualified-local-calls-v2";
const MAX_FINDINGS: usize = 3000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Classification {
    Verified,
    Inferred,
    Unknown,
}

impl Classification {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "VERIFIED",
            Self::Inferred => "INFERRED",
            Self::Unknown => "UNKNOWN",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct Evidence {
    pub side: &'static str,
    pub commit: String,
    pub path: String,
    pub blob: String,
    /// One-based lines and byte columns, end exclusive. Design-only line spans use zero columns.
    pub range: [usize; 4],
    pub symbol: String,
    pub producer: &'static str,
}

impl Evidence {
    fn valid(&self, expected: &str) -> bool {
        let [line, column, end, last] = self.range;
        self.commit == expected
            && self.blob.len() == expected.len()
            && self.blob.bytes().all(|b| b.is_ascii_hexdigit())
            && self.blob.bytes().any(|b| b != b'0')
            && !self.path.contains('\\')
            && !crate::sensitive_path(&self.path)
            && self
                .path
                .split('/')
                .all(|part| !matches!(part, "" | "." | ".." | ".git"))
            && !self.symbol.is_empty()
            && !self.producer.is_empty()
            && line > 0
            && if self.producer == crate::parser::RUST_PARSER_VERSION {
                column > 0 && last > 0 && (line, column) < (end, last)
            } else {
                column == 0 && last == 0 && end >= line
            }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Finding {
    pub id: String,
    pub classification: Classification,
    pub claim: &'static str,
    pub evidence: Vec<Evidence>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CanonicalReport {
    version: &'static str,
    profile: &'static str,
    rule: &'static str,
    parser: &'static str,
    assumptions: &'static str,
    unsupported_capabilities: &'static [&'static str],
    input_id: String,
    repository: crate::RepositoryId,
    comparison_mode: &'static str,
    selected_baseline: String,
    effective_baseline: String,
    proposal: String,
    before: SideCoverage,
    after: SideCoverage,
    outcome: &'static str,
    truncated: bool,
    findings: Vec<Finding>,
    design_coverage: BTreeMap<&'static str, ProfileCoverage>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct ProfileCoverage {
    pub complete: bool,
    pub indexed: usize,
    pub failed: usize,
    pub deferred: usize,
    pub unsupported: usize,
}

impl CanonicalReport {
    pub fn repository(&self) -> &crate::RepositoryId {
        &self.repository
    }
    pub fn comparison_id(&self) -> &str {
        &self.input_id
    }
    pub fn rule_version(&self) -> &'static str {
        self.rule
    }
    pub fn assumptions(&self) -> &'static str {
        self.assumptions
    }
    pub fn comparison_mode(&self) -> &'static str {
        self.comparison_mode
    }
    pub fn selected_baseline(&self) -> &str {
        &self.selected_baseline
    }
    pub fn effective_baseline(&self) -> &str {
        &self.effective_baseline
    }
    pub fn proposal(&self) -> &str {
        &self.proposal
    }
    pub fn unsupported_capabilities(&self) -> &[&'static str] {
        self.unsupported_capabilities
    }
    pub fn truncated(&self) -> bool {
        self.truncated
    }
    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }
    pub fn outcome(&self) -> &'static str {
        self.outcome
    }
    pub fn before(&self) -> &SideCoverage {
        &self.before
    }
    pub fn after(&self) -> &SideCoverage {
        &self.after
    }
    pub(crate) fn design_coverage(&self) -> &BTreeMap<&'static str, ProfileCoverage> {
        &self.design_coverage
    }

    fn add(
        &mut self,
        claim: &'static str,
        classification: Classification,
        key: &str,
        mut evidence: Vec<Evidence>,
    ) {
        if self.findings.len() >= MAX_FINDINGS {
            self.truncated = true;
            return;
        }
        evidence.sort();
        evidence.dedup();
        let valid = !evidence.is_empty()
            && evidence.iter().all(|e| match e.side {
                "before" => e.valid(&self.effective_baseline),
                "after" => e.valid(&self.proposal),
                _ => false,
            });
        let (claim, classification) = if !valid && classification != Classification::Unknown {
            ("insufficient_evidence", Classification::Unknown)
        } else {
            (claim, classification)
        };
        if !valid {
            evidence.clear();
        }
        let mut identity = Vec::new();
        for part in [VERSION, &self.input_id, claim, key] {
            put(&mut identity, part);
        }
        self.findings.push(Finding {
            id: digest(&identity),
            classification,
            claim,
            evidence,
        });
    }

    fn finish(&mut self) {
        self.findings
            .sort_by(|a, b| a.id.cmp(&b.id).then_with(|| a.evidence.cmp(&b.evidence)));
        self.findings.dedup_by(|a, b| a.id == b.id);
        let sides = [&self.before, &self.after];
        let failed = sides
            .iter()
            .any(|s| s.files.failed + s.parse_failed + s.parse_recovered > 0)
            || self.design_coverage.values().any(|s| s.failed > 0);
        let indexed = sides
            .iter()
            .any(|s| s.files.indexed > s.parse_failed + s.parse_recovered);
        let limited = self.truncated
            || sides
                .iter()
                .any(|s| !s.complete() || s.lexical_only + s.unresolved_calls > 0)
            || self
                .design_coverage
                .values()
                .any(|s| !s.complete || s.unsupported + s.deferred > 0)
            || self
                .findings
                .iter()
                .any(|f| f.classification == Classification::Unknown);
        self.outcome = if failed && !indexed {
            "FAILED"
        } else if failed {
            "PARTIAL_FAILURE"
        } else if !indexed && sides.iter().any(|s| s.files.unsupported > 0) {
            "UNSUPPORTED"
        } else if limited {
            "LIMITED"
        } else if self.findings.is_empty() {
            "SUCCESS_NO_FINDINGS"
        } else {
            "SUCCESS_WITH_FINDINGS"
        };
    }

    /// v1 wire identity: UTF-8 strings and sequences prefixed by u64 big-endian
    /// lengths; counts and flags are u64 big-endian. JSON is a projection, not the hash input.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for value in [
            self.version,
            self.profile,
            self.rule,
            self.parser,
            self.assumptions,
            &self.input_id,
            self.comparison_mode,
            &self.selected_baseline,
            &self.effective_baseline,
            &self.proposal,
            self.outcome,
        ] {
            put(&mut out, value);
        }
        let repo = &self.repository;
        for part in [
            repo.security_domain().as_str(),
            repo.provider(),
            repo.owner(),
            repo.name(),
        ] {
            put(&mut out, part);
        }
        count(&mut out, self.unsupported_capabilities.len());
        for capability in self.unsupported_capabilities {
            put(&mut out, capability);
        }
        for side in [&self.before, &self.after] {
            let f = &side.files;
            for n in [
                side.tree_entries,
                f.indexed,
                f.excluded,
                f.unsupported,
                f.failed,
                f.deferred,
                f.enumeration_complete as usize,
                side.lexical_only,
                side.parse_recovered,
                side.parse_failed,
                side.unresolved_calls,
                side.edges_truncated as usize,
                side.issues.len(),
            ] {
                count(&mut out, n);
            }
            for (path, issue) in &side.issues {
                put(&mut out, path);
                put(&mut out, issue);
            }
        }
        count(&mut out, self.truncated as usize);
        count(&mut out, self.findings.len());
        for finding in &self.findings {
            for value in [&*finding.id, finding.classification.as_str(), finding.claim] {
                put(&mut out, value);
            }
            count(&mut out, finding.evidence.len());
            for e in &finding.evidence {
                for value in [e.side, &e.commit, &e.path, &e.blob, &e.symbol, e.producer] {
                    put(&mut out, value);
                }
                for n in e.range {
                    count(&mut out, n);
                }
            }
        }
        count(&mut out, self.design_coverage.len());
        for (profile, c) in &self.design_coverage {
            put(&mut out, profile);
            for n in [
                c.complete as usize,
                c.indexed,
                c.failed,
                c.deferred,
                c.unsupported,
            ] {
                count(&mut out, n);
            }
        }
        out
    }

    pub fn sha256(&self) -> String {
        digest(&self.canonical_bytes())
    }
    pub(crate) fn matches(&self, result: &crate::AnalysisResult) -> bool {
        self.input_id == result.review_id.as_str()
            && self.repository == result.scope().primary_repository
            && self.selected_baseline == result.selected_baseline.as_str()
            && self.effective_baseline == result.baseline.as_str()
            && self.proposal == result.proposal.as_str()
            && self.comparison_mode == result.comparison.as_str()
    }
}

#[cfg(feature = "server")]
impl CanonicalReport {
    pub(crate) fn profile(&mut self, name: &'static str, coverage: ProfileCoverage) {
        self.design_coverage.insert(name, coverage);
    }

    // Design deltas are evidence-linked advisories, never promoted to verified
    // semantics by the existence of an authorized source selector.
    pub(crate) fn advisory(
        &mut self,
        key: &str,
        claim: &'static str,
        paired: bool,
        evidence: Vec<Evidence>,
    ) {
        let class = if paired
            && evidence.iter().any(|e| e.side == "before")
            && evidence.iter().any(|e| e.side == "after")
        {
            Classification::Inferred
        } else {
            Classification::Unknown
        };
        self.add(claim, class, key, evidence);
    }

    pub(crate) fn finalize_design(&mut self) {
        self.finish();
    }
}

fn count(out: &mut Vec<u8>, value: usize) {
    out.extend_from_slice(&(value as u64).to_be_bytes());
}
fn put(out: &mut Vec<u8>, value: &str) {
    count(out, value.len());
    out.extend_from_slice(value.as_bytes());
}
pub(crate) fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(crate) fn analyze(
    request: &ReviewRequest,
    id: &ReviewId,
    selected: &SnapshotId,
    review: &Review,
    cancellation: &crate::Cancellation,
) -> Result<CanonicalReport, String> {
    let repo = &request.scope.primary_repository;
    let graph = &review.architecture;
    let mut report = CanonicalReport {
        version: VERSION,
        profile: PROFILE,
        rule: crate::core::REVIEW_RULE_VERSION,
        parser: crate::parser::RUST_PARSER_VERSION,
        assumptions: "Written Rust syntax only, using a trusted operator-managed syntax cache. The local resolver accepts explicit self:: calls to unique non-generic free functions in the same indexed file, through supported inline modules. It abstains at attributes, module imports, macros, duplicate or excessive siblings, external modules and type-dependent dispatch. Textual edits may include formatting. Visibility syntax is not effective public reachability. No runtime, correctness or equivalence claim.",
        unsupported_capabilities: &[
            "compiler_binding",
            "cfg_evaluation",
            "macro_expansion",
            "generic_or_dynamic_dispatch",
            "external_module_resolution",
            "runtime_effects",
            "dependency_execution",
            "non_rust_semantics",
        ],
        input_id: id.as_str().into(),
        repository: repo.clone(),
        comparison_mode: request.comparison.as_str(),
        selected_baseline: selected.as_str().into(),
        effective_baseline: review.base.clone(),
        proposal: review.head.clone(),
        before: graph.before_coverage.clone(),
        after: graph.after_coverage.clone(),
        outcome: "FAILED",
        truncated: false,
        findings: Vec::new(),
        design_coverage: BTreeMap::new(),
    };
    rust_delta::compare(&mut report, review, cancellation)?;
    let mut candidates = BTreeMap::<_, [Option<Vec<Evidence>>; 2]>::new();
    let mut lost_candidates = false;
    for (side, commit, nodes, references, coverage) in [
        (
            "before",
            &review.base,
            &graph.before,
            &graph.before_references,
            &graph.before_coverage,
        ),
        (
            "after",
            &review.head,
            &graph.after,
            &graph.after_references,
            &graph.after_coverage,
        ),
    ] {
        let mut targets = BTreeMap::new();
        let mut sources = BTreeMap::new();
        for node in nodes {
            cancellation.checkpoint()?;
            if coverage.issues.contains_key(&node.path) {
                continue;
            }
            sources.insert(node.path.as_str(), node);
            for symbol in &node.symbols {
                targets.insert(symbol.stable_key.as_str(), (node, symbol));
            }
        }
        for reference in references {
            cancellation.checkpoint()?;
            let (Some(span), Some(node)) =
                (&reference.span, sources.get(reference.source_path.as_str()))
            else {
                continue;
            };
            let mut evidence = vec![syntax(side, commit, node, &reference.name, span)];
            if let [candidate] = reference.candidates.as_slice() {
                if let Some((target, symbol)) = targets.get(candidate.as_str()) {
                    evidence.push(syntax(
                        side,
                        commit,
                        target,
                        &symbol.stable_key,
                        &symbol.span,
                    ));
                }
            }
            let (claim, class) = if evidence.len() == 2 {
                ("name_only_candidate", Classification::Inferred)
            } else if reference.candidates.len() > 1 {
                ("ambiguous_target", Classification::Unknown)
            } else {
                ("unresolved_target", Classification::Unknown)
            };
            // One representative per source path, name and classification, with
            // both pins when available. Do not count repeated lexical matches.
            let key = (node.path.as_str(), reference.name.as_str(), claim, class);
            if let Some(both) = candidates.get_mut(&key) {
                both[usize::from(side == "after")].get_or_insert(evidence);
            } else if candidates.len() < MAX_FINDINGS {
                let mut both = [None, None];
                both[usize::from(side == "after")] = Some(evidence);
                candidates.insert(key, both);
            } else {
                lost_candidates = true;
            }
        }
    }
    for ((path, name, claim, class), evidence) in candidates {
        cancellation.checkpoint()?;
        report.add(
            claim,
            class,
            &format!("{path}:{name}"),
            evidence.into_iter().flatten().flatten().collect(),
        );
        if report.truncated {
            break;
        }
    }
    report.truncated |= lost_candidates;
    report.finish();
    Ok(report)
}

fn syntax(
    side: &'static str,
    commit: &str,
    node: &crate::architecture::FileNode,
    symbol: &str,
    span: &SourceSpan,
) -> Evidence {
    Evidence {
        side,
        commit: commit.into(),
        path: node.path.clone(),
        blob: node.oid.clone(),
        range: [
            span.start_line,
            span.start_column,
            span.end_line,
            span.end_column,
        ],
        symbol: symbol.into(),
        producer: crate::parser::RUST_PARSER_VERSION,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evidence_needs_pinned_blob_relative_path_symbol_producer_and_nonempty_range() {
        let commit = "a".repeat(40);
        let valid = Evidence {
            side: "before",
            commit: commit.clone(),
            path: "src/lib.rs".into(),
            blob: "b".repeat(40),
            range: [1, 1, 1, 10],
            symbol: "src/lib.rs::function_item:f:0:0".into(),
            producer: crate::parser::RUST_PARSER_VERSION,
        };
        assert!(valid.valid(&commit));
        assert!(!valid.valid(&"c".repeat(40)));
        for invalid in [
            Evidence {
                blob: "0".repeat(40),
                ..valid.clone()
            },
            Evidence {
                path: "../outside.rs".into(),
                ..valid.clone()
            },
            Evidence {
                symbol: String::new(),
                ..valid.clone()
            },
            Evidence {
                producer: "",
                ..valid.clone()
            },
            Evidence {
                range: [1, 1, 1, 1],
                ..valid.clone()
            },
            Evidence {
                range: [2, 1, 1, 5],
                ..valid
            },
        ] {
            assert!(!invalid.valid(&commit));
        }
    }
}
