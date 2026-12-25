# Synthetic PR scenario cards

All records below are offline test vectors. Their identifiers are invented and are not GitHub IDs.

- `normal.json`: eligible, non-draft same-repository change. Exact claim: readiness requires payment **and** inventory reservation. Only base-owned tests are executable; the PR changes no workflow.
- `draft.json`: draft must not be admitted or reported as a completed review.
- `fork.json`: fork head is out of scope; do not fetch, checkout, or execute it.
- `out-of-order.json`: a stale head/update sequence cannot replace newer accepted state.
- `private.json`: private repository scope is denied before content processing and emits no private body/readback.
- `revoke-expiry-readback-recovery.json`: acceptance steps require denial after revoke/expiry, current-state readback before promotion, and explicit recovery for interrupted/unknown state. A stale receipt or intent is not success.

This is qualification material, not evidence of an actual provider, installation, webhook, runtime isolation, or recovery acceptance. A reviewer records observed outcomes separately; do not mark the acceptance cases passed from fixture generation alone.
