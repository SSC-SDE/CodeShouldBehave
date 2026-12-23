use super::direction::Observation;
use crate::{
    Review,
    findings::{Evidence, Finding},
};

pub(super) fn short(text: &str) -> String {
    match text.char_indices().nth(100) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

pub(super) fn preview(source: &str) -> String {
    match source.char_indices().nth(1200) {
        Some((end, _)) => format!("{}…", &source[..end]),
        None => source.to_owned(),
    }
}

// Evidence columns count bytes, not characters. Never substitute an adjacent
// line, the other revision, or the candidate definition for a missing excerpt.
pub(super) fn excerpt<'a>(review: &'a Review, pin: &Evidence) -> Option<&'a str> {
    let [start, col, end, last] = pin.range;
    if col == 0 || end.checked_sub(start)? > 40 {
        return None;
    }
    let file = review.files.iter().find(|f| f.path == pin.path)?;
    let (flow, nodes, commit) = if pin.side == "before" {
        (&file.before, &review.architecture.before, &review.base)
    } else {
        (&file.after, &review.architecture.after, &review.head)
    };
    if pin.commit != *commit
        || !nodes
            .iter()
            .any(|n| n.path == pin.path && n.oid == pin.blob)
    {
        return None;
    }
    let base = if start == 1 {
        0
    } else {
        flow.source
            .match_indices('\n')
            .nth(start.checked_sub(2)?)?
            .0
            + 1
    };
    let mut lines = flow.source[base..].split_inclusive('\n');
    let first = lines.next()?;
    let mut offset = 0;
    let mut line = first;
    for _ in start..end {
        offset += line.len();
        line = lines.next()?;
    }
    let from = col.checked_sub(1)?;
    let to = last.checked_sub(1)?;
    if from > first.len() || to > line.len() {
        return None;
    }
    flow.source.get(base + from..base + offset + to)
}

pub(super) struct Cell<'a> {
    pub term: String,
    pub detail: String,
    pub source: Option<&'a str>,
    pub pin: Option<&'a Evidence>,
    pub related: Option<(&'a Evidence, &'a str)>,
}

impl<'a> Cell<'a> {
    pub fn new(term: &str, detail: &str) -> Self {
        Self {
            term: short(term),
            detail: short(detail),
            source: None,
            pin: None,
            related: None,
        }
    }

    pub fn pinned(review: &'a Review, pin: &'a Evidence, fallback: &str) -> Self {
        let source = excerpt(review, pin);
        let first = source
            .and_then(|s| s.lines().next())
            .unwrap_or(fallback)
            .trim();
        Self {
            term: short(first),
            detail: String::new(),
            source,
            pin: Some(pin),
            related: None,
        }
    }
}

pub(super) struct Pair<'a> {
    pub label: &'static str,
    pub sides: [Cell<'a>; 2],
    pub facts: Vec<&'a Finding>,
    pub note: &'static str,
    pub preview: Option<usize>,
}

impl<'a> Pair<'a> {
    pub fn observed(
        review: &'a Review,
        item: &Observation<'a>,
        label: &'static str,
        note: &'static str,
    ) -> Self {
        let sides = ["before", "after"].map(|side| {
            let pins = &item.finding.evidence;
            let pin = pins
                .iter()
                .find(|p| p.side == side && p.symbol.starts_with("self::"))
                .or_else(|| pins.iter().find(|p| p.side == side));
            match pin {
                Some(pin) => Cell::pinned(review, pin, item.name),
                None => Cell::new(
                    match (side, item.finding.claim) {
                        ("before", "declaration_added") | ("after", "declaration_removed") => {
                            "Not declared here"
                        }
                        _ => "Not established",
                    },
                    "",
                ),
            }
        });
        Self {
            label,
            sides,
            facts: vec![item.finding],
            note,
            preview: None,
        }
    }
}

// Pair only two uniquely named enclosing declarations in the same file. This
// is visual correspondence, not a new finding about method identity or dispatch.
fn owner<'a>(review: &'a Review, pin: &Evidence) -> Option<&'a str> {
    let nodes = if pin.side == "before" {
        &review.architecture.before
    } else {
        &review.architecture.after
    };
    let node = nodes
        .iter()
        .find(|n| n.path == pin.path && n.oid == pin.blob)?;
    let [line, col, end, last] = pin.range;
    let functions = node.symbols.iter().filter(|s| s.kind == "function_item");
    let mut surrounding = functions.clone().filter(|s| {
        (s.span.start_line, s.span.start_column) <= (line, col)
            && (end, last) <= (s.span.end_line, s.span.end_column)
    });
    let name = surrounding.next()?.name.as_str();
    (surrounding.next().is_none() && functions.filter(|s| s.name == name).count() == 1)
        .then_some(name)
}

