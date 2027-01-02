# Changelog

## Interactive reviews · v0.2.0-rc.6

- [Linux CLI and Docker](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/v0.2.0-rc.6) show supported before/after sequences, review questions, build-time and runtime changes, and coverage. Docker `latest` points to the RC6 multi-platform image.
- The [separately versioned Action](https://github.com/SSC-SDE/CodeShouldBehave-Action/releases/tag/v0.2.1) shows verified sequences inline in GitHub Checks.
- The [homepage](https://ssc-sde.github.io/CodeShouldBehave/) now serves a synthetic demo. The public workspace and historical report URLs have been retired.

## Earlier development notes: local CLI and container

- Add `csb review`, `serve`, `verify`, `version` and `help` as a network-free,
  exact-commit review path with a self-contained site and a content-addressed
  manifest.
- Reject symbolic refs, abbreviated IDs, non-commit objects and non-empty
  outputs. Accept an existing empty output directory so container bind mounts
  work.
- Add a multi-stage container, a GHCR publish workflow and copy-ready GitHub
  Actions, GitLab CI and Bitbucket Pipelines templates.
- Verify the generated manifest in the GitHub Actions template and add an
  optional companion workflow that deploys the report to the adopter's own
  GitHub Pages when `CSB_PAGES=true`. Pages holds only the latest report and
  nothing is committed to the repository.
- Add `csb review --design auto` for provisional HLD/LLD derived from the
  committed Cargo workspace, plus `--design-context` for a confirmed context.
  Provisional boundaries, assertions and gaps are labeled in the artifact and
  report; the default remains `--design off`.
- Add `csb explain` for advisory, citation-checked AI explanations over a
  verified review, using local Ollama or any OpenAI-compatible endpoint.
  Preview is the default; `--send` is explicit; the deterministic report is
  never modified. `docs/AI_USAGE.md` documents keys, privacy and limits.
- Enrich `csb explain` with LLD evidence: the most specific declaration body
  from retained syntax inputs and deterministic lexical call observations.
  Evidence keeps its `source_kind` (`hld`, `lld_body`, `lld_calls`) and the same
  16-span/16 KiB cap; HLD text is never duplicated.
- Add component and caller context to `csb explain`: `--component <id>` (or
  `--boundary component:<id>`) aggregates changed contracts, relations,
  possible impacts and retained declarations, while lexical caller candidates
  use `source_kind: "call_candidate"` and never imply a resolved call graph.
  Add `--list` for deterministic boundary discovery without a provider.
  Explanation rule version is now `csb-explain-v2`.
- Raise the explanation output budget to 1024 tokens and report truncated
  provider output as `provider_output_truncated` instead of invalid JSON.
- Tighten the explanation schema and prompt to five concise claims/questions.
  Unresolved “uncertain” boundaries must return no claims and receive a neutral
  deterministic headline; asserted claims fail with `model_invalid_certainty`.
- Add a first-party composite GitHub Action that runs the pinned image,
  verifies the report, posts one PR summary comment, uploads the artifact and
  reports complete/incomplete coverage separately.
- Pin every adoption CI template to the immutable `v0.6.0` image digest; the
  GitHub template now uses the action instead of a mutable `:latest` tag.
- Make the README action-first for the GitHub Marketplace listing: one-line
  workflow, proof links, supported scope and explicit limits above project status.
- Add three pinned public-repository case studies for `fd`, `thiserror` and
  `ripgrep`, with verified report archives and exact commits.
- Add the `v1` convenience action tag and document immutable SHA pinning for
  production workflows.
- Publish the interactive report to GitHub Pages from the action and link it at
  the top of the PR comment, with an artifact fallback when Pages is unavailable.
- Put the local CLI/container path on the landing page and document it in
  `docs/CLI_USAGE.md`.

## Unreleased: minimal Focus review

- Refine HLD into the approved wide canvas with concise labels, Standard
  typography and on-demand evidence.
- Lead LLD with implementation flow and open a scoped Unified/Split source diff
  on selection, preserving exact snapshot identity and correspondence safeguards.
- Animate the existing Moria backdrop subtly, with Live/Still/Off controls,
  reduced-motion support and hidden-tab pausing.
- Preserve Standard/Ring presentation and HLD-first PR check entry.

## Unreleased: HLD-first PR check entry

- Open Architecture check reports in Focus HLD rather than forcing LLD.
- Keep exact review/bundle identity and explicit LLD navigation unchanged.
- Reject stale LLD entry links during check delivery readback so repair remains pending.
- Preserve Standard Ring and Focus Moria artwork and all presentation decisions.

## Unreleased: Standard Character review desk

- Add the approved Character A+B Standard layout: persistent PR queue, larger
  native sans typography, real design-delta summaries and bounded architecture maps.
- Follow Changes → HLD → exact component LLD → commit-bound source, with
  explicit evidence/scope disclosure and independent per-PR in-memory positions.
- Keep native Focus and LLD presentation intact. Missing, uncertain and
  unauthorized evidence never becomes a fabricated finding or source fallback.
- Add the optional Standard Ring backdrop and pause control through existing
  personal preferences. Local implementation only; no release or deployment.

## Unreleased: Focus Review desk

- Replace Focus HLD with a searchable boundary list, bounded Mermaid maps,
  snapshot comparison and an exact-source inspector. LLD and Standard stay intact.
- Add the approved full-page Moria colored-text backdrop, controlled through
  existing personal settings, without changing application palettes.
- Package Focus assets for native, App-hosted, static and release distributions.
  Local implementation only; no deployment or release-pin change.

## Unreleased: explicit historical report retirement

- Base-owned, repository-bound approval of exact obsolete public report IDs.
- Durable signed withdrawals and expiry records preserve all unselected reports
  without increasing the 64 MiB site or artifact budget limits.
- Retired results cannot receive a successful/dead check link; intent receipts
  retain the complete irreversible withdrawal state across interrupted deployment.
## Unreleased: public landing page

- Replace the Pages root redirect with a responsive, system-themed product page.
- Use actual published architecture, local-flow and source screenshots, with
  the existing brand mark, self-hosted font and no landing JavaScript or trackers.
- Preserve workspace/report paths and distinguish reviewed Actions/Pages setup
  from the unavailable App installation route.
- Include explicit landing assets in site integrity manifests and source/runtime
  distributions. No deployment, activation or release-pin change.

## Unreleased: App execution continuation

- Durable bounded initial PR discovery independently of webhooks, with fair,
  restart-safe pending admission and unchanged scope/request limits.
- One App-owned check progresses through queued/running/failure states to a
  verified exact-head report; unknown creates cannot duplicate a check.
- Explicit signed operator activation bound to current consent, architecture,
  runtime pins and independent engine/host qualification; browser consent and
  startup still do not activate execution.
- Exact offline recovery anchors, new-destination-only import with execution
  disabled, and terminal exhausted/unknown-job decisions without counter resets.
- Runtime packaging includes the App host, preview/PR workers and operator/recovery
  tools. Local macOS package smoke is not signed Linux or live App qualification.

Locally committed development only; not uploaded, deployed or accepted as beta.
## Unreleased: public-ci-v1

- Explicit consent-bound public HLD/LLD/source projection and immutable bundles.
- Static transport for the approved dark workspace, with local personal review
  state, exact source evidence and honest unavailable detail.
- Bounded site assembly, integrity checks and withdrawal-aware recovery.
- Trusted CI orchestration and installation templates under development.
- Open-source notices, source/runtime packaging and contributor/security guides.

This entry describes development scope, not a published release. Live GitHub
checks, Pages installation, release provenance and the public beta require their
recorded acceptance gates. No release date or successful deployment is invented.
