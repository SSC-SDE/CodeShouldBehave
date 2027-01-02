//! Alternative review questions, never alternative findings or verdicts.
use super::direction::Observation;

pub(super) fn prompts(item: &Observation<'_>, name: &str) -> [String; 2] {
    match item.finding.claim {
        "signature_changed" => [
            format!("How does a caller use the new {name} signature?"),
            format!("Which calls still rely on the old arguments or return type of {name}?"),
        ],
        "visibility_changed" => [
            format!("Can the intended callers access {name}?"),
            format!("Could the new visibility expose {name} or block an existing caller?"),
        ],
        "declaration_removed" => [
            format!("What replaces {name} for its former users?"),
            format!("Do any imports or references still depend on {name}?"),
        ],
        "declaration_added" if item.kind == "trait_item" => [
            format!("Which implementation can use {name} without changing its behavior?"),
            format!("Which implementation might not satisfy {name}?"),
        ],
        "declaration_added" => [
            format!("Where is the new {name} declaration used?"),
            format!("Could {name} conflict with an existing declaration or import?"),
        ],
        "proposal_declaration_presence" => [
            format!("Which part of the proposal uses {name}?"),
            format!("Could {name} already exist in an unexamined part of the baseline?"),
        ],
        "error_propagation_syntax_changed" => [
            format!("When the operation succeeds, what does {name} do next?"),
            format!("If ? returns early from {name}, which steps are skipped?"),
        ],
        "return_syntax_changed" => [
            format!("Which input produces the expected return value from {name}?"),
            format!("Could {name} return before a required step completes?"),
        ],
        "branch_or_loop_syntax_changed" => [
            format!("Which input follows the intended path through {name}?"),
            format!("Which boundary input could take the wrong path through {name}?"),
        ],
        "local_call_added" => [
            format!("What should the new call to {name} accomplish?"),
            format!("Could the new call to {name} repeat work already done by the caller?"),
        ],
        "local_call_removed" => [
            format!("Which path now handles the work previously done by {name}?"),
            format!("Could removing the call to {name} skip a required step?"),
        ],
        "local_call_observed" | "flow_construct_observed" => [
            format!("Which input should reach {name} in the proposal?"),
            format!("What could prevent execution from reaching {name}?"),
        ],
        _ => [
            format!("Which existing uses fit the new shape of {name}?"),
            format!("Which uses of {name} still depend on its previous shape?"),
        ],
    }
}