pub(super) fn calls<'a>(
    review: &'a Review,
    items: &[Observation<'a>],
    preferred: Option<&str>,
) -> Option<(Pair<'a>, Option<Pair<'a>>)> {
    let mut sites = std::collections::BTreeMap::<_, [Vec<_>; 2]>::new();
    for item in items.iter().filter(|item| item.unbound()) {
        let Some(pin) = item.pin else { continue };
        if item.finding.evidence.iter().any(|p| p.side != pin.side)
            || !review.files.iter().any(|f| f.path == pin.path)
        {
            continue;
        }
        sites.entry(pin.path.as_str()).or_default()[usize::from(pin.side == "after")]
            .push((item.finding, pin));
    }
    let (_, slots) = sites.into_iter().min_by_key(|(path, sides)| {
        (
            Some(*path) != preferred,
            sides.iter().any(|v| v.len() != 1),
            *path,
        )
    })?;
    let mut calls = Pair {
        label: "Runtime · written call",
        sides: ["before", "after"].map(|_| Cell::new("No paired call shown", "")),
        facts: vec![],
        note: "Call text does not establish a target or an execution path.",
        preview: None,
    };
    let mut targets = Pair {
        label: "Candidate declaration",
        sides: ["before", "after"].map(|_| Cell::new("Not resolved", "")),
        facts: vec![],
        note: "These are name matches, not proof that either method runs.",
        preview: None,
    };
    let mut first_owner = None;
    for (i, slot) in slots.iter().enumerate() {
        let Some(&(fact, pin)) = slot.first() else {
            continue;
        };
        let name = owner(review, pin);
        if !calls.facts.is_empty()
            && (name.is_none() || name != first_owner || slot.len() != 1 || slots[0].len() != 1)
        {
            continue;
        }
        first_owner = name;
        let mut call = Cell::pinned(review, pin, &pin.symbol);
        if let Some(name) = name {
            call.detail = std::mem::replace(&mut call.term, short(name));
        }
        calls.sides[i] = call;
        calls.facts.push(fact);
        if fact.claim == "name_only_candidate" {
            if let Some(target) = fact.evidence.iter().find(|p| *p != pin) {
                let mut cell = Cell::pinned(review, target, &pin.symbol);
                if let Some(body) = cell.source.and_then(simple_body) {
                    cell.term = short(&pin.symbol);
                    cell.detail = short(body);
                }
                targets.sides[i] = cell;
                targets.facts.push(fact);
            }
        }
    }
    let candidate = (!targets.facts.is_empty()).then_some(targets);
    Some((calls, candidate))
}

fn simple_body(source: &str) -> Option<&str> {
    let (header, body) = source.split_once('{')?;
    if !header.starts_with("fn ") && !header.contains(" fn ") {
        return None;
    }
    let body = body.strip_suffix('}')?.trim();
    (!body.is_empty() && body.len() <= 80 && !body.contains(['{', '}', '\n', ';'])).then_some(body)
}

pub(super) fn lexical(review: &Review, behavior: bool) -> Option<Pair<'_>> {
    for (index, file) in review.files.iter().enumerate() {
        if file.path.ends_with(".rs") || !file.before.supported || !file.after.supported {
            continue;
        }
        let [before, after] = if behavior {
            [&file.before.calls, &file.after.calls]
        } else {
            [&file.before.imports, &file.after.imports]
        };
        if before == after {
            continue;
        }
        let sides = [(before, after), (after, before)].map(|(names, other)| {
            Cell::new(
                names
                    .difference(other)
                    .next()
                    .map_or("No distinct name shown", String::as_str),
                &file.path,
            )
        });
        return Some(Pair {
            label: if behavior {
                "Lexical call name"
            } else {
                "Lexical import"
            },
            sides,
            facts: vec![],
            preview: Some(index),
            note: "Lexical highlights only. Names do not establish dependencies or execution.",
        });
    }
    None
}
