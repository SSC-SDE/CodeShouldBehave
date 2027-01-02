use super::{
    CanonicalReport,
    Classification::{Inferred, Unknown, Verified},
    Evidence, syntax,
};
use crate::{
    Cancellation, Review,
    architecture::FileNode,
    parser::{SyntaxObservation, SyntaxSymbol},
};
use std::collections::{BTreeMap, BTreeSet};

struct Side<'a> {
    label: &'static str,
    commit: &'a str,
    node: &'a FileNode,
}

impl Side<'_> {
    fn item(&self, item: &SyntaxSymbol) -> Evidence {
        syntax(
            self.label,
            self.commit,
            self.node,
            &item.stable_key,
            &item.span,
        )
    }
    fn observation(&self, obs: &SyntaxObservation, label: &str) -> Evidence {
        syntax(self.label, self.commit, self.node, label, &obs.span)
    }
}

type Pair<T> = [T; 2];
type Items<'a> = BTreeMap<&'a str, Pair<Vec<&'a SyntaxSymbol>>>;

pub(super) fn compare(
    report: &mut CanonicalReport,
    review: &Review,
    cancel: &Cancellation,
) -> Result<(), String> {
    let graph = &review.architecture;
    let mut files = BTreeMap::<_, Pair<Option<Side<'_>>>>::new();
    for (i, (label, commit, nodes, coverage)) in [
        (
            "before",
            &review.base,
            &graph.before,
            &graph.before_coverage,
        ),
        ("after", &review.head, &graph.after, &graph.after_coverage),
    ]
    .into_iter()
    .enumerate()
    {
        for node in nodes {
            if node.path.ends_with(".rs") && !coverage.issues.contains_key(&node.path) {
                files.entry(node.path.as_str()).or_default()[i] = Some(Side {
                    label,
                    commit,
                    node,
                });
            }
        }
    }
    for (path, sides) in files {
        cancel.checkpoint()?;
        if report.truncated() {
            break;
        }
        let same_blob = matches!(&sides, [Some(b), Some(a)] if b.node.oid == a.node.oid);
        let has_abstentions = sides[0].as_ref().is_some_and(|side| {
            side.node
                .observations
                .iter()
                .any(|obs| obs.kind == "local_call" && obs.target.is_empty())
        });
        if !same_blob || has_abstentions {
            let start = report.findings().len();
            let mut items = Items::new();
            let mut observations = BTreeMap::<_, Pair<Vec<&SyntaxObservation>>>::new();
            for (i, side) in sides.iter().enumerate() {
                let Some(side) = side else { continue };
                for item in &side.node.symbols {
                    items.entry(item.correspondence_key.as_str()).or_default()[i].push(item);
                }
                for obs in side
                    .node
                    .observations
                    .iter()
                    .filter(|o| o.kind != "unsupported")
                {
                    let discriminator = if obs.kind == "local_call" {
                        &*obs.value
                    } else {
                        ""
                    };
                    observations
                        .entry((&*obs.owner, &*obs.kind, discriminator))
                        .or_default()[i]
                        .push(obs);
                }
            }
            declarations(report, &sides, &items);
            let mut directions = BTreeSet::new();
            for ((owner, kind, name), observed) in observations {
                cancel.checkpoint()?;
                if report.truncated() {
                    break;
                }
                let Some(items_for_owner) = items.get(owner) else {
                    continue;
                };
                let key = format!("{owner}:{kind}:{name}");
                if kind == "local_call" {
                    if same_blob && observed[0].iter().all(|obs| !obs.target.is_empty()) {
                        continue;
                    }
                    if let Some((module, evidence)) = call(
                        report,
                        &sides,
                        &items,
                        items_for_owner,
                        &observed,
                        &key,
                        name,
                    ) {
                        if directions.insert((owner, module)) {
                            report.add(
                                "responsibility_extraction_candidate",
                                Inferred,
                                &format!("{owner}:{module}"),
                                evidence,
                            );
                        }
                    }
                } else {
                    flow(
                        report,
                        &sides,
                        items_for_owner,
                        &observed,
                        owner,
                        kind,
                        &key,
                    );
                }
            }
            if !same_blob && report.findings().len() == start && !report.truncated() {
                // A real blob delta with no supported observation is not a no-change result.
                let evidence = sides
                    .iter()
                    .flatten()
                    .filter_map(|side| {
                        side.node.symbols.first().map(|item| {
                            syntax(
                                side.label,
                                side.commit,
                                side.node,
                                "source snapshot locator",
                                &item.span,
                            )
                        })
                    })
                    .collect();
                report.add("unmodeled_source_delta", Unknown, path, evidence);
            }
        }
        // Compare neither expansions nor effects, even when unsupported syntax is unchanged.
        let mut limitations = BTreeMap::<_, Pair<Vec<Evidence>>>::new();
        for (i, side) in sides.iter().enumerate() {
            let Some(side) = side else { continue };
            for obs in side
                .node
                .observations
                .iter()
                .filter(|o| o.kind == "unsupported")
            {
                let e = &mut limitations.entry((&*obs.owner, &*obs.value)).or_default()[i];
                if e.is_empty() {
                    e.push(side.observation(obs, &obs.value));
                }
            }
        }
        for ((owner, kind), evidence) in limitations {
            if report.truncated() {
                break;
            }
            report.add(
                "unsupported_semantics",
                Unknown,
                &format!("{path}:{owner}:{kind}"),
                evidence.into_iter().flatten().collect(),
            );
        }
    }
    Ok(())
}

