# CodeShouldBehave

[![GitHub Marketplace](https://img.shields.io/badge/GitHub%20Marketplace-Architecture%20Review-6f42c1?logo=github)](https://github.com/marketplace/actions/codeshouldbehave-architecture-review)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

See what changed in a Rust pull request, how it affects callers and what to
review first. CodeShouldBehave compares committed source without running it.

## Design and feature checkpoint

| Where you review | Version | What you get |
| --- | --- | --- |
| [GitHub Actions](https://github.com/SSC-SDE/CodeShouldBehave-Action/releases/tag/v0.2.0) | `v0.2.0` | A concise job summary with expandable details |
| [Linux CLI](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/v0.2.0-rc.6) | `v0.2.0-rc.6` | A self-contained interactive report |
| [Docker](https://github.com/SSC-SDE/CodeShouldBehave/pkgs/container/csb) | `v0.2.0-rc.6` | The same interactive report on Linux AMD64 and ARM64 |

Both views separate **Build time** from **Runtime** and show **Coverage and
provenance**. A new early return before the same direct Rust call can be shown
as a before/after sequence. These are source comparisons, not runtime traces.

## Review pull requests in GitHub

[CodeShouldBehave Architecture Review](https://github.com/marketplace/actions/codeshouldbehave-architecture-review)
is the experimental **Checks-only** Marketplace Action. Create
`.github/workflows/architecture-review.yml` in a public GitHub.com repository:

```yaml
name: Architecture review
on:
  pull_request:
    types: [opened, synchronize, reopened]
permissions: {}
concurrency:
  group: csb-${{ github.workflow }}-${{ github.event.pull_request.number }}
  cancel-in-progress: true
jobs:
  review:
    runs-on: ubuntu-24.04
    timeout-minutes: 6
    steps:
      - uses: SSC-SDE/CodeShouldBehave-Action@e325e73e8d85a17cb389639cfbbadd535558ce59 # v0.2.0
```

Open **Checks → Architecture review → Summary**. Start with the main change
and review question. Expand the optimistic or pessimistic perspective, sequence
diagram, input comparison or architecture details when available. Coverage gaps
stay visible. [See a real workflow summary](https://github.com/SSC-SDE/CodeShouldBehave-Action/actions/runs/53188788883)
(sign in to GitHub).

The Action compares the exact base and head of public, same-repository Rust PRs.
It skips forks and private repositories. Findings are advisory; processing
failures fail the job. No checkout, secrets, write permissions or hosting are
required. The default link compares commits. Use [report-url](https://github.com/SSC-SDE/CodeShouldBehave-Action#reading-the-summary)
only if you already host a report for that revision.

The [legacy report-publishing Action](https://github.com/marketplace/actions/codeshouldbehave-review)
remains available for existing workflows. It is a separate integration that can
publish source excerpts, comments and artifacts; do not use its Pages or
write-permission setup with the Checks-only Action.

**Open source · MIT · experimental.** Created by Shankhya Subhra Chatterjee,
with contributor attribution retained in [LICENSE](LICENSE). Development,
issues and contributions belong in the public
[CodeShouldBehave repository](https://github.com/SSC-SDE/CodeShouldBehave).

## Project status

The repository's **Actions → Architecture check → hosted Focus dashboard** demo
is working. The [public index](https://ssc-sde.github.io/CodeShouldBehave/index.json)
currently lists five published reports (PRs 24, 48, 53, 63 and 80); open one in
the workspace to inspect HLD, LLD and exact baseline/proposal source diffs.
[Controller 43828772901](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/43828772901)
passed its plan/publish evidence stage on merged `main` without a new deployment.
This is own-repository acceptance, not a general hosted-service or capacity claim.

The deployed [signed Linux release](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/canary-6b5fce6073fe)
passed signature, checksum, production bootstrap and native sandbox verification.
See [release evidence](docs/RELEASE_STATUS.md).

| Installation | Status | Maintainer setup | Reviewer entry |
| --- | --- | --- | --- |
| Local CLI + container | Available | Run `csb review` on an exact commit pair; no token, network or App | `csb serve` → self-contained review site |
| Marketplace Action | Available experimentally for public same-repo Rust PRs | Add the pinned workflow above | PR Checks → workflow Summary |
| Legacy Actions + Pages | Existing opted-in public profile | Requires approved scope, publisher and budget controls | Architecture check → Open CodeShouldBehave report → Focus |
| Hosted GitHub App | Deferred; installing it does not activate reviews | Not offered | Not offered |

Cloning the project or installing the registered App alone does not currently
activate checks in another repository. The [App onboarding plan](docs/GITHUB_APP_ONBOARDING_PLAN.md)
defines the simpler target and its hosted-service, scope, security and cost gates.
The existing public CI profile needs no reviewer terminal, API key or local server.

The App implementation includes OAuth/PKCE, a browser repository picker and
versioned path-scope confirmation, opt-in isolated source preview and inactive
architecture acceptance. The PR worker, host dispatcher, signed report server and
check delivery are connected and tested locally. Bounded PR discovery, queued/
running/failure check states, signed operator approval and exact offline recovery
tools are implemented on the local `phase-6` continuation; they have not been
pushed to PR #32. Dispatch defaults paused, and browser consent never activates it.
Qualified hosting, signed Linux workers, externally fresh recovery authority and
live App acceptance remain required. Installing the App does not activate this
development integration.
See the [execution checkpoint](docs/APP_EXECUTION_DEVELOPMENT.md) and
[$0 hosting assessment](docs/APP_HOSTING_OPTIONS.md) for current limits.

## Public landing page

The [public homepage](https://ssc-sde.github.io/CodeShouldBehave/) is live, with
system light/dark themes and real captures of a published PR review.
**Open workspace** preserves reviewer entry. Five reports remain in the live
index (PRs 24, 48, 53, 63 and 80); obsolete report versions are retired only
through the explicit ledger, with expiry records. Actions/Pages setup and the
unavailable App route stay separate.
See [deployment evidence](docs/RELEASE_STATUS.md#landing-page-deployed-and-approved-history-retired)
and [image provenance](docs/PUBLIC_MVP_USAGE.md#public-landing-page).


## Run locally

Download the [Linux CLI and checksums](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/v0.2.0-rc.6)
for AMD64 or ARM64. Verify the archive, extract it and put `csb` on your `PATH`.
From a clean Git checkout with at least two commits:

```sh
csb version
csb review --repo . --base "$(git rev-parse HEAD~1)" --head "$(git rev-parse HEAD)" --out-dir review/
csb verify --dir review/
csb serve --dir review/ --open
```

Use a new or empty output directory. Exit code `1` from `csb review` means
coverage is incomplete. Open the report to see what could not be analysed.

### Docker

Use the explicit release candidate tag, not `latest`:

```sh
docker run --rm ghcr.io/ssc-sde/csb:v0.2.0-rc.6 version
```

For a reproducible pull, use the multi-platform image digest:

```sh
docker pull ghcr.io/ssc-sde/csb@sha256:a04f547c4e765174ab1142dfe48a46207b607fcb37b335c34f389512c75d3970
```

### Interactive report

Regenerate existing reports with RC6 to see the new design. Local reviews
support up to 1,000 changed files within the engine's size limits.

- Browse the sequence carousel in **Side by side**, **Shared lanes** or **Walkthrough**.
- Switch between **Balanced**, **Optimistic** and **Pessimistic** questions without changing the findings.
- Choose **Tide**, **Signal**, **Bloom** or **Blueprint** under **Themes** without losing your place.

The hosted workspace below is a separate interface.

## Hosted workspace reviewer journey

1. After repository activation, open **CodeShouldBehave / Architecture** on the
   PR revision, then **Open CodeShouldBehave report** in its summary. GitHub may
   route Details to its own check page. The report link opens **Focus** with the
   pinned comparison; direct dashboard entry opens **Standard**.
2. Verify repository, baseline and proposal commits. The link pins both analysis
   and public export identities; a newer PR head does not change that report.
3. Open **Architecture diff**, inspect HLD direction/component changes and choose
   a component to drill into the published LLD catalog and local flow.
4. Select a node or evidence item for exact code. Use split/unified and the
   before/after controls to inspect the change. Hover/focus exposes source;
   pin it when needed and press Escape to close the preview.
5. Select files in the left panel for status and added/deleted line counts.
   Use the file tick or **Mark all files reviewed** for personal inspection state.
6. Review gaps before drawing a conclusion. Missing/deferred detail cannot be
   requested from a hidden native server; it needs another authorized analysis.

## Hosted workspace appearance

**Profile / Settings** offers independent Standard and Focus layouts, selectable
sections, panel ordering/sizing, presentation filters and application themes:
Graphite, Blueprint, Terminal and Contrast. **HLD appearance** offers Studio
(the Focus default) and Classic (the Standard default). Studio changes HLD
presentation only; it does not change LLD or analysis evidence.

Static reports save layout preferences in the browser only. The optional Rust
account service supports authenticated personal preferences with revision
conflicts; it is not supplied by static Pages hosting. Temporary PR adjustments
remain separate from saved defaults. No credentials belong in these preferences.

Personal reviewed files, questions and bookmarks live in page memory. Reload
clears them. They are not shared reviewer state, GitHub approval or a privacy
boundary between projects on the same Pages origin. Feedback exports locally;
nothing is automatically sent to another person or analytics provider.

## Install on another public repository today

This profile is for **one opted-in public repository**. Setup requires a
base-owned public path policy, confirmed component context, immutable analyzer
package/workflow pins, Pages configuration and hard-zero Actions/Packages budget
controls. A PR cannot widen its own policy. Related/private repositories and
external services are outside the initial public context.

Installation templates live under `templates/public-ci/`; they are not active
workflows merely because the source exists. The installer must reject unresolved
pins, missing context, invalid activation proof or disabled live-write consent.
Use the [maintainer setup guide](templates/public-ci/README.md)
for preparation and activation. Generate the new repository's own confirmed
context and policy; do not copy this repository's IDs, consent, budget evidence
or receipt history. Review the installation diff before enabling it. If that
repository already has a Pages site, resolve the hosting conflict first.

The planned App route moves this work into the service. It needs a real backend
and isolated workers; free static hosting alone cannot provide it. No hosted
App service or new spending is activated by this implementation.

For a summary without public report hosting, use the Marketplace Action above.
To inspect exact source and evidence yourself, use the local CLI. Other
historical delivery proposals are recorded in
[Integration avenues beyond the GitHub App](docs/INTEGRATION_AVENUES.md).

GitHub Actions produces this profile's check. It does not impersonate the
registered CodeShouldBehave GitHub App. A complete check is advisory and does
not approve merging. Unsupported, limited or deferred analysis is explicit.

## Build and verify locally

Development commands require the source archive or repository checkout. The
runtime archive contains executables, browser/workflow assets and notices,
rather than the complete development tree.

Install Rust 1.87.0, Node.js and Python 3.11+ first. From the source repository:

```sh
git clone https://github.com/SSC-SDE/CodeShouldBehave.git
cd CodeShouldBehave
rustup toolchain install 1.87.0 --profile minimal --component clippy --component rustfmt
```

Then build and test:

```sh
cargo +1.87.0 build --locked --all-features --bins
cargo +1.87.0 test --locked --all-features
node --test tests/*.test.cjs
python3 -m unittest discover -s tests -p 'public_*test.py' -v
```

The exporter consumes a **private native artifact** and an explicit public policy;
the trusted controller independently verifies provider visibility and policy
origin. Never upload that private artifact directly.

```sh
target/debug/csb-public-report --help
target/debug/csb-public-report verify --bundle /absolute/path/to/public-bundle
```

Build a new local site from a verified bundle, supplying the real UTC observation
time. The output directory must not already exist:

```sh
python3 scripts/public_site.py build \
  --bundle /absolute/path/to/public-bundle \
  --output /absolute/path/to/new-site \
  --verifier /absolute/path/to/verified/csb-public-report \
  --verifier-sha256 VERIFIED_BINARY_SHA256 \
  --observed-at ACTUAL_UTC_TIMESTAMP
python3 scripts/public_site.py verify --site /absolute/path/to/new-site
python3 -m http.server 3220 --bind 127.0.0.1 --directory /absolute/path/to/new-site
```

Open `http://127.0.0.1:3220/workspace/`. This last command is only a local preview;
the accepted hosted report does not need a reviewer to keep a terminal open.
The site builder prints its manifest hash/bytes. A restore additionally requires
the independently trusted previous-site hash and current withdrawal ledger.

## Scope, cost and recovery

Static inventories are capped at 20,000 files and a 4 MiB manifest so every
published generation remains within the restore reader’s bounds. New output
that exceeds a cap is refused before publication.

Source is bounded to approved excerpts; the initial LLD detail budget is 100
entries. Unpublished declared counterpart pairs and native design editing are
unavailable in the static profile. Exported Markdown contains public evidence.
Unsupported languages/constructs remain explicit; Rust is the first semantic
profile, and static analysis does not prove runtime behavior.

The public workflow uses standard runners and Pages, with cache off and finite
site/artifact reservations. Owner hard-zero budgets must remain in force. Global
account capacity is not observable through a repository token: quota failure can
stop publication. The application does not buy credits, upgrade a plan or use a
paid fallback. The index is last observed/published, not a live-current promise.

Disable installed workflows to stop new analysis/publication. Retain the verified
last permitted site/receipt; apply withdrawals before any rollback. Removed
reports get a source-free expiry record. Previously downloaded public content
cannot be recalled. Follow SECURITY.md for private reporting and release notices
for exact compatibility/upgrade instructions.

## Release preparation

`scripts/build_public_release.py` requires Python 3.11+, an exact committed source
SHA and the locked Cargo registry sources. It prepares source/runtime archives,
checksums, a lockfile dependency SBOM and original third-party notices locally.
It excludes private history, evidence, state and screenshots and never uploads
anything. A pattern scan is not an exhaustive privacy audit; public source and
canary activation require a separately reviewed manifest and final approval.

## Contributing and licensing

Use branches and pull requests against this public repository. Read
[CONTRIBUTING.md](CONTRIBUTING.md) and report vulnerabilities privately using
[SECURITY.md](SECURITY.md). Earlier private development history is not part of
this public repository and is not needed to contribute.

Project code is MIT licensed; retain copyright and license notices when
redistributing. Dependencies and bundled fonts retain their own licenses; see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and [font notices](src/fonts/README.md).
