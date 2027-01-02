//! Explain a string check only when the proposal supplies the import,
//! module, and complete predicate body. A similar name alone is not enough.
use super::{
    direction::Observation,
    pairs::{self, Pair},
};
use crate::{
    Review,
    findings::{Classification, Evidence},
};

fn ident(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn nonblank(source: &str, name: &str) -> bool {
    let source = source.trim();
    let function = ["pub(super) fn ", "pub(crate) fn ", "pub fn ", "fn "]
        .iter()
        .find_map(|prefix| source.strip_prefix(prefix));
    let Some((arg, rest)) = function
        .and_then(|s| s.strip_prefix(name))
        .and_then(|s| s.strip_prefix('('))
        .and_then(|s| s.split_once(':'))
    else {
        return false;
    };
    if !ident(arg) || rest.len() > 256 {
        return false;
    }
    let body: String = rest.split_whitespace().collect();
    body == format!("&str)->bool{{!{arg}.trim().is_empty()}}")
}

pub(super) fn blank_input<'a>(
    review: &'a Review,
    items: &[Observation<'a>],
    signature: &Pair<'a>,
    condition: &str,
) -> Option<(&'a Evidence, &'a str)> {
    let (check, arg) = condition
        .strip_prefix('!')?
        .strip_suffix(')')?
        .split_once('(')?;
    if !ident(check) || !ident(arg) {
        return None;
    }
    let after = &signature.sides[1];
    let path = &after.pin?.path;
    let dir = std::path::Path::new(path).parent()?;
    let header = after.source?.split_once('{')?.0;
    let params = header.split_once('(')?.1.split_once(')')?.0;
    if !params.split(',').any(|p| {
        p.trim()
            .split_once(':')
            .is_some_and(|(key, ty)| key == arg && ty.trim() == "&str")
    }) {
        return None;
    }
    let mut imports = items.iter().filter_map(|o| {
        let pin = o.pin?;
        if o.kind != "use_declaration"
            || pin.side != "after"
            || &pin.path != path
            || o.finding.classification != Classification::Verified
            || !o.scope.is_empty()
        {
            return None;
        }
        let (module, symbol) = o.name.strip_prefix("crate::")?.split_once("::")?;
        (symbol == check && ident(module)).then_some(module)
    });
    let module = imports.next()?;
    if imports.next().is_some() {
        return None;
    }
    let module_file = dir.join(format!("{module}.rs"));
    let main = dir.join("main.rs");
    let lib = dir.join("lib.rs");
    let declaration = format!("mod {module};");
    if !items.iter().any(|o| {
        o.kind == "mod_item"
            && o.name == module
            && o.scope.is_empty()
            && o.pin.is_some_and(|p| {
                p.side == "after"
                    && (std::path::Path::new(&p.path) == main
                        || std::path::Path::new(&p.path) == lib)
                    && pairs::excerpt(review, p) == Some(declaration.as_str())
            })
    }) {
        return None;
    }
    let mut definitions = items.iter().filter(|o| {
        matches!(
            o.finding.claim,
            "declaration_added" | "proposal_declaration_presence"
        ) && o.kind == "function_item"
            && o.name == check
            && o.scope.is_empty()
            && o.pin
                .is_some_and(|p| p.side == "after" && std::path::Path::new(&p.path) == module_file)
    });
    let pin = definitions.next()?.pin?;
    if definitions.next().is_some() {
        return None;
    }
    let caller = after.pin?;
    if !items.iter().any(|o| {
        o.finding.claim == "name_only_candidate"
            && o.name == check
            && o.finding.evidence.contains(pin)
            && o.pin.is_some_and(|p| {
                p.side == "after"
                    && p.path == caller.path
                    && p.blob == caller.blob
                    && p.range[..2] >= caller.range[..2]
                    && p.range[2..] <= caller.range[2..]
            })
    }) {
        return None;
    }
    let source = pairs::excerpt(review, pin)?;
    nonblank(source, check).then_some((pin, source))
}

#[cfg(test)]
mod tests {
    use super::nonblank;

    #[test]
    fn names_do_not_prove_blank_input_semantics() {
        assert!(nonblank(
            "pub fn valid(s: &str) -> bool { !s.trim().is_empty() }",
            "valid"
        ));
        for other in [
            "s.trim().is_empty()",
            "!s.is_empty()",
            "!other.trim().is_empty()",
            "!s.trim().is_empty() || bypass()",
        ] {
            assert!(!nonblank(
                &format!("fn valid(s: &str) -> bool {{ {other} }}"),
                "valid"
            ));
        }
    }
}
