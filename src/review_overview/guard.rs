//! Describe a simple early return from the exact proposed Rust excerpt.
use tree_sitter::{Node, Parser};

pub(super) fn early_return(source: &str) -> Option<(&str, &str)> {
    if source.len() > 1200 {
        return None;
    }
    const PREFIX: &str = "fn review_guard() {";
    let wrapped = format!("{PREFIX}{source}}}");
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .ok()?;
    let tree = parser.parse(&wrapped, None)?;
    let root = tree.root_node();
    if root.has_error() || root.named_child_count() != 1 {
        return None;
    }
    let body = root.named_child(0)?.child_by_field_name("body")?;
    if body.named_child_count() != 1 {
        return None;
    }
    let guard = expression(body.named_child(0)?)?;
    if guard.kind() != "if_expression" || guard.child_by_field_name("alternative").is_some() {
        return None;
    }
    let condition = guard.child_by_field_name("condition")?;
    if matches!(condition.kind(), "let_condition" | "let_chain") {
        return None;
    }
    let consequence = guard.child_by_field_name("consequence")?;
    if consequence.named_child_count() != 1 {
        return None;
    }
    let exit = expression(consequence.named_child(0)?)?;
    if exit.kind() != "return_expression" {
        return None;
    }
    let compact = |node: Node<'_>| {
        let start = node.start_byte().checked_sub(PREFIX.len())?;
        let end = node.end_byte().checked_sub(PREFIX.len())?;
        let text = source.get(start..end)?;
        (text.len() <= 72 && !text.chars().any(char::is_control)).then_some(text)
    };
    if exit.named_child_count() != 1 || exit.named_child(0)?.is_extra() {
        return None;
    }
    Some((compact(condition)?, compact(exit.named_child(0)?)?))
}

fn expression(node: Node<'_>) -> Option<Node<'_>> {
    if node.kind() == "expression_statement" {
        node.named_child(0)
    } else {
        Some(node)
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct Call<'a> {
    pub expression: &'a str,
    pub target: &'a str,
    pub returns: [Option<&'a str>; 2],
}

pub(super) struct Sequence<'a> {
    pub call: Call<'a>,
    pub entry: &'a str,
    pub condition: &'a str,
    pub exit: &'a str,
    pub blank: bool,
}

// Compare the first statements of the paired declarations, not arbitrary
// occurrences of a call elsewhere in the file or inside a nested block.
pub(super) fn guarded_call<'a>(before: &'a str, after: &'a str, guard: &str) -> Option<Call<'a>> {
    if before.len().max(after.len()) > 4096 {
        return None;
    }
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .ok()?;
    let mut read = |source: &'a str, proposed: bool| {
        let tree = parser.parse(source, None)?;
        let root = tree.root_node();
        let function = root.named_child(0)?;
        if root.has_error() || root.named_child_count() != 1 || function.kind() != "function_item" {
            return None;
        }
        let body = function.child_by_field_name("body")?;
        if proposed && source.get(expression(body.named_child(0)?)?.byte_range())? != guard {
            return None;
        }
        let call = expression(body.named_child(usize::from(proposed))?)?;
        if call.kind() != "call_expression" {
            return None;
        }
        let target = call.child_by_field_name("function")?;
        let name = match target.kind() {
            "identifier" => target,
            "field_expression" => target.child_by_field_name("field")?,
            _ => return None,
        };
        let text = source.get(call.byte_range())?;
        // Don't draw a return through unexamined statements or a tail call.
        let next = usize::from(proposed) + 1;
        let result = match body.named_child_count() - next {
            0 if body.named_child(next - 1)?.kind() == "expression_statement"
                && function.child_by_field_name("return_type").is_none() =>
            {
                Some("()")
            }
            1 => source
                .get(body.named_child(next)?.byte_range())
                .filter(|s| matches!(*s, "true" | "false" | "Ok(())" | "()")),
            _ => None,
        };
        (text.len() <= 72 && !text.chars().any(char::is_control)).then_some((
            text,
            source.get(name.byte_range())?,
            result,
        ))
    };
    let old = read(before, false)?;
    let new = read(after, true)?;
    (old.0 == new.0 && old.1 == new.1).then_some(Call {
        expression: new.0,
        target: new.1,
        returns: [old.2, new.2],
    })
}

#[cfg(test)]
mod tests {
    use super::{early_return, guarded_call};

    #[test]
    fn only_describes_a_guard_before_the_same_direct_call() {
        let before = "fn send() { queue.push(x); }";
        let guard = "if blocked { return error; }";
        let after = "fn send() { if blocked { return error; } queue.push(x); }";
        let call = guarded_call(before, after, guard).unwrap();
        assert_eq!((call.expression, call.target), ("queue.push(x)", "push"));
        assert_eq!(call.returns, [Some("()"), Some("()")]);
        let extra = "fn send() { if blocked { return error; } queue.push(x); cleanup(); }";
        assert_eq!(guarded_call(before, extra, guard).unwrap().returns[1], None);
        for other in [
            "fn send() { queue.push(x); if blocked { return error; } }",
            "fn send() { if blocked { return error; } other.push(x); }",
            "fn send() { if blocked { return error; } if ok { queue.push(x); } }",
        ] {
            assert_eq!(guarded_call(before, other, guard), None);
        }
    }

    #[test]
    fn describes_only_a_direct_conditional_return() {
        assert_eq!(
            early_return("if !accepts_order(order) { return Err(BlankOrder); }"),
            Some(("!accepts_order(order)", "Err(BlankOrder)"))
        );
        for example in [
            "if allowed { if retry { return Err(Failed); } }",
            "if let Some(x) = value { return x; }",
            "if invalid { cleanup(); return Err(Failed); }",
            "if invalid { return Err(Failed); } save();",
            "if invalid { return; }",
            "if invalid { return /* not a value */; }",
            "if invalid { return error; } else { retry(); }",
        ] {
            assert_eq!(early_return(example), None, "{example}");
        }
    }
}