fn declarations(report: &mut CanonicalReport, sides: &Pair<Option<Side<'_>>>, items: &Items<'_>) {
    // Absence inside an indexed file can be established independently of unrelated
    // files. File-wide absence requires both trees to meet the existing coverage gate.
    let covered = sides.iter().all(Option::is_some)
        || (report.before().complete() && report.after().complete());
    for (&key, [before, after]) in items {
        if report.truncated() {
            break;
        }
        let only = match (before.as_slice(), after.as_slice()) {
            ([b], []) => Some((0, *b, "declaration_removed")),
            ([], [a]) => Some((1, *a, "declaration_added")),
            ([b], [a]) => {
                let evidence = || {
                    vec![
                        sides[0].as_ref().unwrap().item(b),
                        sides[1].as_ref().unwrap().item(a),
                    ]
                };
                if b.visibility != a.visibility {
                    report.add("visibility_changed", Verified, key, evidence());
                    if b.visibility != "pub" && a.visibility == "pub" {
                        report.add(
                            "public_interface_expansion_candidate",
                            Inferred,
                            key,
                            evidence(),
                        );
                    }
                }
                if b.shape != a.shape {
                    let claim = match a.kind.as_str() {
                        "function_item" | "function_signature_item" => "signature_changed",
                        "mod_item" => "module_modified",
                        _ => "declaration_modified",
                    };
                    report.add(claim, Verified, key, evidence());
                }
                None
            }
            _ => {
                let evidence = before
                    .iter()
                    .take(2)
                    .map(|item| sides[0].as_ref().unwrap().item(item))
                    .chain(
                        after
                            .iter()
                            .take(2)
                            .map(|item| sides[1].as_ref().unwrap().item(item)),
                    )
                    .collect();
                report.add("ambiguous_declaration", Unknown, key, evidence);
                None
            }
        };
        if let Some((i, item, claim)) = only {
            let evidence = || vec![sides[i].as_ref().unwrap().item(item)];
            if !covered {
                report.add(
                    if i == 0 {
                        "declaration_counterpart_unknown"
                    } else {
                        "proposal_declaration_presence"
                    },
                    if i == 0 { Unknown } else { Verified },
                    key,
                    evidence(),
                );
                continue;
            }
            report.add(claim, Verified, key, evidence());
            if i == 1 && item.kind == "trait_item" {
                report.add(
                    "abstraction_introduction_candidate",
                    Inferred,
                    key,
                    evidence(),
                );
            }
            if i == 1 && item.visibility == "pub" {
                report.add(
                    "public_interface_expansion_candidate",
                    Inferred,
                    key,
                    evidence(),
                );
            }
        }
    }
}

