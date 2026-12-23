use super::{
    pairs::Pair,
    story::{Chapter, Story},
};
use crate::{
    findings::Finding,
    report::{esc, prose as md},
};
use std::fmt::Write;

const SCOPE: &str =
    "<button type='button' class='link' data-scope>Coverage &amp; provenance ↗</button>";

fn reference(out: &mut String, fact: &Finding, label: &str) {
    let _ = write!(
        out,
        "<a class='link' data-finding-link href='#finding-{}'>{} ↗</a>",
        fact.id,
        esc(label)
    );
}

fn plate(out: &mut String, pairs: &[Pair<'_>]) {
    if pairs.is_empty() {
        return;
    }
    out.push_str("<figure class='plate' aria-label='Before and proposal'><div class='duo plateHead'><h3>Before</h3><h3>Proposal</h3></div>");
    for (i, pair) in pairs.iter().enumerate() {
        let candidate = pair.label == "Candidate declaration";
        let first = if i == 0 { "first" } else { "" };
        let end = if candidate {
            "last"
        } else if pairs
            .get(i + 1)
            .is_none_or(|p| p.label == "Candidate declaration")
        {
            "middle"
        } else {
            ""
        };
        if candidate {
            out.push_str(
                "<div class='divider'>Name matches only. The call targets are not resolved.</div>",
            );
        }
        let _ = write!(
            out,
            "<button type='button' class='slice {first} {end}' data-pair='{i}' aria-expanded='false' aria-controls='peek-{i}'>"
        );
        for (index, side) in pair.sides.iter().enumerate() {
            let (class, label) = if index == 0 {
                ("", "Before")
            } else {
                ("after", "Proposal")
            };
            let changed = if index == 1 && side.term != pair.sides[0].term {
                "changed"
            } else {
                ""
            };
            let _ = write!(
                out,
                "<span class='portion {class}'><span class='sr'>{label}: </span><span class='kicker'>{}<span class='sign' aria-hidden='true'></span></span><span class='term {changed}'><code>{}</code></span>",
                pair.label,
                esc(&side.term)
            );
            if !side.detail.is_empty() {
                if pair.label == "Runtime · written call" {
                    out.push_str("<span class='expression branch changed'>");
                    for token in side.detail.split_inclusive(['.', '_']) {
                        out.push_str(&esc(token));
                        if token.ends_with(['.', '_']) {
                            out.push_str("<wbr>");
                        }
                    }
                    out.push_str("</span>");
                } else {
                    let _ = write!(out, "<span class='desc'>{}</span>", esc(&side.detail));
                }
            }
            out.push_str("</span>");
        }
        let _ = write!(
            out,
            "</button><div class='peek' id='peek-{i}' role='region' aria-label='{} comparison' hidden><header class='pair'><h4>{}</h4><button class='dismiss' data-fold='{i}'>Close</button></header><div class='duo'>",
            pair.label, pair.label
        );
        for (index, side) in pair.sides.iter().enumerate() {
            let (class, label) = if index == 0 {
                ("", "Before")
            } else {
                ("afterSource", "Proposal")
            };
            let _ = write!(out, "<div class='pin {class}'><h4>{label}");
            if let Some(pin) = side.pin {
                let _ = write!(out, " · {}:{}", esc(&pin.path), pin.range[0]);
            }
            out.push_str("</h4>");
            if let Some(source) = side.source {
                let _ = write!(
                    out,
                    "<pre class='source'>{}</pre>",
                    esc(&super::pairs::preview(source))
                );
                if let Some((pin, source)) = side.related {
                    let _ = write!(
                        out,
                        "<h4>{}:{}</h4><pre class='source'>{}</pre>",
                        esc(&pin.path),
                        pin.range[0],
                        esc(&super::pairs::preview(source))
                    );
                }
            } else if let Some(file) = pair.preview {
                let _ = write!(
                    out,
                    "<button class='link' data-source-preview='{file}'>Inspect {} in the diff</button>",
                    esc(&side.term)
                );
            } else {
                out.push_str("<p class='fine'>No excerpt available for this side.</p>");
            }
            out.push_str("</div>");
        }
        let _ = write!(
            out,
            "</div><div class='legend'><p class='fine'>{}</p><div class='actions'>",
            pair.note
        );
        for fact in &pair.facts {
            reference(out, fact, super::direction::link_label(fact));
        }
        out.push_str("</div></div></div>");
    }
    out.push_str("<figcaption class='pair'><p><b>Compare source in place.</b> Select a pair to expand it.</p><button class='link' data-all>All evidence ↗</button></figcaption></figure>");
}

fn chapter(out: &mut String, section: &Chapter<'_>, id: &str, number: &str, title: &str) {
    let _ = write!(
        out,
        "<section tabindex='-1' class='essay' id='{id}'><h2><span>{number}</span>{title}</h2><div><h3>{}</h3><p>{}</p><p class='qualification'>{}</p><div class='actions'>",
        esc(&section.heading),
        esc(&section.text),
        section.limit
    );
    for fact in &section.facts {
        reference(out, fact, super::direction::link_label(fact));
    }
    if section.facts.is_empty() {
        out.push_str(SCOPE);
    }
    out.push_str("</div></div></section>");
}

pub(super) fn render(out: &mut String, story: &Story<'_>, export_allowed: bool) {
    out.push_str("<a class='skip' href='#change'>Skip to review</a><header class='bar'><div class='mast'><div class='identity'><strong>CodeShouldBehave</strong><span>Architectural Storyboard</span></div><div class='barTools'><button id='open-detail'>Detailed review</button>");
    if export_allowed {
        out.push_str("<button id='story-export'>Export Markdown</button>");
    }
    out.push_str("<button class='outline' data-all>Evidence</button></div></div></header>");
    out.push_str("<div class='wrap'><div class='folio'><div class='toc'><div class='label'>In this story</div><nav aria-label='Story sections'>");
    for (i, (id, name)) in [
        ("change", "The change"),
        ("build", "Build time"),
        ("run", "Runtime"),
        ("focus", "Review focus"),
    ]
    .iter()
    .enumerate()
    {
        let _ = write!(
            out,
            "<a href='#{id}'{}><i>0{}</i>{name}</a>",
            if i == 0 {
                " aria-current='location'"
            } else {
                ""
            },
            i + 1
        );
    }
    let _ = write!(
        out,
        "</nav><p class='fine'>{}</p>{SCOPE}</div><article class='sheet'><section id='change' tabindex='-1'><h1>{}</h1><p class='lede'>{}</p>",
        story.limit,
        esc(&story.title),
        esc(&story.lead)
    );
    let _ = write!(out, "<p class='fine mobile-limit'>{}</p>", story.limit);
    plate(out, &story.pairs);
    let first = &story.focus[0];
    let (title, reason) = story.central.as_ref().map_or(
        (first.title.as_str(), first.reason.as_str()),
        |(title, reason)| (title.as_str(), *reason),
    );
    let _ = write!(
        out,
        "<div class='central'><h2>{}</h2><p>{}</p><a class='follow' href='#focus'>Go to review focus ↓</a></div></section>",
        esc(title),
        esc(reason)
    );
    chapter(out, &story.build, "build", "02", "Build time");
    chapter(out, &story.runtime, "run", "03", "Runtime");
    out.push_str("<section tabindex='-1' id='focus' class='essay'><h2><span>04</span>Review focus</h2><div><ol class='queries'>");
    for q in &story.focus {
        let _ = write!(
            out,
            "<li><h3>{}</h3><p>{}</p>",
            esc(&q.title),
            esc(&q.reason)
        );
        if let Some(f) = q.fact {
            reference(out, f, "Inspect evidence");
        } else {
            out.push_str(SCOPE);
        }
        out.push_str("</li>");
    }
    out.push_str("</ol><a class='topback' href='#change'>Back to the comparison ↑</a></div></section></article></div><div class='pair basefoot'><p>Written evidence only. No build or runtime behavior was measured.</p>");
    out.push_str(SCOPE);
    out.push_str("</div></div>");
}

pub(super) fn markdown(out: &mut String, story: &Story<'_>) {
    let _ = write!(
        out,
        "# {}\n\n{}\n\n> {}\n\n",
        md(&story.title),
        md(&story.lead),
        story.limit
    );
    for pair in &story.pairs {
        let _ = writeln!(out, "### {}\n", pair.label);
        for (label, side) in ["Before", "Proposal"].into_iter().zip(&pair.sides) {
            let _ = writeln!(
                out,
                "- **{label}:** {} {}",
                md(&side.term),
                md(&side.detail)
            );
        }
        let _ = writeln!(out, "\n{}\n", pair.note);
    }
    if let Some((title, reason)) = &story.central {
        let _ = writeln!(out, "## {}\n\n{reason}\n", md(title));
    }
    for (name, chapter) in [("Build time", &story.build), ("Runtime", &story.runtime)] {
        let _ = writeln!(
            out,
            "## {name}\n\n### {}\n\n{}\n\n{}\n",
            md(&chapter.heading),
            md(&chapter.text),
            chapter.limit
        );
        for f in &chapter.facts {
            let _ = writeln!(out, "- {}: `{}`", super::direction::link_label(f), f.id);
        }
        out.push('\n');
    }
    out.push_str("## Review focus\n\n");
    for q in &story.focus {
        let _ = write!(out, "- **{}** {}", md(&q.title), md(&q.reason));
        if let Some(f) = q.fact {
            let _ = write!(out, " (`{}`)", f.id);
        }
        out.push('\n');
    }
    out.push('\n');
}
