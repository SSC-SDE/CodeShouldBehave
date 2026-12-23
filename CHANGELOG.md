# Changelog

## Unreleased: Architectural Storyboard A2 integration candidate

- Read the change before the diff. Compare pinned source, distinguish written
  contracts from possible execution paths and inspect the evidence behind each question.
- The local GitHub queue and public static reader can open a story first. Existing
  design and source links remain available. Older reports open in detail mode.
  Private reviews with pinned findings but no stored story retain searchable
  evidence in detail mode. Older snapshots do not acquire a guessed narrative.
- Explicit comparison mode replaces guessing from commit equality. Public evidence
  is a bounded selection; private text is not a GitHub Check summary.
- `csb review` adds the A2 report, restricted summary and `canonical.json`
  alongside the local v1 routes. `csb verify` checks the inventory. `csb serve`
  no longer exposes unlisted files or wildcard CORS. Public site previews
  require the trusted site digest. The public root links to the existing
  workspace instead of immediately redirecting. See [CLI usage](docs/CLI_USAGE.md).
- The optional native App uses the same A2 comparison and public projection.
  Checks use the signed, source-limited summary; older intents retain their
  original payloads. Hosted startup requires the authoritative App schema
  and production workers require isolated launchers, neither supplied here.
- No database migration or ordinary artifact format change. Upgrade the producer,
  verifier, host, assets and inactive bootstrap together. Not a new published CLI,
  hosted service, container or release. See `docs/RC_HANDOFF.md`.

## Unreleased: public-ci-v1

- Orbital Atlas is the shared visual theme for GitHub connection, repository
  onboarding, live and static review workspaces, and standalone HTML reports.
- Explicit consent-bound public HLD/LLD/source projection and immutable bundles.
- Static transport for the approved dark workspace, with local personal review
  state, exact source evidence and honest unavailable detail.
- Bounded site assembly, integrity checks and withdrawal-aware recovery.
- Trusted CI orchestration and installation templates under development.
- Open-source notices, source/runtime packaging and contributor/security guides.

This entry describes development scope, not a published release. Live GitHub
checks, Pages installation, release provenance and the public beta require their
recorded acceptance gates. No release date or successful deployment is invented.
