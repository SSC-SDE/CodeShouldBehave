use super::esc;
use std::fmt::Write;

fn design_rows_html(rows: &[crate::csb_site::DesignRow]) -> String {
    if rows.is_empty() {
        return "<p class='design-empty'>No observed changes within the selected scope.</p>"
            .to_string();
    }
    let mut out = String::from(
        "<div class='design-table-wrap'><table class='design-table'><thead><tr><th>Change</th><th>Before</th><th>After</th><th>Detail</th></tr></thead><tbody>",
    );
    for row in rows {
        let _ = write!(
            out,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(&row.kind),
            esc(&row.before),
            esc(&row.after),
            esc(&row.detail)
        );
    }
    out.push_str("</tbody></table></div>");
    out
}

fn design_list_html(items: &[String], label: &str) -> String {
    if items.is_empty() {
        return String::new();
    }
    let mut out = format!("<h3>{}</h3><ul class='design-list'>", esc(label));
    for item in items {
        let _ = write!(out, "<li>{}</li>", esc(item));
    }
    out.push_str("</ul>");
    out
}

pub(super) fn design_levels_html(design: &crate::csb_site::DesignReport) -> String {
    let provisional = design.authority == "provisional";
    let authority = if provisional {
        "Provisional"
    } else {
        "Confirmed"
    };
    let hld_summary = if design.hld_rows.is_empty() {
        "no observed changes".to_string()
    } else {
        format!("{} changes", design.hld_rows.len())
    };
    let lld_summary = if design.lld_rows.is_empty() {
        "no observed changes".to_string()
    } else {
        format!("{} changes", design.lld_rows.len())
    };
    let mut out = format!(
        "<nav class='design-level-nav' aria-label='Design levels'><a class='active' href='#structural-map'><strong>Structural map</strong><span>Available · repository topology and lexical call candidates</span></a><a href='#hld-status'><strong>HLD</strong><span>{} · {}</span></a><a href='#lld-status'><strong>LLD</strong><span>{} · {}</span></a></nav><div class='design-level-status'>",
        authority, hld_summary, authority, lld_summary
    );
    let _ = write!(
        out,
        "<article id='hld-status'><span class='change-badge design-authority'>{}</span><h2>High-level design · {}</h2><p>{} The deterministic analyzer derived this comparison from committed Rust declarations and workspace boundaries. Runtime behavior is not verified.</p>",
        esc(authority),
        esc(&design.hld_status),
        if provisional {
            "These component boundaries were derived from the Cargo workspace and are provisional; confirm them before treating them as architecture."
        } else {
            "These component boundaries come from a confirmed onboarding context."
        }
    );
    out.push_str(&design_rows_html(&design.hld_rows));
    out.push_str(&design_list_html(&design.hld_questions, "Review questions"));
    out.push_str(&design_list_html(&design.hld_gaps, "Coverage gaps"));
    if !design.hld_mermaid.is_empty() {
        let _ = write!(
            out,
            "<details class='design-mermaid'><summary>HLD Mermaid source</summary><pre>{}</pre></details>",
            esc(&design.hld_mermaid)
        );
    }
    out.push_str("</article>");
    let _ = write!(
        out,
        "<article id='lld-status'><span class='change-badge design-authority'>{}</span><h2>Low-level design · {}</h2><p>Declaration and control-flow changes are bounded to the selected scope. Absence is only meaningful where coverage is complete.</p>",
        esc(authority),
        esc(&design.lld_status)
    );
    out.push_str(&design_rows_html(&design.lld_rows));
    out.push_str(&design_list_html(&design.lld_gaps, "LLD gaps"));
    out.push_str("</article></div>");
    out
}
