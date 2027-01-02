use crate::{
    architecture::Architecture,
    findings::{Evidence, Finding},
    parser::SyntaxSymbol,
};
use std::collections::BTreeMap;

pub(super) struct Observation<'a> {
    pub finding: &'a Finding,
    pub pin: Option<&'a Evidence>,
    pub kind: &'a str,
    pub name: &'a str,
    pub scope: &'a str,
}

impl Observation<'_> {
    pub fn title(&self) -> &'static str {
        title(self.finding.claim, self.kind)
    }

    pub fn unbound(&self) -> bool {
        matches!(
            self.finding.claim,
            "name_only_candidate"
                | "ambiguous_target"
                | "unresolved_target"
                | "qualified_target_unknown"
        )
    }
}

// Only index requested keys. A large changed file should not require a full
// symbol scan per finding. Both the pinned blob and source range must agree.
pub(super) fn observations<'a>(
    graph: &'a Architecture,
    findings: &'a [Finding],
) -> Vec<Observation<'a>> {
    let mut items = Vec::with_capacity(findings.len());
    let mut wanted = BTreeMap::<_, Vec<usize>>::new();
    for finding in findings {
        let pin = locate(finding);
        let mut name = "";
        if let Some(e) = pin {
            if e.symbol
                .strip_prefix(e.path.as_str())
                .is_some_and(|key| key.starts_with(':'))
            {
                wanted
                    .entry((e.side, e.path.as_str(), e.blob.as_str(), e.symbol.as_str()))
                    .or_default()
                    .push(items.len());
            } else {
                name = &e.symbol;
            }
        }
        items.push(Observation {
            finding,
            pin,
            name,
            kind: "",
            scope: "",
        });
    }
    for (side, nodes) in [("before", &graph.before), ("after", &graph.after)] {
        if wanted.is_empty() {
            break;
        }
        for node in nodes {
            for symbol in &node.symbols {
                for key in [&symbol.stable_key, &symbol.correspondence_key] {
                    let Some(indices) =
                        wanted.get(&(side, node.path.as_str(), node.oid.as_str(), key.as_str()))
                    else {
                        continue;
                    };
                    for &index in indices {
                        let item = &mut items[index];
                        if !item.pin.is_some_and(|e| matches_symbol(e, symbol)) {
                            continue;
                        }
                        // Ambiguous correspondence is never a basis for a named interpretation.
                        if !item.kind.is_empty() {
                            item.kind = "ambiguous";
                            item.name = "";
                            item.scope = "";
                            continue;
                        }
                        item.name = &symbol.name;
                        item.kind = &symbol.kind;
                        item.scope = symbol
                            .correspondence_key
                            .strip_prefix(node.path.as_str())
                            .and_then(|key| key.strip_prefix(':'))
                            .and_then(|key| key.strip_suffix(symbol.name.as_str()))
                            .and_then(|key| key.strip_suffix(':'))
                            .and_then(|key| key.strip_suffix(symbol.kind.as_str()))
                            .and_then(|key| key.strip_suffix(':'))
                            .unwrap_or("");
                    }
                }
            }
        }
    }
    items.sort_unstable_by_key(|item| {
        (
            item.pin.map(|e| (e.path.as_str(), e.range)),
            item.finding.id.as_str(),
        )
    });
    items
}

fn locate(f: &Finding) -> Option<&Evidence> {
    let evidence = |predicate: fn(&Evidence) -> bool| {
        f.evidence
            .iter()
            .filter(|e| predicate(e))
            .max_by_key(|e| e.side == "after")
    };
    match f.claim {
        "local_call_added"
        | "local_call_removed"
        | "local_call_retained"
        | "local_call_observed"
        | "qualified_target_unknown"
        | "responsibility_extraction_candidate" => evidence(|e| e.symbol.starts_with("self::")),
        "name_only_candidate" | "ambiguous_target" | "unresolved_target" => {
            evidence(|e| !e.symbol.contains(':'))
        }
        _ => None,
    }
    .or_else(|| f.evidence.iter().find(|e| e.side == "after"))
    .or_else(|| f.evidence.first())
}

