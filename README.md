# CodeShouldBehave

Understand what a PR changes in the architecture and behavior of the system before reading the code diff.

**Local A2 integration candidate, not a published release.** Start with a paired source comparison, inspect written build contracts and execution paths, then open the evidence behind each review question. This is static analysis: a changed call does not establish its runtime target. No AI, account or server is required for a local report.

For a complete local site, build `csb` from the trusted candidate, not from the
repository under review. With `REPO` set to a clean standalone clone and
`BASE` and `HEAD_SHA` set to different full commit IDs:

```sh
cargo build --locked --offline --bin csb
target/debug/csb review --repo "$REPO" --base "$BASE" --head "$HEAD_SHA" --out-dir review
target/debug/csb verify --dir review
target/debug/csb serve --dir review --open
```

`review/` contains private source. Exit 1 from `review` means coverage is
incomplete; inspect the report. Never publish this directory as a Pages
bundle. See [CLI and Docker](docs/CLI_USAGE.md) and [inactive CI
examples](templates/csb-ci/README.md). For a single file, keep using `flowdiff`:

```sh
cargo build --locked --offline --bin flowdiff
target/debug/flowdiff review --repo "$REPO" --base "$BASE" --head "$HEAD_SHA" --output review.html
target/debug/flowdiff review --repo "$REPO" --base "$BASE" --head "$HEAD_SHA" --format markdown --output review.md
```

Use an authorized local clone, locally available pinned commits, cached dependencies and new output paths. Add `--merge-base` for common-ancestor comparison. [Candidate scope, migration and release gates](docs/RC_HANDOFF.md) supersedes the historical milestones and links below, some of which are outside this restricted source export.

For planned development, follow the [dependency-ordered implementation playbook](docs/IMPLEMENTATION_PLAN.md) and its [required implementation contracts](docs/IMPLEMENTATION_CONTRACTS.md). The order is **1. Foundation → 2. Reviewer UX → 3. Onboarding → 4. HLD → 5. LLD → 6. PR observability → 7. AI/commercial beta → 8. Production hardening/launch**. The [100+ PRs/day scaling design](docs/SCALING_DESIGN.md) provides the background. The tracker distinguishes delivered local capabilities from planned work. Implementation uses `phase-1` through `phase-8`, each reviewed through a PR to `main`; record branch, PR and merge progress in the [phase tracker](docs/implementation-progress.md).

The proposed [USD 0 open-source implementation plan](docs/OPEN_SOURCE_IMPLEMENTATION_PLAN.md)
defines 13 ordered checkpoints for public CI reports, safe publication, the
approved dashboard and release operations. Its public-only profile and phase
scope amendment are approved in the [release decision](docs/PUBLIC_CI_DECISION.md);
local Phase 6 work is underway, with remote publication gates still closed.

Phase 1's local deterministic profile is complete. Use the [Phase 1 operator and developer
guide](docs/PHASE_1_USAGE.md) for currently available commands, validation and
service embedding. Steps 1.1–1.15 are accepted, including immutable
multi-context scope editing, exact-commit file previews, stale-job fencing and
path-authorized evidence export and the mandatory zero-egress AI boundary.
Step 1.15 operations/recovery now includes mandatory worker resource limits,
bounded metrics, verified backup/restore, audited retention, and the incident
runbook. Step 1.16 load and fault validation is active with a synthetic harness;
provider/access/scope faults, real analyzer cache modes, clean-rebuild
comparison, browser timing, resource measurements, and three retained runs now
pass for the declared local synthetic profile. Step 1.17 rollout controls are
implemented, with independent operator rehearsal and local reviewer observation
accepted. PR #28 is verified merged at `416a3b7`; service cohort expansion remains deferred.
Live AI is disabled.
Phases 1–4 are merged. Confirmed scoped onboarding and local GitHub App reviewer
login feed the detailed workspace. Phase 4 adds source-backed HLD with
component diagrams, semantic PR differences, separate accepted-design drift and
explicit maintainer confirmation. See [HLD review usage](docs/HLD_REVIEW.md),
[onboarding usage](docs/SCOPED_ONBOARDING.md) and [GitHub usage](docs/GITHUB_MVP.md).
Phase 5 adds a qualified Rust LLD catalog, lazy local control-flow differences,
HLD → module/type/function drill-down and exact before/after source. See
[LLD review usage](docs/LLD_REVIEW.md) for supported behavior and explicit gaps.
The Phase 5 branch/PR and gate status are recorded in the tracker. The
[optional native GitHub App](docs/GITHUB_APP_SETUP.md) is an unpublished
candidate, not a live hosted service. The local broker does not enable
automatic Checks.
See the
[live tracker](docs/implementation-progress.md) for exact commits and evidence.
The progress tracker and evidence records remain the source of truth for
completion; planned features are not usable merely because they appear in the
implementation plan.

