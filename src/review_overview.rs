use crate::{
    Review, SideCoverage,
    architecture::{Architecture, FileNode},
    findings::{CanonicalReport, Classification, Finding},
    report::esc,
};
use std::{collections::BTreeMap, fmt::Write};

mod canvas;
mod carousel;
mod construction;
pub(crate) mod delivery;
mod direction;
mod guard;
mod modes;
mod pairs;
mod policy;
mod story;
pub(crate) use story::Story;

pub(crate) fn markdown(out: &mut String, story: &Story<'_>) {
    canvas::markdown(out, story);
}

pub(super) fn render(out: &mut String, review: &Review, story: &Story<'_>) {
    let canonical = story.report;
    out.push_str("<section id='view-overview' role='tabpanel' aria-labelledby='tab-overview'>");
    canvas::render(out, story, review);
    inspector(out, review, canonical, &story.items);
    out.push_str("<dialog id='scope-drawer' aria-labelledby='scope-title'><header class='drawerHead pair'><h2 id='scope-title'>Coverage and provenance</h2><button class='outline' data-close>Close</button></header><div class='drawerBody'><dl class='metadata'>");
    let _ = write!(
        out,
        "<dt>Changed files</dt><dd>{}</dd><dt>Scope</dt><dd>{}</dd>",
        review.files.len(),
        esc(story.limit)
    );
    for (label, value) in [
        ("Selected baseline", canonical.selected_baseline()),
        ("Effective baseline", canonical.effective_baseline()),
        ("Proposal", canonical.proposal()),
        ("Comparison", canonical.comparison_mode()),
        ("Comparison ID", canonical.comparison_id()),
        ("Rules", canonical.rule_version()),
        ("Canonical SHA-256", story.digest.as_str()),
        ("Repository", canonical.repository().name()),
    ] {
        let _ = write!(out, "<dt>{label}</dt><dd><code>{}</code></dd>", esc(value));
    }
    out.push_str("</dl><div class='counts' aria-label='Canonical finding counts'>");
    let mut counts = [0; 3];
    for finding in canonical.findings() {
        counts[match finding.classification {
            Classification::Verified => 0,
            Classification::Inferred => 1,
            Classification::Unknown => 2,
        }] += 1;
    }
    for (label, count) in ["Verified", "Inferred", "Unknown"].into_iter().zip(counts) {
        let _ = write!(
            out,
            "<div><strong>{count}</strong><span>{label} findings</span></div>"
        );
    }
    out.push_str("</div><p class='muted'>Verified means supported by the analysis model; inferred means a candidate for review. Unknown counts only findings explicitly classified UNKNOWN. Zero unknown findings does not mean complete coverage or certainty.</p>");
    coverage(out, story);
    for warning in &review.warnings {
        let _ = write!(out, "<p class='notice'>{}</p>", esc(warning));
    }
    topology(out, &review.architecture);
    out.push_str("</div></dialog></section>");
}

fn coverage(out: &mut String, story: &Story<'_>) {
    let canonical = story.report;
    let _ = write!(
        out,
        "<details class='evidence overview-coverage'{}><summary>Coverage and limits · {}</summary>",
        if canonical.outcome().starts_with("SUCCESS_") {
            ""
        } else {
            " open"
        },
        esc(canonical.outcome())
    );
    out.push_str("<p>Unresolved calls lack a confirmed target, even if a name matches. Unsupported constructs are written syntax the model cannot interpret. Coverage describes what was examined, not what the program does.</p>");
    out.push_str("<div class='overview-table'><table><thead><tr><th scope='col'>Analysis coverage</th><th scope='col'>Baseline</th><th scope='col'>Proposal</th></tr></thead><tbody>");
    let [before, after] = [canonical.before(), canonical.after()];
    let [b, a] = [&before.files, &after.files];
    for (label, baseline, proposal) in [
        ("Files indexed", b.indexed, a.indexed),
        (
            "Lexical only (included above)",
            before.lexical_only,
            after.lexical_only,
        ),
        ("Entries excluded", b.excluded, a.excluded),
        ("Unsupported entries", b.unsupported, a.unsupported),
        ("Entries deferred", b.deferred, a.deferred),
        ("Read failures", b.failed, a.failed),
        ("Parser failures", before.parse_failed, after.parse_failed),
        (
            "Recovered parses",
            before.parse_recovered,
            after.parse_recovered,
        ),
        (
            "Calls without bounded resolution",
            before.unresolved_calls,
            after.unresolved_calls,
        ),
    ] {
        let _ = write!(
            out,
            "<tr><th scope='row'>{label}</th><td>{baseline}</td><td>{proposal}</td></tr>"
        );
    }
    out.push_str("</tbody></table></div>");
    side_coverage(out, "Baseline", before);
    side_coverage(out, "Proposal", after);
    for limit in story.design_limits() {
        let _ = write!(out, "<p>{}</p>", esc(&limit));
    }
    let _ = write!(
        out,
        "<p><b>Outside this model:</b> {}. Missing findings do not rule out changes in runtime behavior.</p><details><summary>Analysis assumptions</summary><p>{}</p></details>",
        esc(&canonical
            .unsupported_capabilities()
            .join(", ")
            .replace('_', " ")),
        esc(canonical.assumptions())
    );
    if canonical.truncated() {
        out.push_str("<p class='notice'>Finding limit reached. Unlisted observations are not evidence of absence.</p>");
    }
    out.push_str("</details>");
}