fn matches_symbol(e: &Evidence, s: &SyntaxSymbol) -> bool {
    let [line, column, end, last] = e.range;
    if e.symbol == s.stable_key {
        return (line, column, end, last)
            == (
                s.span.start_line,
                s.span.start_column,
                s.span.end_line,
                s.span.end_column,
            );
    }
    e.symbol == s.correspondence_key
        && (s.span.start_line, s.span.start_column) <= (line, column)
        && (end, last) <= (s.span.end_line, s.span.end_column)
}

pub(super) fn link_label(fact: &Finding) -> &'static str {
    match fact.claim {
        "proposal_declaration_presence" => "Proposal declaration",
        "name_only_candidate"
        | "ambiguous_target"
        | "unresolved_target"
        | "qualified_target_unknown" => {
            if fact.evidence.first().is_some_and(|p| p.side == "before") {
                "Baseline call"
            } else {
                "Proposal call"
            }
        }
        _ => title(fact.claim, ""),
    }
}

pub(super) fn title(claim: &str, kind: &str) -> &'static str {
    match (claim, kind) {
        ("declaration_added", "trait_item") => "Written trait added",
        ("proposal_declaration_presence", "trait_item") => {
            "Trait observed in proposal; baseline counterpart not established"
        }
        ("declaration_added", "mod_item") => "Written module declaration added",
        ("declaration_removed", "mod_item") => "Written module declaration removed",
        ("declaration_added", "use_declaration") => "Written import added",
        ("declaration_removed", "use_declaration") => "Written import removed",
        ("proposal_declaration_presence", "impl_item") => {
            "Written implementation observed in proposal; baseline counterpart not established"
        }
        ("abstraction_introduction_candidate", _) => "Possible introduction of an abstraction",
        ("responsibility_extraction_candidate", _) => {
            "Call into a new inline module suggests possible responsibility extraction"
        }
        ("public_interface_expansion_candidate", _) => {
            "New pub syntax; possible interface expansion"
        }
        ("declaration_added", _) => "Written declaration added",
        ("declaration_removed", _) => "Written declaration removed",
        ("declaration_modified", _) => "Written declaration modified",
        ("module_modified", _) => "Written module changed",
        ("signature_changed", _) => "Written function or method signature changed",
        ("visibility_changed", _) => "Written visibility changed",
        ("proposal_declaration_presence", _) => {
            "Declaration observed in proposal; baseline counterpart not established"
        }
        ("declaration_counterpart_unknown", _) => {
            "Baseline declaration observed; proposal counterpart not established"
        }
        ("ambiguous_declaration", _) => "Declaration correspondence is ambiguous",
        ("local_call_added", _) => "Explicit same-file call added within the bounded model",
        ("local_call_removed", _) => "Explicit same-file call removed from the bounded model",
        ("local_call_retained", _) => "Explicit same-file call retained within the bounded model",
        ("local_call_observed", _) => {
            "Explicit same-file call observed; no paired caller established"
        }
        ("name_only_candidate", _) => "Call-name candidate, not a verified dependency",
        ("ambiguous_target", _) => "Call target is ambiguous",
        ("unresolved_target" | "qualified_target_unknown", _) => "Call target is unresolved",
        ("branch_or_loop_syntax_changed", _) => "Branch or loop syntax changed",
        ("return_syntax_changed", _) => "Explicit return syntax changed",
        ("error_propagation_syntax_changed", _) => "Question-mark propagation syntax changed",
        ("flow_construct_observed", _) => {
            "Written control construct observed without a paired function"
        }
        ("flow_counterpart_unknown", _) => "Control construct observed; counterpart is ambiguous",
        ("unsupported_semantics", _) => "Unsupported semantic construct",
        ("unmodeled_source_delta", _) => "Source changed outside the modeled observations",
        ("hld_structure_candidate", _) => "High-level design observation",
        ("lld_structure_candidate", _) => "Low-level design observation",
        ("insufficient_evidence", _) => "Insufficient evidence for this observation",
        _ => "Other canonical observation",
    }
}
