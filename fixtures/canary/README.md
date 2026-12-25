# Synthetic public canary

This repository is generated locally by `scripts/prepare_public_canary.py` for offline qualification. Use a destination outside the CodeShouldBehave checkout, for example: `python3 scripts/prepare_public_canary.py /tmp/csb-public-canary`. All names, code, commits, pull requests, actors, and evidence are fictional and synthetic. It is not a GitHub repository and has no remote, Actions workflows, credentials, network calls, or Marketplace integration.

## Exact normal-change claim

`order_is_ready(paid, inventory_reserved)` is true **if and only if both inputs are true**. The scenario's normal change has a focused Rust integration test covering all four input combinations. Reproduce locally with `cargo test --offline` after local qualification; this fixture has no third-party dependencies.

## Scenarios

See `scenarios/README.md` and the JSON scenario records. The records model a normal PR and negative draft, fork, out-of-order, and private-scope attempts, followed by revoke/expiry/readback/recovery acceptance cases. They are test vectors, not actual GitHub events or proof of hosted behavior. Git refs are local scenario evidence only. Fork ownership is represented as metadata; no fork or remote exists.

The generator writes `.git/csb-fixture/CANARY-SHA256SUMS` for the immutable fixture inputs and `.git/csb-fixture/canary-manifest.json` for deterministic commit/ref IDs. They stay out of the published work tree. Pins identify these local bytes only; they are not release-signing, hosted runtime, provider, or attestation evidence.

## Safety

Do not add Actions/workflow files, install an App, connect a remote, run PR-supplied commands, publish artifacts, or treat this directory as a production integration. Git operations are confined to the generated destination.