fn side_coverage(out: &mut String, label: &str, side: &SideCoverage) {
    if !side.files.enumeration_complete {
        let _ = write!(out, "<p>{label}: incomplete tree enumeration.</p>");
    }
    if side.edges_truncated {
        let _ = write!(out, "<p>{label}: lexical edge limit reached.</p>");
    }
    if !side.issues.is_empty() {
        let _ = write!(
            out,
            "<details><summary>{label}: {} path-level coverage notes</summary><ul>",
            side.issues.len()
        );
        for (path, reason) in &side.issues {
            let _ = write!(
                out,
                "<li><code>{}</code> · {}</li>",
                esc(path),
                esc(&reason.replace('_', " "))
            );
        }
        out.push_str("</ul></details>");
    }
}

fn topology(out: &mut String, graph: &Architecture) {
    let mut directories = BTreeMap::<_, BTreeMap<&str, [Option<&FileNode>; 2]>>::new();
    for (i, nodes) in [&graph.before, &graph.after].into_iter().enumerate() {
        for node in nodes {
            let dir = node.path.rsplit_once('/').map_or(".", |(parent, _)| parent);
            directories
                .entry(dir)
                .or_default()
                .entry(&node.path)
                .or_default()[i] = Some(node);
        }
    }
    let mut rows = Vec::new();
    for (dir, nodes) in &directories {
        let mut sizes = [0, 0];
        let mut changed = false;
        let mut unknown = false;
        for &[before, after] in nodes.values() {
            sizes[0] += usize::from(before.is_some());
            sizes[1] += usize::from(after.is_some());
            let state = graph.node_status(before, after);
            unknown |= state == "unknown";
            changed |= matches!(state, "added" | "removed" | "modified");
        }
        let state = match (sizes, changed, unknown) {
            (_, true, true) => "Modified; unpaired paths",
            (_, false, true) => "Unknown; unpaired paths",
            ([0, _], _, _) => "Added",
            ([_, 0], _, _) => "Removed",
            (_, true, _) => "Modified",
            _ => "Unchanged",
        };
        rows.push((state == "Unchanged", dir, state, sizes, nodes));
    }
    rows.sort_unstable_by_key(|&(unchanged, dir, ..)| (unchanged, dir));
    out.push_str("<h2 class='section-heading'>Before and after architecture</h2><p class='muted'>Scoped Git inventory grouped by parent directory, not runtime components. Each side shows its file count and a preview of changed or unpaired paths. Under incomplete coverage, an unpaired path does not establish absence on the other side.</p>");
    if rows.is_empty() {
        out.push_str("<p class='notice'>No components in the available inventory.</p>");
        return;
    }
    out.push_str("<div class='overview-table'><table><thead><tr><th scope='col'>Source directory</th><th scope='col'>Baseline</th><th scope='col'>Proposal</th><th scope='col'>Inventory comparison</th></tr></thead><tbody>");
    for &(unchanged, dir, state, sizes, nodes) in rows.iter().take(250) {
        let _ = write!(out, "<tr><th scope='row'><code>{}</code></th>", esc(dir));
        for (i, count) in sizes.into_iter().enumerate() {
            let _ = write!(out, "<td>{count} files observed");
            if !unchanged {
                let mut paths = nodes.iter().filter(|(_, sides)| {
                    sides[i].is_some() && graph.node_status(sides[0], sides[1]) != "unchanged"
                });
                if let Some(first) = paths.next() {
                    out.push_str("<ul class='inventory-paths'>");
                    for (&path, _) in std::iter::once(first).chain(paths.by_ref()).take(8) {
                        let _ = write!(
                            out,
                            "<li><code>{}</code></li>",
                            esc(path.rsplit('/').next().unwrap_or(path))
                        );
                    }
                    if paths.next().is_some() {
                        out.push_str("<li>More paths in the structural map</li>");
                    }
                    out.push_str("</ul>");
                }
            }
            out.push_str("</td>");
        }
        let _ = write!(out, "<td>{state}</td></tr>");
    }
    out.push_str("</tbody></table></div>");
    if rows.len() > 250 {
        let _ = write!(
            out,
            "<p class='muted'>Showing 250 of {} source directories in the overview.</p>",
            rows.len()
        );
    }
}

