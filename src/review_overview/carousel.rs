//! Lead with the main comparison, then show one example per kind of change.
use super::{
    canvas,
    direction::Observation,
    pairs::{Pair, short},
    story::Story,
};
use crate::{Review, findings::Classification, report::esc};
use std::fmt::Write;

fn category(item: &Observation<'_>) -> Option<(usize, &'static str)> {
    if item.finding.classification != Classification::Verified || item.name.is_empty() {
        return None;
    }
    Some(match item.finding.claim {
        "declaration_removed" => (0, "Removed"),
        "signature_changed" => (1, "Signature changed"),
        "visibility_changed" => (2, "Visibility changed"),
        "local_call_removed" => (3, "Call removed"),
        "local_call_added" => (4, "Call added"),
        "error_propagation_syntax_changed" => (5, "Error handling changed"),
        "branch_or_loop_syntax_changed" => (6, "Control flow changed"),
        "return_syntax_changed" => (7, "Return changed"),
        "declaration_modified" | "module_modified" => (8, "Declaration changed"),
        "declaration_added" if item.kind != "use_declaration" => (9, "Added"),
        _ => return None,
    })
}

fn comparison(out: &mut String, [before, after]: [&str; 2]) {
    out.push_str("<div class='sequence'>");
    for (label, text) in [("Before", before), ("After", after)] {
        let _ = write!(out, "<div><h2>{label}</h2><p>{}</p></div>", esc(text));
    }
    out.push_str("</div>");
}

fn terms(pair: &Pair<'_>) -> [String; 2] {
    let [a, b] = &pair.sides;
    if a.term == b.term {
        if a.detail != b.detail && !a.detail.is_empty() && !b.detail.is_empty() {
            return [a.detail.clone(), b.detail.clone()];
        }
        if let (Some(old), Some(new)) = (a.source, b.source) {
            let common = old
                .lines()
                .zip(new.lines())
                .take_while(|(l, r)| l == r)
                .count();
            return [old, new].map(|s| {
                s.lines()
                    .nth(common)
                    .map_or_else(|| "No corresponding line".into(), |line| short(line.trim()))
            });
        }
    }
    [a, b].map(|side| side.term.clone())
}

pub(super) fn render(out: &mut String, review: &Review, story: &Story<'_>) {
    // Pick different changes first. A repeated edit across hundreds of files
    // should never crowd out the other kinds of changes.
    let mut examples = [None; 10];
    for item in &story.items {
        let (Some(pin), Some((index, label))) = (item.pin, category(item)) else {
            continue;
        };
        if examples[index].is_some() {
            continue;
        }
        let key = (pin.path.as_str(), item.scope, item.name);
        if story.pairs.iter().any(|pair| {
            pair.facts.iter().any(|fact| fact.id == item.finding.id)
                || pair.sides.iter().any(|side| {
                    side.pin.is_some_and(|p| {
                        p.path == pin.path
                            && p.side == pin.side
                            && p.range[..2] <= pin.range[..2]
                            && p.range[2..] >= pin.range[2..]
                    })
                })
        }) || examples.iter().flatten().any(|(other, _, _)| *other == key)
        {
            continue;
        }
        examples[index] = Some((key, item, label));
    }
    let slides: Vec<_> = examples
        .into_iter()
        .flatten()
        .filter_map(|((path, _, name), item, label)| {
            let sides = match item.finding.claim {
                "local_call_added" => ["No matching call".into(), format!("Call {}", short(name))],
                "local_call_removed" => {
                    [format!("Call {}", short(name)), "No matching call".into()]
                }
                _ => terms(&Pair::observed(review, item, label, "")),
            };
            (sides[0] != sides[1]).then_some((path, name, label, sides))
        })
        .take(9)
        .collect();
    let count = slides.len() + 1;
    out.push_str("<section class='changes' aria-label='Before and after'");
    if count > 1 {
        out.push_str(" aria-roledescription='carousel' tabindex='0'");
    }
    out.push('>');
    if count > 1 {
        let _ = write!(
            out,
            "<div class='change-controls'><button type='button' data-step='-1' aria-label='Previous change'>←</button><span class='position'>1 of {count}</span><button type='button' data-step='1' aria-label='Next change'>→</button></div>"
        );
    }
    let _ = write!(
        out,
        "<div class='slides' aria-live='polite' aria-atomic='true'><div class='change-slide' role='group' aria-label='1 of {count}'><h1>{}</h1>",
        esc(&story.title)
    );
    if !story.lead.is_empty() {
        let _ = write!(out, "<p class='lede'>{}</p>", esc(&story.lead));
    }
    if let Some(flow) = &story.sequence {
        let [old, new] = flow.call.returns;
        let receiver = flow
            .call
            .expression
            .split_once('(')
            .and_then(|(callee, _)| callee.rsplit_once('.'))
            .and_then(|(base, _)| base.rsplit('.').next())
            .filter(|base| {
                base.len() <= 9 && base.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            })
            .unwrap_or_default();
        let _ = write!(
            out,
            "<div class='trace' data-entry='{}' data-target='{}' data-condition='{}' data-exit='{}' data-blank='{}' data-old='{}' data-new='{}' data-receiver='{}'></div>",
            esc(flow.entry),
            esc(flow.call.target),
            esc(flow.condition),
            esc(flow.exit),
            flow.blank,
            esc(old.unwrap_or_default()),
            esc(new.unwrap_or_default()),
            esc(receiver)
        );
    } else if let Some(pair) = story.pairs.first() {
        let [before, after] = terms(pair);
        if before != after {
            comparison(out, [&before, &after]);
        }
    }
    canvas::plate(out, &story.pairs);
    out.push_str("</div>");
    for (i, (path, name, label, [before, after])) in slides.iter().enumerate() {
        let _ = write!(
            out,
            "<div class='change-slide' role='group' aria-label='{} of {count}' hidden><h1>{label}: {}</h1><p class='path'>{}</p>",
            i + 2,
            esc(&short(name)),
            esc(path)
        );
        comparison(out, [before, after]);
        out.push_str("</div>");
    }
    out.push_str("</div></section>");
}
