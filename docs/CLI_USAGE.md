# `csb` — local behavioral review

## Current installation

[Download and verify RC6](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/v0.2.0-rc.6)
for Linux AMD64 or ARM64. Put `csb` on your `PATH`. To build the same release,
use the verified source archive from that release, not the default branch.

From a clean checkout with two commits, choose a new or empty output directory:

```sh
csb review --repo . --base "$(git rev-parse HEAD~1)" --head "$(git rev-parse HEAD)" --out-dir review/
csb verify --dir review/
csb serve --dir review/ --open
```

Exit code `1` from `review` means coverage is incomplete. Check **Coverage
and provenance** before relying on a comparison. Keep private reports local.

For [Docker](https://github.com/SSC-SDE/CodeShouldBehave/pkgs/container/csb),
`latest` tracks the default image. To reproduce RC6:

```sh
docker run --rm ghcr.io/ssc-sde/csb@sha256:a04f547c4e765174ab1142dfe48a46207b607fcb37b335c34f389512c75d3970 version
```

For public same-repository PRs, use the [Checks-only Marketplace Action](https://github.com/SSC-SDE/CodeShouldBehave-Action#install).
It provides a GitHub summary, not a hosted copy of your report.

## Building from the development branch

Use `cargo build --locked --bin csb` for local reviews. Add `--features server`
for `--design auto` or `--design-context`. `explain` requires the `ai` feature.
Neither optional feature is required for interactive reports.

Select a standalone Git checkout, not a linked worktree or a subdirectory.
The local report now includes `canonical.json`. The short Markdown summary
omits source names and paths; keep the full report and its evidence private.
`csb verify` also accepts earlier local v1 reports without canonical findings.

Rust callers moving from the older source profile must pass current grants to
`csb_site::emit` and unpack `(manifest, summary)`. For optional design data,
use `csb_site::emit_with_design(directory, result, grants, design)`.

`--context` includes the selected context in your private local report. Rust
callers must explicitly grant `Graph`, `Source` and `Export` for the primary
scope and every included context. If permissions narrow, analyze again with
a narrower scope before exporting. Failed or partially failed analysis,
missing patches, truncated findings and omissions from requested context mark
the review incomplete (exit `1`), even when source indexing succeeded.

## Legacy source profile

The remaining reference describes the older source tree and v0.6.0 container.
Its flags, artifact format and optional features are not an RC6 installation guide.

`csb` compares two exact Git commits and writes a self-contained review site:
source diff, structural architecture map, flow landmarks, cross-file call
candidates and an explicit coverage record.

It is deliberately narrow:

- **No network.** No GitHub token, App key, telemetry or model call.
- **No execution.** It never checks out, builds, runs hooks, installs packages
  or executes reviewed code. It reads Git objects only.
- **Exact commits only.** `--base` and `--head` must be full 40-character
  commit IDs. `HEAD`, branch names, tags and abbreviated IDs are rejected.
- **Deterministic.** The same repository and commit pair produce byte-identical
  output. Every artifact is hashed in `manifest.json`.
- **Never overwrites.** `--out-dir` may be a new path or an empty directory;
  any existing artifact is refused.

## Legacy installation

```sh
docker pull ghcr.io/ssc-sde/csb:v0.6.0
docker run --rm ghcr.io/ssc-sde/csb:v0.6.0 --help
```

For CI, pin the immutable digest instead of a moving tag; see
[legacy CI templates](../templates/csb-ci/README.md).

From source:

```sh
cargo install --path . --bin csb
```

## Legacy quick start

```sh
# Pick an exact pair
BASE=$(git rev-parse HEAD~1)
HEAD=$(git rev-parse HEAD)

csb review --repo . --base "$BASE" --head "$HEAD" --out-dir review/

# Optional: add provisional HLD/LLD derived from the Cargo workspace
csb review --repo . --base "$BASE" --head "$HEAD" --out-dir review-design/ --design auto

# Serve it locally (file:// is blocked by browser fetch rules)
csb serve --dir review/ --open

# Recheck every artifact hash
csb verify --dir review/
```

Container equivalent:

```sh
docker run --rm \
  -v "$PWD:/repo" \
  -v "$PWD/review:/out" \
  ghcr.io/ssc-sde/csb:v0.6.0 review \
    --repo /repo --base "$BASE" --head "$HEAD" --out-dir /out

docker run --rm -p 8080:8080 \
  -v "$PWD/review:/review" \
  ghcr.io/ssc-sde/csb:v0.6.0 serve --dir /review --host 0.0.0.0
```

## Output

```
review/
├── index.html       Self-contained interactive review
├── index.json       Machine-readable index and verdict
├── manifest.json    Content-addressed list of every artifact
├── review.json      Structured review evidence
├── review.md        Full Markdown report
├── summary.md       Pull-request summary
├── design.md        Optional HLD/LLD report (`--design`)
├── artifact.json    Optional structured HLD/LLD artifact (`--design`)
└── sources/         Per-file patch and flow evidence
```

`index.html` inlines its CSS, JavaScript and data. It renders from `file://` in
most browsers, but `csb serve` is the supported path because some browser
profiles block local file reads.

## Design (provisional)

`--design auto` reads `Cargo.toml` from the reviewed head commit, derives one
component per workspace member (or one component for a single package), and
generates HLD/LLD from committed Rust declarations.

- Component boundaries are **provisional**. They are workspace-derived, not
  human-confirmed. The artifact records `"authority": "provisional"`, the
  report labels the sections, and the HLD contains an explicit gap.
- A missing, invalid or non-UTF-8 `Cargo.toml` is a usage error.
- Unsupported workspace globs are disclosed as gaps, not silently expanded.
- `--design-context <file>` uses a confirmed accepted-context JSON. Its
  `commit` must equal the reviewed `--head`.
- `--disable-hld` also disables LLD; `--disable-lld` skips LLD only.
- `--design` is off by default and requires a `--features server` build.

## Commands

### `csb review`

```
csb review --repo <path> --base <sha> --head <sha> --out-dir <new-dir>
           [--merge-base] [--context <scope.json>] [--cache-dir <path>]
           [--allow-dirty] [--summary check|markdown|json]
```

| Flag | Meaning |
|---|---|
| `--repo` | Repository path. Must be a Git worktree. |
| `--base`, `--head` | Exact 40-character commit IDs. Required. |
| `--out-dir` | New path or empty directory. Non-empty paths are refused. |
| `--merge-base` | Compare the merge base of base/head with head. |
| `--context` | Explicit local scope manifest for additional evidence. |
| `--cache-dir` | Analysis cache. Defaults to a per-repository temp directory. |
| `--allow-dirty` | Skip the clean-worktree check. Analysis still reads commits only. |
| `--summary` | Stdout format: `check` (default), `markdown`, `json`. |
| `--design auto` | Derive provisional HLD/LLD from the committed Cargo workspace. |
| `--design-context` | Use a confirmed accepted-context JSON; its commit must match `--head`. |
| `--disable-hld` | Skip HLD and LLD generation. |
| `--disable-lld` | Skip LLD generation (HLD still runs). |

A dirty worktree is rejected by default because uncommitted changes are not
part of the comparison. CI should pass `--allow-dirty` when the runner holds
build outputs outside the reviewed commits.

### `csb serve`

```
csb serve --dir <review-dir> [--host <addr>] [--port <port>] [--open]
```

Read-only HTTP server for the generated site. Defaults to `127.0.0.1:8080`.
It rejects path traversal, serves only files inside the directory and sends
`Access-Control-Allow-Origin: *` so the page can load its own artifacts.
Use `--host 0.0.0.0` inside a container with a published port.

### `csb verify`

```
csb verify --dir <review-dir>
```

Recomputes every SHA-256 in `manifest.json`, checks file sizes, and confirms
that `index.json` matches `content_sha256`. Prints `OK <n> artifacts · index
<sha>` or the first failure.

### `csb explain`

```
csb explain --dir <review-dir> --boundary <hld-change-id|component:<id>> --model <id>
            [--component <component-id>] [--list]
            [--provider ollama|openai] [--endpoint <url>]
            [--key-file <path>] [--send] [--out <prefix>]
```

Writes an advisory explanation for one explicitly selected boundary. Select an
HLD change with `--boundary <change-id>`, or a component with
`--component <component-id>` (equivalent to `--boundary component:<id>`). A
component selection aggregates its changed contracts, relations, possible
impacts and retained declarations, then appends up to eight lexical caller
candidates from unchanged declarations. Caller candidates carry
`source_kind: "call_candidate"`; they are name-only lexical matches, not
resolved runtime calls, and the command never infers a call graph.

`--list` prints `id`, `kind`, `path`, declaration name, evidence bytes and the
uncertain flag for the HLD boundaries, sorted deterministically and capped at
100 rows. It contacts no provider and writes no files. Explicit selection is
always required; the whole pull request is never explained implicitly.

Without `--send` it only writes `ai-preview.json` and performs no network
request. `--send` contacts the selected provider. Outputs `ai.md` and `ai.json`
(or `<prefix>.md/.json`); they are not part of the manifest. The 16-span /
16 KiB evidence cap and redaction apply to both change and component
selections. See [AI_USAGE.md](AI_USAGE.md) for providers, keys, limits and
privacy.

### `csb version`, `csb help`

Print the version or command help.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Review complete; coverage complete within the selected scope. |
| `1` | Review written but coverage is incomplete (unsupported, failed or deferred files). `csb verify` also uses `1` for verification failure. |
| `2` | Usage error: bad arguments, missing repository, dirty worktree, symbolic ref, existing output. |
| `3` | Git error: unknown commit, missing object, analysis failure. |
| `4` | Internal error: invariant violation or artifact write failure. |
| `5` | AI/provider failure: invalid output, citation, timeout or provider error. The deterministic review is unchanged. |

## Legacy CI integration

The [older templates](../templates/csb-ci/) use a different integration.
They can publish source-bearing artifacts, post comments or replace a Pages
deployment. They are not required by the current Marketplace Action.

## Determinism and verification

Two runs over the same repository and commit pair produce identical bytes. The
manifest records:

- `content_sha256`: SHA-256 of `index.json`
- one `sha256` and byte count per emitted artifact

`csb verify` fails if any file changes, is missing, changes size, or if
`index.json` no longer matches `content_sha256`. Volatile cache counters are
excluded from the site so a warm cache cannot change the output.

## Scope and limitations

- Behavioral flow extraction supports Rust plus the parser's JavaScript,
  TypeScript and Python profiles. Unsupported files are counted and disclosed;
  they are never silently treated as unchanged.
- Architecture analysis indexes at most 150 changed files and 512 KiB per blob.
  Truncation and deferral are reported in coverage.
- Cross-file arrows are lexical call-name candidates, not resolved execution
  paths. The report says so in place.
- HLD and LLD are available through `--design auto` (provisional) or
  `--design-context` (confirmed) and require the server feature. Without a
  design flag the report explicitly shows them as unavailable rather than
  inventing design evidence.
- The review is advisory. It is not a merge approval and does not prove runtime
  behavior.

## Security model

- Git commands run with `core.hooksPath=/dev/null`, `protocol.allow=never`,
  `GIT_TERMINAL_PROMPT=0` and `GIT_NO_LAZY_FETCH=1`.
- `csb serve` binds loopback by default, canonicalizes every requested path and
  refuses anything outside the review directory.
- The generated HTML uses a restrictive Content-Security-Policy with no network
  origins.
- No secrets are read and no credentials are accepted.

## Troubleshooting

**“the worktree is dirty”** — commit or stash changes, or pass `--allow-dirty`.
The comparison always uses committed objects.

**Blank page when opening `index.html` directly** — use `csb serve --dir review/
--open`. Some browsers block local file reads.

**Port already in use** — pass `--port 0` to choose a free port; the chosen URL
is printed.

**“commit not found”** — fetch the commits first. `csb` never contacts a remote.

**Coverage incomplete** — open `summary.md` or the Coverage gaps section. Add
supported files to the comparison or treat the missing evidence as unknown.
