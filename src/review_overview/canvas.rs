use super::{
    pairs::Pair,
    story::{Chapter, Story},
};
use crate::{
    findings::Finding,
    report::{esc, prose as md},
};
use std::fmt::Write;

fn reference(out: &mut String, fact: &Finding, label: &str) {
    let _ = write!(
        out,
        "<a class='link' data-finding-link href='#finding-{}'>{} ↗</a>",
        fact.id,
        esc(label)
    );
}

pub(super) fn plate(out: &mut String, pairs: &[Pair<'_>]) {
    if pairs.is_empty() {
        return;
    }
    out.push_str("<details class='comparison'><summary>Compare source</summary><figure class='plate' aria-label='Before and after'><div class='duo plateHead'><h3>Before</h3><h3>After</h3></div>");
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
                ("after", "After")
            };
            let changed = if index == 1 && side.term != pair.sides[0].term {
                "changed"
            } else {
                ""
            };
            let _ = write!(
                out,
                "<span class='portion {class}'><span class='sr'>{label}: {}</span><span class='kicker' aria-hidden='true'><span class='side-label'>{label}</span><span class='sign'></span></span><span class='term {changed}'><code>{}</code></span>",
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
                ("afterSource", "After")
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
        out.push_str("</div><div class='legend'>");
        if !pair.note.is_empty() {
            let _ = write!(out, "<p>{}</p>", pair.note);
        }
        out.push_str("<div class='actions'>");
        for fact in &pair.facts {
            reference(out, fact, super::direction::link_label(fact));
        }
        out.push_str("</div></div></div>");
    }
    out.push_str("</figure></details>");
}

fn chapter(out: &mut String, section: &Chapter<'_>, id: &str, number: &str, title: &str) {
    let _ = write!(
        out,
        "<section tabindex='-1' class='essay' id='{id}'><h2><span>{number}</span>{title}</h2><div><h3>{}</h3>",
        esc(&section.heading)
    );
    if !section.text.is_empty() {
        let _ = write!(out, "<p>{}</p>", esc(&section.text));
    }
    if !section.limit.is_empty() {
        let _ = write!(out, "<p>{}</p>", section.limit);
    }
    out.push_str("</div></section>");
}

pub(super) fn render(out: &mut String, story: &Story<'_>, review: &crate::Review) {
    out.push_str(
        "<a class='skip' href='#change'>Skip to review</a><header class='bar'><div class='mast'>\
        <strong class='identity'>CodeShouldBehave</strong>\
        <label class='theme-picker'>Themes<select id='review-theme'>",
    );
    for theme in ["Tide", "Signal", "Bloom", "Blueprint"] {
        let _ = write!(out, "<option value='{theme}'>{theme}</option>");
    }
    out.push_str("</select></label></div></header>");
    out.push_str(
        "<div class='wrap'><div class='folio'><div class='toc'><nav aria-label='Story sections'>",
    );
    let focus = review_questions(story);
    let sections = [
        ("change", "The change", true),
        ("focus", "Review focus", !focus.is_empty()),
        ("build", "Build time", true),
        ("run", "Runtime", true),
    ];
    let visible = sections.into_iter().filter(|s| s.2).enumerate();
    for (i, (id, name, _)) in visible.clone() {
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
    out.push_str("</nav></div><article class='sheet'><section id='change' tabindex='-1'>");
    super::carousel::render(out, review, story);
    out.push_str("</section>");
    for (i, (id, name, _)) in visible.skip(1) {
        if id == "focus" {
            out.push_str("<section tabindex='-1' class='central' id='focus'><div class='focus-heading'><h2>Review focus</h2>");
            if focus.iter().any(|q| q.perspectives.is_some()) {
                out.push_str(
                    "<fieldset class='review-modes'><legend class='sr'>Review mode</legend>",
                );
                for mode in ["Balanced", "Optimistic", "Pessimistic"] {
                    let checked = if mode == "Balanced" { " checked" } else { "" };
                    let _ = write!(
                        out,
                        "<label><input type='radio' name='review-mode' value='{mode}'{checked}><span>{mode}</span></label>"
                    );
                }
                out.push_str("</fieldset>");
            }
            out.push_str("</div><ol class='queries'>");
            if let Some((title, reason)) = &story.central {
                let _ = write!(
                    out,
                    "<li><h3>{}</h3><p>{}</p></li>",
                    esc(title),
                    esc(reason)
                );
            }
            questions(out, focus);
            out.push_str("</ol></section>");
        } else {
            let section = if id == "build" {
                &story.build
            } else {
                &story.runtime
            };
            chapter(out, section, id, &format!("0{}", i + 1), name);
        }
    }
    out.push_str("</article></div><footer class='basefoot'><button type='button' class='link' data-scope>Coverage and provenance ↗</button><p>Made for humans by humans with love</p></footer></div>");
}

fn review_questions<'a>(story: &'a Story<'_>) -> &'a [super::story::Question<'a>] {
    if story.build.facts.is_empty() && story.runtime.facts.is_empty() && story.central.is_none() {
        &[]
    } else {
        &story.focus
    }
}

fn questions(out: &mut String, focus: &[super::story::Question<'_>]) {
    for q in focus {
        let _ = write!(
            out,
            "<li><div class='balanced'><h3>{}</h3><p>{}</p></div>",
            esc(&q.title),
            esc(&q.reason)
        );
        if let Some([optimistic, pessimistic]) = &q.perspectives {
            let _ = write!(
                out,
                "<h3 class='optimistic'>{}</h3><h3 class='pessimistic'>{}</h3>",
                esc(optimistic),
                esc(pessimistic)
            );
        }
        out.push_str("</li>");
    }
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
        if !pair.note.is_empty() {
            let _ = writeln!(out, "\n{}\n", pair.note);
        }
    }
    if let Some((title, reason)) = &story.central {
        let _ = writeln!(out, "## {}\n\n{reason}\n", md(title));
    }
    for (name, chapter) in [("Build time", &story.build), ("Runtime", &story.runtime)] {
        let _ = writeln!(out, "## {name}\n\n### {}\n", md(&chapter.heading));
        if !chapter.text.is_empty() {
            let _ = writeln!(out, "{}\n", md(&chapter.text));
        }
        if !chapter.limit.is_empty() {
            let _ = writeln!(out, "{}\n", chapter.limit);
        }
        for f in &chapter.facts {
            let _ = writeln!(out, "- {}: `{}`", super::direction::link_label(f), f.id);
        }
        out.push('\n');
    }
    let focus = review_questions(story);
    if !focus.is_empty() {
        out.push_str("## Review focus\n\n");
    }
    for q in focus {
        let _ = write!(out, "- **{}** {}", md(&q.title), md(&q.reason));
        if let Some(f) = q.fact {
            let _ = write!(out, " (`{}`)", f.id);
        }
        out.push('\n');
    }
    out.push('\n');
}