fn inspector(
    out: &mut String,
    review: &Review,
    canonical: &CanonicalReport,
    items: &[direction::Observation<'_>],
) {
    use crate::report::json;
    let files: BTreeMap<_, _> = review
        .files
        .iter()
        .enumerate()
        .map(|(i, f)| (f.path.as_str(), i))
        .collect();
    let _ = write!(
        out,
        "<dialog id='evidence-drawer' aria-labelledby='evidence-title'><header class='drawerHead'><div class='pair'><h2 id='evidence-title'>Evidence · {} findings</h2><button class='outline' data-close>Close</button></div><p class='fine'>Comparison: {}. One-based byte columns, end exclusive. Design pins use line spans.</p>",
        items.len(),
        canonical.comparison_mode()
    );
    out.push_str("<div class='finder'><input type='search' id='finding-search' aria-label='Search evidence' placeholder='Search names, paths or IDs'><select id='finding-class' aria-label='Classification'><option value=''>All classifications</option><option>VERIFIED</option><option>INFERRED</option><option>UNKNOWN</option></select></div><div class='finder'><select id='finding-area' aria-label='Primary evidence area'><option value=''>All evidence areas</option></select></div><div class='paging'><button id='finding-prev'>Previous</button><output id='finding-range' aria-live='polite'></output><button id='finding-next'>Next</button></div></header><div class='drawerBody'><p class='fine'>Grouped by primary evidence path. Source jumps require a line in the included diff. Missing evidence does not establish absence.</p><div id='finding-page'></div></div></dialog>");
    // Data only: no executable interpolation and no HTML fragments. Build one
    // page on demand instead of thousands of hidden evidence subtrees.
    out.push_str("<script type='application/json' id='review-findings'>[");
    for (index, item) in items.iter().enumerate() {
        if index != 0 {
            out.push(',');
        }
        let f = item.finding;
        let _ = write!(
            out,
            "[{},{},{},{},{},{},[",
            json(&f.id),
            json(f.classification.as_str()),
            json(item.title()),
            json(item.scope),
            json(item.name),
            json(limitation(f))
        );
        for (i, e) in f.evidence.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "[{},{},{:?},{},{},{},{},",
                json(e.side),
                json(&e.path),
                e.range,
                json(&e.symbol),
                json(&e.commit),
                json(&e.blob),
                json(e.producer)
            );
            if let Some(file) = files.get(e.path.as_str()) {
                let _ = write!(out, "{file}]");
            } else {
                out.push_str("null]");
            }
        }
        let _ = write!(
            out,
            "],{},{}]",
            json(item.pin.map_or("No source locator", |pin| &pin.path)),
            json(f.claim)
        );
    }
    out.push_str("]</script>");
}

fn limitation(f: &Finding) -> &'static str {
    match f.claim {
        "abstraction_introduction_candidate"
        | "responsibility_extraction_candidate"
        | "public_interface_expansion_candidate" => {
            "Architectural interpretation, not proof of responsibility, API reachability, or runtime effect."
        }
        "local_call_added"
        | "local_call_removed"
        | "local_call_retained"
        | "local_call_observed" => {
            "Explicit same-file syntax only. Does not establish execution, frequency, or total coupling."
        }
        "name_only_candidate"
        | "ambiguous_target"
        | "unresolved_target"
        | "qualified_target_unknown" => {
            "No confirmed binding. Imports, dispatch, other code or incomplete coverage may change the interpretation."
        }
        "branch_or_loop_syntax_changed"
        | "return_syntax_changed"
        | "error_propagation_syntax_changed"
        | "flow_construct_observed" => {
            "Written control flow, not a runtime trace. Reachability, error types and effects were not established."
        }
        "hld_structure_candidate" | "lld_structure_candidate" => {
            "Design advisory only. Pinned structure does not prove runtime behavior or establish a missing counterpart."
        }
        _ if f.classification == Classification::Unknown => {
            "This finding does not establish a change or absence. Review the pinned syntax and coverage limits."
        }
        _ => {
            "Written syntax in the analyzed scope; not proof of effective API exposure or runtime behavior."
        }
    }
}