## Coding-agent integration

`csb-mcp` is a separate experimental local stdio server. It gives an agent a
four-line architecture brief and can generate the interactive A2 storyboard on
request. See [MCP installation and privacy](docs/MCP_USAGE.md).

## Run

Requires Rust 1.87+ and Git on your PATH. Build with your trusted Rust toolchain:

```sh
cargo build --release
./target/release/flowdiff demo --output demo.html
./target/release/flowdiff review --repo /path/to/repo --base main --head HEAD \
  --merge-base --output review.html
```

Open the generated HTML in your browser. Repository reviews start with the
storyboard; follow a question to its evidence, or open detail to inspect the
structure and source diff. The demo is synthetic. Markdown export is subject
to the selected scope.

### GitHub-authenticated browser MVP

For a real GitHub pull request, start the local app once:

```sh
scripts/start_github_mvp.sh /absolute/path/to/local/clone
```

The landing page opens automatically. Click **Connect GitHub** once, then select
a pull request and click **Review PR**. The service runs in the background, so
the terminal can be closed. Stop it later with `scripts/stop_github_mvp.sh`.
The default profile uses GitHub App device authorization. Credentials remain in the local broker's memory and never reach the browser or Rust analysis worker. An explicit `gh-cli` profile remains available.
See the [GitHub MVP guide](docs/GITHUB_MVP.md) for exact behavior, security
boundaries, non-serving mode and current limitations.

The **Flowcharts** tab shows before/after source-order diagrams. Hover or focus a node to reveal its code **inside the box**, click (or press Enter/Space) to pin it, and press Escape to dismiss it. Each preview highlights the selected line and shows up to six lines, capped at 1,200 characters, stopping before the next detected function. Previews are excerpts, not complete blocks or compiler-resolved execution paths. Touch users can tap to pin and tap again to close.

To produce Markdown directly:

```sh
./target/release/flowdiff review --repo /path/to/repo --base main --head feature \
  --merge-base --format markdown --output review.md
```

For a GitHub PR, fetch its head with your normal authenticated Git workflow, then review the local ref:

```sh
git -C /path/to/repo fetch origin pull/123/head:refs/remotes/origin/pr/123
./target/release/flowdiff review --repo /path/to/repo --base origin/main \
  --head refs/remotes/origin/pr/123 --merge-base --output pr-123.html
```

Only the explicit `git fetch` above contacts GitHub. Flowdiff has no GitHub credentials, posting functionality, or network client. Use the PR's actual target branch in place of `origin/main`. Without `--merge-base`, the tool compares the two commits directly. Uncommitted changes are excluded.

## What it shows

The confirmed-context browser workspace adds HLD components, independent LLD
changes, lazy Rust branch/exit graphs and exact source previews. It reports
unsupported and still-lazy regions beside the findings. Optional assertions and
accepted design drift are separate from observed facts. The legacy standalone
report below remains a source-order sketch:

- Source-order landmarks for Rust, Python, JavaScript, and TypeScript: functions, branches, loops, exits, error syntax, async steps and statements.
- Before/after alignment that preserves unchanged landmarks when surrounding lines move.
- Added and removed import statements, plus possible cross-file calls between changed files.
- Unified source diffs for text files, including languages without flow extraction.
- Self-contained HTML and portable Markdown/Mermaid reports.

## Analysis limits

The standalone flow sketches remain heuristic and their arrows mean source
order. The confirmed-context workspace's separate Rust LLD profile lowers
supported AST branches, loops, exits, residual propagation and await boundaries
into bounded static local control flow. It does not type-check, prove runtime
behavior or establish semantic equivalence. Unsupported regions remain explicit
unknown frontiers. Cross-file callers are possible name candidates; a method
name does not establish a receiver or target. The local HLD/LLD bridge currently
accepts one confirmed primary repository. The legacy standalone context report
can include explicitly pinned related sources; that does not establish
multi-repository HLD/LLD analysis.

The lexer handles common comments and quoted strings, but not every language construct. Raw strings, template interpolation, regex literals, macros, multiline definitions, JSX, overloaded methods, dynamic dispatch and generated code may produce incomplete or incorrect sketches. Whitespace and comment edits can affect landmark comparisons. Read the source diff to validate each signal. No security verdict is produced.

Renames appear as deletion/addition pairs. Binary, invalid UTF-8, submodule, missing, and oversized blob contents are omitted with notes. The first 150 changed files are reviewed; the first 180 landmarks per revision are displayed. Blob reads are capped at 512 KiB, individual patches at 256 KiB, name lists at 1 MiB, and displayed cross-file links at 300. Long landmark labels are shortened. Git reads have a 15-second output deadline and a 2-second completion deadline. Limits make partial reviews possible, not complete analysis of arbitrary repositories.

## Security boundaries

