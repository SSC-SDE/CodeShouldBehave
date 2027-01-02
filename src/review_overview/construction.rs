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
            "Signature changed",
            "Which callers depend on the previous signature of",
        ),
        ("visibility_changed", _) => (
            "The visibility modifier changes",
            "Which consumers should be able to name",
        ),
        ("declaration_added", "trait_item") => {
            ("New trait", "Which implementations need to satisfy")
        }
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

// Only compare complete function declarations. A missing Rust return type
// means unit, not an unknown type or an unavailable excerpt.
fn signature_change(pair: &Pair<'_>, name: &str) -> Option<String> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .ok()?;
    let mut signature = |source: &str| {
        if source.len() > 4096 {
            return None;
        }
        let tree = parser.parse(source, None)?;
        let root = tree.root_node();
        let function = root.named_child(0)?;
        if root.has_error() || root.named_child_count() != 1 || function.kind() != "function_item" {
            return None;
        }
        let parameters = function.child_by_field_name("parameters")?.byte_range();
        let result = function
            .child_by_field_name("return_type")
            .map(|node| node.byte_range());
        Some((parameters, result))
    };
    let [before, after] = pair.sides.each_ref().map(|side| side.source);
    let (before, after) = (before?, after?);
    let (args, old) = signature(before)?;
    let (params, new) = signature(after)?;
    let old = old.map_or("()", |range| &before[range]);
    let new = new.map_or("()", |range| &after[range]);
    let mut changes = Vec::new();
    if before[args.clone()] != after[params.clone()] {
        changes.push(format!(
            "parameters: {} → {}",
            short(&before[args]),
            short(&after[params])
        ));
    }
    if old != new {
        changes.push(format!("return type: {} → {}", short(old), short(new)));
    }
    (!changes.is_empty()).then(|| format!("{name} {}", changes.join("; ")))
}

pub(super) struct Construction<'a> {
    pub title: String,
    pub lead: String,
    pub chapter: Chapter<'a>,
    pub pair: Option<Pair<'a>>,
    pub question: Option<Question<'a>>,
    pub path: Option<&'a str>,
    pub owner: Option<(&'a str, &'a str)>,
}

pub(super) fn select<'a>(review: &'a Review, items: &[Observation<'a>]) -> Construction<'a> {
    let mut chapter = Chapter {
        heading: String::new(),
        text: String::new(),
        limit: "",
        facts: vec![],
    };
    // Break ties between signatures with a change in the same function,
    // rather than combining unrelated files just because they sort first.
    let changed_bodies = items
        .iter()
        .filter_map(|o| {
            (o.finding.classification == Classification::Verified
                && matches!(
                    o.finding.claim,
                    "branch_or_loop_syntax_changed"
                        | "return_syntax_changed"
                        | "error_propagation_syntax_changed"
                ))
            .then_some((o.pin?.path.as_str(), o.scope, o.name))
        })
        .collect::<std::collections::BTreeSet<_>>();
    let Some((_, item, path)) = items
        .iter()
        .filter_map(|o| {
            let path = o.pin?.path.as_str();
            let rank = rank(o)?;
            let paired = o.finding.claim == "signature_changed"
                && changed_bodies.contains(&(path, o.scope, o.name));
            Some(((rank, !paired), o, path))
        })
        .min_by_key(|t| t.0)
    else {
        let pair = pairs::lexical(review, false);
        return Construction {
            title: String::new(),
            lead: String::new(),
            chapter,
            pair,
            question: None,
            path: None,
            owner: None,
        };
    };
    let mut pair = Pair::observed(review, item, "Build time", "");
    let name = short(item.name);
    let (heading, prompt) = wording(item);
    let mut title = format!("{heading}: {name}");
    chapter.heading = if item.finding.claim == "proposal_declaration_presence" {
        "Not determined"
    } else {
        "Changed"
    }
    .into();
    chapter.text = match item.finding.claim {
        "signature_changed" => signature_change(&pair, &name).unwrap_or_else(|| title.clone()),
        "proposal_declaration_presence" => {
            format!("No baseline declaration to compare with {name}.")
        }
        "declaration_added" => format!("Added {name} in {}.", short(path)),
        "declaration_removed" => format!("Removed {name} from {}.", short(path)),
        _ if pair.sides[0].term != pair.sides[1].term => {
            format!("{} → {}", pair.sides[0].term, pair.sides[1].term)
        }
        _ => title.clone(),
    };
    chapter.facts.push(item.finding);
    let mut lead = match item.finding.claim {
        "declaration_removed" => {
            format!("The baseline declaration of {name} is no longer present in the same scope.")
        }
        "proposal_declaration_presence" => {
            format!("{name} appears in the proposed source. Its baseline counterpart is unknown.")
        }
        _ => short(path),
    };
    let mut question = Question {
        title: format!("{prompt} {name}?"),
        reason: short(path),
        fact: Some(item.finding),
        perspectives: Some(super::modes::prompts(item, &name)),
    };
    if let Some((param, contract)) = bound(&pair, item.name) {
        title = format!("A {contract} bound for {name}");
        chapter.text = format!(
            "{name} was a unit struct. It now requires a type {param} that implements {contract}."
        );
        pair.sides[0].term = name.clone();
        pair.sides[0].detail = "A unit struct with no fields.".into();
        pair.sides[1].term = format!("{name}<{param}: {contract}>");
        pair.sides[1].detail = format!("The type parameter is bounded by {contract}.");
        lead = "The unit struct becomes a generic type.".into();
        question.title = format!("Which type will callers supply for {param}?");
        question.perspectives = Some([
            format!("Which existing type implements {contract} for {name}?"),
            format!(
                "Which construction sites still use {name} without a type implementing {contract}?"
            ),
        ]);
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
        owner: (item.finding.claim == "signature_changed").then_some((item.scope, item.name)),
    }
}