fn flow(
    report: &mut CanonicalReport,
    sides: &Pair<Option<Side<'_>>>,
    owners: &Pair<Vec<&SyntaxSymbol>>,
    observed: &Pair<Vec<&SyntaxObservation>>,
    owner: &str,
    kind: &str,
    key: &str,
) {
    if observed[0]
        .iter()
        .map(|o| &o.value)
        .eq(observed[1].iter().map(|o| &o.value))
    {
        return;
    }
    let claim = match kind {
        "try_expression" => "error_propagation_syntax_changed",
        "return_expression" => "return_syntax_changed",
        _ => "branch_or_loop_syntax_changed",
    };
    let paired = owners.iter().all(|owner| owner.len() == 1);
    let mut evidence = Vec::new();
    // Remove a common prefix so the evidence starts at an actual changed construct.
    let prefix = observed[0]
        .iter()
        .zip(&observed[1])
        .take_while(|(b, a)| b.value == a.value)
        .count();
    for (i, side) in sides.iter().enumerate() {
        let Some(side) = side else { continue };
        if let Some(obs) = observed[i].get(prefix) {
            evidence.push(side.observation(obs, owner));
        } else if let [item] = owners[i].as_slice() {
            evidence.push(side.item(item));
        }
    }
    let (claim, class) = if paired {
        (claim, Verified)
    } else if owners.iter().all(|owner| owner.len() <= 1) {
        ("flow_construct_observed", Verified)
    } else {
        ("flow_counterpart_unknown", Unknown)
    };
    report.add(claim, class, key, evidence);
}

fn call<'a>(
    report: &mut CanonicalReport,
    sides: &Pair<Option<Side<'_>>>,
    items: &Items<'a>,
    owners: &Pair<Vec<&SyntaxSymbol>>,
    observed: &Pair<Vec<&SyntaxObservation>>,
    key: &str,
    name: &str,
) -> Option<(&'a str, Vec<Evidence>)> {
    let label = format!("self::{name}");
    let mut evidence = Vec::new();
    let mut bound = [None, None];
    let paired = owners.iter().all(|owner| owner.len() == 1);
    for (i, side) in sides.iter().enumerate() {
        let Some(side) = side else { continue };
        if let Some(first) = observed[i].first() {
            evidence.push(side.observation(first, &label));
            if !first.target.is_empty() && observed[i].iter().all(|obs| obs.target == first.target)
            {
                if let Some((id, both)) = items.get_key_value(first.target.as_str()) {
                    if let [target] = both[i].as_slice() {
                        evidence.push(side.item(target));
                        bound[i] = Some(*id);
                    }
                }
            }
        } else if let [item] = owners[i].as_slice() {
            evidence.push(side.item(item));
        }
    }
    let claim = match bound {
        [Some(b), Some(a)] if b == a => "local_call_retained",
        [None, Some(_)] if paired && observed[0].is_empty() => "local_call_added",
        [Some(_), None] if paired && observed[1].is_empty() => "local_call_removed",
        [Some(_), None] if observed[1].is_empty() => "local_call_observed",
        [None, Some(_)] if observed[0].is_empty() => "local_call_observed",
        _ => "qualified_target_unknown",
    };
    report.add(
        claim,
        if claim == "qualified_target_unknown" {
            Unknown
        } else {
            Verified
        },
        key,
        evidence.clone(),
    );
    if claim != "local_call_added" {
        return None;
    }
    let proposal = sides[1].as_ref()?;
    let path = proposal.node.path.as_str();
    let prefix = bound[1]?
        .strip_prefix(path)?
        .strip_prefix(':')?
        .rsplit_once(":function_item:")?
        .0;
    if prefix.is_empty() {
        return None;
    }
    let (container, module) = prefix.rsplit_once("::").unwrap_or(("", prefix));
    let module = format!("{path}:{container}:mod_item:{module}");
    let (id, [before, after]) = items.get_key_value(module.as_str())?;
    let ([], [item]) = (before.as_slice(), after.as_slice()) else {
        return None;
    };
    evidence.push(proposal.item(item));
    Some((*id, evidence))
}