- Never builds, imports, interprets, or executes reviewed source; never checks out a revision.
- Invokes Git directly with argument arrays, resolves refs to commits, and uses literal pathspecs. No shell interpolation.
- Disables external diff commands, textconv, hooks, filesystem monitors and lazy fetches for its Git subprocesses. Interactive prompts and subprocess stdin are disabled.
- Reads blobs from the object database; repository symlinks are reviewed as content, not followed.
- Escapes repository content in HTML and Markdown/Mermaid. The HTML CSP blocks network connections, remote assets, forms and plugins. Inline CSS and the fixed, bundled UI script are permitted.
- Creates output files exclusively; refuses to overwrite an existing file or symlink. The output directory must be trusted. Reports contain source code; handle them with the same care as the repository.
- No telemetry, runtime package installation, embedded browser, or web server. Pinned third-party Rust crates provide SHA-256, bundled SQLite and Tree-sitter parsing; their versions and licenses are recorded in Phase 1 evidence.

The installed Git binary, Rust toolchain, browser, OS and local environment are trusted. This tool is **not a sandbox for vulnerabilities in Git or the browser**, and it has not received an independent security audit. Use maintained versions of those components when handling untrusted repositories. The optional local browser host's credential and private-artifact boundaries are documented in the [GitHub guide](docs/GITHUB_MVP.md).

## Develop

```sh
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
node --test tests/ui.test.cjs
```

Tests cover landmark alignment, false call candidates in common comments/strings, HTML escaping, Markdown fence injection, real Git comparisons, merge-base semantics, binary omission, literal paths, overwrite protection, and preserving uncommitted changes.

Rust syntax provenance, scoped graph storage and the separate supported local
LLD flow profile are implemented. The CLI's standalone source-order report
remains available. Live AI, public hosting and automated PR-check delivery are
separate later milestones.

## User-scoped context

Use the **Context** tab to select multiple loaded sources for the Markdown export, inspect their evidence and possible impacts, or add scoped sources to the next review. Supported source types are repositories, internal libraries, external libraries, and services. Service context consists of explicitly selected versioned contracts, schemas, documentation or SDK source, stored in a local Git repository. No service credentials or live endpoint access are required.

1. Give each source a unique name, local repository, revision/version, included paths, and optional excluded paths.
2. Click **Save review.scope**. This saves checked loaded sources plus pending sources. Pending sources are not yet loaded or included in Markdown.
3. Run a new review with `--context /path/to/review.scope`:

```sh
./target/release/flowdiff review --repo /path/to/app --base main --head HEAD \
  --merge-base --context /path/to/review.scope --output scoped-review.html
```

The manifest is UTF-8, one source per line, with exactly **six tab-separated fields**:

| Field | Example |
| --- | --- |
| Kind | `repository`, `internal-library`, `external-library`, or `service` |
| Unique name | `Orders API` |
| Local Git repository | `/code/orders` or `../orders` relative to the manifest |
| Revision | `v2.1.0`, `main`, or a commit SHA |
| Included paths | `src/api/,contracts/openapi.yaml` |
| Excluded paths | `src/api/private/,contracts/drafts/` or `-` for none |

Comments start with `#`. Includes are required. Paths are literal, repository-relative files or directory prefixes, not glob patterns. Exclusions always win. `src/api` includes its descendants but not `src/api-v2`. `.` explicitly includes the whole repository. Tabs, newlines, traversal, and wildcards are not allowed within scope fields. Repository locations resolve relative to the scope file, not the primary repository. Do not rename or relocate a manifest with relative locations without reviewing them.

Every source is pinned to a resolved commit in the report. Saving loaded sources writes those commit IDs into the scope; newly added sources use the revision you entered. Only selected paths are enumerated; excluded blobs are not read. Working-tree changes, symlinks and submodule contents are excluded. Snapshots may contain unchanged consumer code, so possible downstream callers can be surfaced. Upstream dependencies are matched against selected library definitions. Matches remain lexical and ambiguous; contracts and unsupported languages are evidence for human/model interpretation, not automatic behavioral verification. Context sources are **snapshots**, not multiple independently compared PRs. No recursive dependency discovery occurs.

Context limits: 12 sources, 40 text files per source, 32 KiB per file, 256 KiB total content per source, 1 MiB tree listing per source, 64 KiB manifest, and 100 possible impact signals per source. Read failures and truncation appear in the report; malformed scope or unavailable repositories/revisions abort generation. No sources are implicitly enabled when `--context` is omitted. The demo uses four clearly labeled fictional sources.

Unchecking a loaded source removes its evidence and impact signals from the downloaded Markdown. It **does not erase embedded evidence from the existing HTML**; regenerate with the narrower saved scope before sharing HTML. Selections are local to the open report and reset on reload; save the scope to persist them. The primary PR remains in the export. Additional-source selection does not narrow the primary PR diff.

