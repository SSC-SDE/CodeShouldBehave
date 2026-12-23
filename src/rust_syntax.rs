//! Resolve only explicit `self::name` / `self::inline_module::name` calls to
//! unique, non-generic free functions written in the same parsed file. No
//! compiler, Cargo graph, cfg evaluation, alias, macro, or type inference.
use super::{ParsedFile, SyntaxObservation, SyntaxSymbol, span, text};
use sha2::{Digest, Sha256};
use tree_sitter::Node;

pub(super) fn declaration(
    path: &str,
    source: &[u8],
    node: Node<'_>,
    scope: &[String],
) -> Result<Option<SyntaxSymbol>, String> {
    let kind = node.kind();
    let name = match kind {
        "function_item"
        | "function_signature_item"
        | "struct_item"
        | "enum_item"
        | "trait_item"
        | "type_item"
        | "const_item"
        | "mod_item" => {
            let Some(name) = node.child_by_field_name("name") else {
                return Ok(None);
            };
            text(source, name)?.to_owned()
        }
        "impl_item" => {
            let Some(ty) = node.child_by_field_name("type") else {
                return Ok(None);
            };
            let ty = text(source, ty)?;
            if let Some(trait_node) = node.child_by_field_name("trait") {
                format!("impl {} for {ty}", text(source, trait_node)?)
            } else {
                format!("impl {ty}")
            }
        }
        "use_declaration" => {
            let Some(arg) = node.child_by_field_name("argument") else {
                return Ok(None);
            };
            let written = text(source, arg)?;
            if written.len() <= 256 {
                written.to_owned()
            } else {
                fingerprint(written.as_bytes())
            }
        }
        _ => return Ok(None),
    };
    let mut cursor = node.walk();
    let modifier = node
        .named_children(&mut cursor)
        .find(|n| n.kind() == "visibility_modifier");
    let visibility = modifier
        .map(|n| text(source, n))
        .transpose()?
        .unwrap_or("")
        .to_owned();
    let start = modifier.map_or(node.start_byte(), |n| n.end_byte());
    let module_body_bounded = kind == "mod_item" && node.end_byte() - node.start_byte() <= 8192;
    let end = if !module_body_bounded
        && matches!(
            kind,
            "function_item" | "trait_item" | "mod_item" | "impl_item"
        ) {
        node.child_by_field_name("body")
            .map_or(node.end_byte(), |body| body.start_byte())
    } else {
        node.end_byte()
    };
    let correspondence_key = identity(path, &scope.join("::"), kind, &name);
    Ok(Some(SyntaxSymbol {
        stable_key: format!(
            "{correspondence_key}:{}:{}",
            node.start_position().row,
            node.start_position().column
        ),
        correspondence_key,
        kind: kind.into(),
        name,
        visibility,
        shape: fingerprint(source[start..end].trim_ascii()),
        span: span(node.start_position(), node.end_position()),
    }))
}

fn identity(path: &str, scope: &str, kind: &str, name: &str) -> String {
    format!("{path}:{scope}:{kind}:{name}")
}

fn fingerprint(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join("")
}

pub(super) fn observe(
    path: &str,
    source: &[u8],
    node: Node<'_>,
    owner: &str,
    parsed: &mut ParsedFile,
) -> Result<(), String> {
    let mut kind = node.kind();
    let mut value: String;
    let mut target = String::new();
    match kind {
        "if_expression"
        | "match_expression"
        | "match_pattern"
        | "while_expression"
        | "for_expression"
        | "loop_expression"
        | "break_expression"
        | "continue_expression"
        | "return_expression"
        | "try_expression"
            if !owner.is_empty() =>
        {
            let end = match kind {
                "if_expression" => node.child_by_field_name("consequence"),
                "while_expression" | "for_expression" | "loop_expression" | "match_expression" => {
                    node.child_by_field_name("body")
                }
                _ => None,
            }
            .map_or(node.end_byte(), |n| n.start_byte());
            // Bound work for deeply nested constructs. Do not compare partial digests.
            if end - node.start_byte() > 8192 {
                kind = "unsupported";
                value = "Control construct exceeds the observation limit".into();
            } else {
                value = fingerprint(source[node.start_byte()..end].trim_ascii_end());
                if kind == "if_expression" && node.child_by_field_name("alternative").is_some() {
                    value.push_str(":else");
                }
            }
        }
        "call_expression" if !owner.is_empty() => {
            let Some(callee) = node.child_by_field_name("function") else {
                return Ok(());
            };
            let mut pieces = Vec::new();
            if !self_path(source, callee, &mut pieces) || pieces.is_empty() {
                return Ok(()); // Legacy name candidates remain explicitly unbound.
            }
            kind = "local_call";
            value = pieces.join("::");
            if let Some(bound) = resolve(path, source, node, &pieces)? {
                target = bound;
            }
        }
        "mod_item" if node.end_byte() - node.start_byte() > 8192 => {
            value = "Inline module exceeds the comparison limit".into();
            kind = "unsupported";
        }
        "macro_invocation"
        | "macro_definition"
        | "generic_function"
        | "dynamic_type"
        | "attribute_item"
        | "inner_attribute_item" => {
            value = kind.into();
            kind = "unsupported";
        }
        _ => return Ok(()),
    }
    parsed.observations.push(SyntaxObservation {
        kind: kind.into(),
        owner: owner.into(),
        value,
        target,
        span: span(node.start_position(), node.end_position()),
    });
    Ok(())
}

