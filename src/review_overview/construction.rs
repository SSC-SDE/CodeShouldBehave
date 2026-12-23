use super::{
    direction::Observation,
    pairs::{self, Pair, short},
    story::{Chapter, Question},
};
use crate::{Review, findings::Classification};

fn rank(item: &Observation<'_>) -> Option<u8> {
    if item.name.is_empty() || item.finding.classification != Classification::Verified {
        return None;
    }
    Some(match (item.finding.claim, item.kind) {
        ("declaration_modified", "struct_item" | "trait_item") => 0,
        ("declaration_added" | "declaration_removed", "trait_item") => 1,
        ("signature_changed", _) => 2,
        ("declaration_modified" | "visibility_changed" | "module_modified", _) => 3,
        ("proposal_declaration_presence", "trait_item") => 4,
        ("declaration_added" | "declaration_removed", "mod_item" | "use_declaration") => 5,
        ("declaration_added" | "declaration_removed" | "proposal_declaration_presence", _) => 6,
        _ => return None,
    })
}

fn wording(item: &Observation<'_>) -> (&'static str, &'static str) {
    match (item.finding.claim, item.kind) {
        ("signature_changed", _) => (
            "The written signature changes",
            "Which callers depend on the previous signature of",
        ),
        ("visibility_changed", _) => (
            "The visibility modifier changes",
            "Which consumers should be able to name",
        ),
        ("declaration_added", "trait_item") => (
            "A new trait is declared",
            "Which implementations need to satisfy",
        ),
        ("proposal_declaration_presence", _) => (
            "The declaration is visible in the proposal",
            "Is there a baseline counterpart for",
        ),
        ("declaration_removed", _) => (
            "The declaration disappears from this scope",
            "Which references still use",
        ),
        ("declaration_added", "mod_item") => (
            "A module declaration is added",
            "Which consumers need access to",
        ),
        ("declaration_added", "use_declaration") => {
            ("The proposal adds an import", "Which references should use")
        }
        ("declaration_added", _) => (
            "The proposal adds a declaration",
            "Which code needs to depend on",
        ),
        _ => (
            "The declaration changes",
            "Which consumers depend on the previous shape of",
        ),
    }
}

// Only describe the transition for a complete, single-line header. More complex
// bounds and attributes stay verbatim in the comparison.
fn bound<'a>(pair: &Pair<'a>, name: &str) -> Option<(&'a str, &'a str)> {
    let header = |i: usize| {
        pair.sides[i]
            .source?
            .lines()
            .next()?
            .trim()
            .strip_prefix("pub struct ")?
            .strip_prefix(name)
    };
    if header(0)? != ";" {
        return None;
    }
    let (param, bound) = header(1)?
        .strip_prefix('<')?
        .strip_suffix("> {")?
        .split_once(": ")?;
    let ident = |s: &str| {
        !s.is_empty() && s.len() <= 60 && s.chars().all(|c| c.is_alphanumeric() || c == '_')
    };
    (ident(param) && ident(bound)).then_some((param, bound))
}

pub(super) struct Construction<'a> {
    pub title: String,
    pub lead: String,
    pub chapter: Chapter<'a>,
    pub pair: Option<Pair<'a>>,
    pub question: Option<Question<'a>>,
    pub path: Option<&'a str>,
}

pub(super) fn select<'a>(review: &'a Review, items: &[Observation<'a>]) -> Construction<'a> {
    let mut chapter = Chapter {
        heading: "No build contract established".into(),
        text: "The available evidence does not establish a change to a declaration or dependency."
            .into(),
        limit: "No compilation or generated output was measured.",
        facts: vec![],
    };
    let Some((_, item, path)) = items
        .iter()
        .filter_map(|o| Some((rank(o)?, o, o.pin?.path.as_str())))
        .min_by_key(|t| t.0)
    else {
        let pair = pairs::lexical(review, false);
        if let Some(p) = &pair {
            chapter.text = p.note.into();
        }
        return Construction {
            title: String::new(),
            lead: String::new(),
            chapter,
            pair,
            question: None,
            path: None,
        };
    };
    let mut pair = Pair::observed(
        review,
        item,
        "Build time",
        "These are written declarations, not a compiler result.",
    );
    let name = short(item.name);
    let (heading, prompt) = wording(item);
    let mut title = format!("{heading}: {name}");
    chapter.heading = heading.into();
    chapter.text = format!(
        "{} in {}. This describes the source, not which downstream code can reach it.",
        item.title(),
        short(path)
    );
    chapter.facts.push(item.finding);
    let mut lead = match item.finding.claim {
        "declaration_added" => format!("The proposal declares {name} in {}.", short(path)),
        "declaration_removed" => {
            format!("The baseline declaration of {name} is no longer present in the same scope.")
        }
        "proposal_declaration_presence" => {
            format!("{name} appears in the proposed source. Its baseline counterpart is unknown.")
        }
        _ => format!("Compare the written contract for {name} before and after the change."),
    };
    let mut question = Question {
        title: format!("{prompt} {name}?"),
        reason: format!(
            "Inspect the declaration in {}. The comparison does not show downstream compilation results.",
            short(path)
        ),
        fact: Some(item.finding),
    };
    if let Some((param, contract)) = bound(&pair, item.name) {
        title = format!("A {contract} bound for {name}");
        chapter.heading = format!("{name} now takes a type parameter");
        chapter.text = format!(
            "The baseline declares a unit struct. The proposed type parameter {param} must satisfy {contract}. Code that constructed the bare unit value may need to change."
        );
        pair.sides[0].term = name.clone();
        pair.sides[0].detail = "A unit struct with no fields.".into();
        pair.sides[1].term = format!("{name}<{param}: {contract}>");
        pair.sides[1].detail = format!("The type parameter is bounded by {contract}.");
        lead = "The unit struct becomes a generic type.".into();
        question.title = format!("Which type will callers supply for {param}?");
        question.reason = format!(
            "Look for construction sites that used the bare {name} value. The new bound requires an implementation of {contract}."
        );
        if let Some(trait_item) = items.iter().find(|o| {
            o.kind == "trait_item"
                && o.name == contract
                && rank(o).is_some()
                && o.pin.is_some_and(|p| p.side == "after")
        }) {
            chapter.facts.push(trait_item.finding);
            chapter
                .text
                .push_str(&format!(" The proposal declares a trait named {contract}."));
        }
        let expected = format!("impl {}<{param}>", item.name);
        let mut ctors = items.iter().filter(|o| {
            o.kind == "function_item"
                && o.name == "new"
                && o.finding.claim == "declaration_added"
                && o.pin.is_some_and(|p| p.path == path)
                && o.scope == expected
        });
        if let (Some(ctor), None) = (ctors.next(), ctors.next()) {
            if let Some(pin) = ctor.pin {
                if let Some(source) = pairs::excerpt(review, pin) {
                    let signature = source
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .trim_end_matches([' ', '{'])
                        .trim();
                    if signature.contains(')') {
                        pair.sides[1].detail = short(signature);
                    }
                    chapter.text.push_str(
                        " The proposed implementation also defines a function named “new”.",
                    );
                    chapter.facts.push(ctor.finding);
                    pair.facts.push(ctor.finding);
                    pair.sides[1].related = Some((pin, source));
                }
            }
        }
    }
    Construction {
        title,
        lead,
        chapter,
        pair: Some(pair),
        question: Some(question),
        path: Some(path),
    }
}