The Markdown export provides a reproducible context bundle for a reviewer or AI tool. Evidence is labeled as untrusted data, not instructions. Flowdiff does not call an AI model, connect to a provider, or upload anything. Treat the export as source code; a downstream AI integration would need its own explicit provider and data-sharing controls.

## Stable baseline and architecture drill-down

Build the baseline architecture once, then review proposals against the **exact selected commit**:

```sh
./target/release/flowdiff index --repo /path/to/app --baseline v1.2.0 \
  --cache-dir /path/to/local-cache --output baseline-architecture.html

./target/release/flowdiff review --repo /path/to/app --baseline v1.2.0 \
  --proposal refs/remotes/origin/pr/123 --cache-dir /path/to/local-cache \
  --output pr-123-architecture.html
```

`--baseline` aliases `--base`; `--proposal` aliases `--head`. Both accept commit IDs, branches, tags, or existing local PR refs. You may use a source PR ref as the baseline and another PR ref as the proposal. Fetch refs separately with your normal authenticated Git workflow. Omit `--merge-base` for an exact stable/source comparison; including it intentionally replaces the baseline with the common ancestor. Resolved commit IDs are displayed in the report. `index` compares the baseline with itself to produce a standalone architecture diagram and warm the cache.

The report opens on **Source diff**. Select a changed file, then switch to Architecture or Flowcharts without losing selection. Previous/Next and browser Back/Forward navigate the comparison. Mark reviewed tracks progress in this tab; Review summary exports a local observation. See the [navigation guide](docs/PHASE_1_REVIEW_NAVIGATION.md). On the left, component boxes represent directories or files, with added/removed/modified status and inferred directional connections. Click a directory to zoom in, click a file to inspect it, and use the breadcrumb, Up, or Codebase controls to zoom out. Switch between **Architecture diff**, **Provided source**, and **Proposed changes**. The right pane shows the chosen file's baseline/proposed source excerpts with line differences, symbol lists, and incoming/outgoing paths. Clicking a path navigates to its target file. The filter narrows visible paths, not the already-loaded data or export scope.

The comparison setup below the diagram accepts a stable ref or a local GitHub PR number and prepares safely quoted shell commands. It does not execute them or change the current report. PR numbers use the convention `refs/remotes/origin/pr/NUMBER`; fetch those refs first. Optional external context must be explicitly supplied through the saved scope field. Existing report files are never overwritten, so choose fresh output names when rerunning commands.

**Cache behavior:** `.flowdiff-cache` in the current working directory is the default. `--cache-dir` selects a trusted local cache location. Cached symbol records are separated by security domain and keyed by Git blob ID, language and analyzer version, so unchanged blobs are reused within that boundary; changed content or an analyzer version change requires new analysis. The tree and connection map are reconstructed for each comparison. Cache entries hold symbol names, not raw source text, but still contain repository information. The CLI writes reports and cache data without modifying checked-out files. Service adapters may also use the documented SQLite/artifact store and explicit temporary mirror lease refs. Cache records are bounded and format-checked, not cryptographically authenticated. Do not use an untrusted or shared writable cache. Invalid records are ignored and their blobs are reanalyzed. Cache eviction is manual.

**Coverage:** this indexes tracked files only, not ignored/untracked files. Directory hierarchy is observed from Git; dependency arrows are inferred from call/definition name matches in supported languages. Unsupported text formats appear as file boxes without extracted symbols. Symlinks and submodules are omitted. The index limits each snapshot to 2,000 regular files, a 4 MiB tree listing, 512 KiB per analyzed blob, and 3,000 inferred edges; omissions are noted. Added/removed edges on partial indexes may be incomplete. Each view shows up to 150 immediate boxes and 60 path entries; filter or drill down to narrow the view. A file inspector shows up to 100 paths. Markdown includes a file-level architecture diagram capped at 120 files and 180 connections.

Detailed code is embedded only for the first 150 changed files covered by the PR diff. Each architecture code pane shows at most 16,000 characters. Line highlighting compares those excerpts and is skipped for very large line-count products. Unchanged files remain navigable through their symbols and paths, but their raw source is not embedded. No content from unselected external repositories is discovered by this primary-repository index.

## Reusable Rust core

The crate exposes typed `analyze_review` and `analyze_index` library calls for
service adapters. The binary remains a thin compatible CLI over that core. See
the [Phase 1 guide](docs/PHASE_1_USAGE.md) and `tests/library.rs` for current
usage and cancellation/coverage limitations.

Service embedding and the Step 1.11 authorization boundary are documented in
the [authorized service API guide](docs/service-api.md).
That guide also documents the Step 1.12 `/workspace` surface, its in-memory
session handling, lazy graph/source requests, and separation from static
exports. The repository currently exposes the router as an embedding API; no
general-purpose server command or production identity proxy is shipped yet.