// Structural path only; comments/whitespace are not part of path identity.
fn self_path<'a>(source: &'a [u8], node: Node<'_>, pieces: &mut Vec<&'a str>) -> bool {
    fn collect<'a>(
        source: &'a [u8],
        node: Node<'_>,
        pieces: &mut Vec<&'a str>,
        budget: usize,
    ) -> bool {
        if node.kind() == "self" {
            return true;
        }
        if budget == 0 || node.kind() != "scoped_identifier" {
            return false;
        }
        let (Some(prefix), Some(name)) = (
            node.child_by_field_name("path"),
            node.child_by_field_name("name"),
        ) else {
            return false;
        };
        if name.kind() != "identifier" || !collect(source, prefix, pieces, budget - 1) {
            return false;
        }
        let Ok(name) = text(source, name) else {
            return false;
        };
        // Raw identifiers require normalized namespace collision checks. Abstain.
        if name.starts_with("r#") {
            return false;
        }
        pieces.push(name);
        true
    }
    collect(source, node, pieces, 16)
}

fn resolve(
    path: &str,
    source: &[u8],
    call: Node<'_>,
    pieces: &[&str],
) -> Result<Option<String>, String> {
    let mut function = call;
    loop {
        let Some(parent) = function.parent() else {
            return Ok(None);
        };
        function = parent;
        match function.kind() {
            "function_item" => break,
            "closure_expression" | "async_block" | "const_block" | "macro_invocation"
            | "mod_item" | "const_item" | "static_item" | "impl_item" | "trait_item" => {
                return Ok(None);
            }
            _ => {}
        }
    }
    let (Some(mut scope), Some(name)) = (function.parent(), function.child_by_field_name("name"))
    else {
        return Ok(None);
    };
    if function.child_by_field_name("type_parameters").is_some()
        || member(source, scope, text(source, name)?)? != Some(function)
    {
        return Ok(None);
    }
    let mut modules = Vec::new();
    let mut ancestor = scope;
    while ancestor.kind() != "source_file" {
        let Some(module) = ancestor.parent().filter(|n| n.kind() == "mod_item") else {
            return Ok(None);
        };
        let (Some(parent), Some(name)) = (module.parent(), module.child_by_field_name("name"))
        else {
            return Ok(None);
        };
        let name = text(source, name)?;
        if member(source, parent, name)? != Some(module) {
            return Ok(None);
        }
        modules.push(name);
        ancestor = parent;
    }
    modules.reverse();
    let Some((name, parents)) = pieces.split_last() else {
        return Ok(None);
    };
    for (i, name) in parents.iter().enumerate() {
        let Some(module) = member(source, scope, name)?.filter(|n| n.kind() == "mod_item") else {
            return Ok(None);
        };
        if i != 0 && !written_pub(source, module) {
            return Ok(None);
        }
        let Some(body) = module.child_by_field_name("body") else {
            return Ok(None);
        };
        modules.push(name);
        scope = body;
    }
    let Some(target) = member(source, scope, name)?.filter(|n| n.kind() == "function_item") else {
        return Ok(None);
    };
    if target.child_by_field_name("type_parameters").is_some() {
        return Ok(None);
    }
    // Beyond the immediately enclosing module, require literal `pub`; do not
    // evaluate restricted visibility or re-exports.
    if !parents.is_empty() && !written_pub(source, target) {
        return Ok(None);
    }
    Ok(Some(identity(
        path,
        &modules.join("::"),
        "function_item",
        name,
    )))
}

fn written_pub(source: &[u8], node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .any(|n| n.kind() == "visibility_modifier" && text(source, n) == Ok("pub"))
}

// No alias, cfg, macro expansion, external namespace, duplicates, or scan
// beyond 128 siblings: the model abstains instead of trying harder.
fn member<'tree>(
    source: &[u8],
    scope: Node<'tree>,
    name: &str,
) -> Result<Option<Node<'tree>>, String> {
    if !matches!(scope.kind(), "source_file" | "declaration_list")
        || scope.named_child_count() > 128
    {
        return Ok(None);
    }
    let mut found = None;
    let mut cursor = scope.walk();
    for node in scope.named_children(&mut cursor) {
        if matches!(
            node.kind(),
            "attribute_item"
                | "inner_attribute_item"
                | "macro_invocation"
                | "macro_definition"
                | "use_declaration"
                | "extern_crate_declaration"
                | "foreign_mod_item"
        ) {
            return Ok(None);
        }
        if let Some(item) = node.child_by_field_name("name") {
            let item = text(source, item)?;
            if item == name || item.strip_prefix("r#") == Some(name) {
                if found.is_some() || item != name {
                    return Ok(None);
                }
                found = Some(node);
            }
        }
    }
    Ok(found)
}
