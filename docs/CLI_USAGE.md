# `csb` — local behavioral review

`csb` compares two exact commits. Use the carousel to compare changes.
For a supported Rust guard before a direct call, choose Side by side,
Shared lanes or Walkthrough to follow the early return or continuation.
These are source comparisons, not build or runtime measurements.

Themes changes the appearance without resetting your place. Review focus
changes the questions, not the findings. Open Coverage and provenance for
analysis limits. Older local v1 sites keep their original detail view.

It is deliberately narrow:

- **Offline analysis.** No GitHub token, App key, telemetry or model call.
  `serve` starts an HTTP listener; it is not an authenticated App host.
- **No reviewed code execution.** Use a trusted, operator-managed clone
  and private cache. The cleanliness check inspects worktree status. Only
  committed objects supply analysis evidence.
- **Exact commits only.** `--base` and `--head` must be full 40-character
  commit IDs. `HEAD`, branch names, tags and abbreviated IDs are rejected.
- **Deterministic.** The same repository and commit pair produce byte-identical
  output. Every artifact is hashed in `manifest.json`.
- **Never overwrites.** `--out-dir` may be a new path or an empty directory;
  any existing artifact is refused.

## Install

From verified **tool** source with Git and Rust 1.87+, using cached dependencies:

```sh
cargo build --locked --offline --bin csb
target/debug/csb version
```

For installation after qualification, use `cargo install --locked --offline
--path . --bin csb --root "$NEW_PREFIX"` with an unused private prefix.
Verify the new executable before switching `PATH` to `$NEW_PREFIX/bin`.
Keep the old prefix for rollback. The candidate's package version is not
proof of release identity. Do not install or run code from the reviewed PR.

## Quick start

```sh
# From a clean standalone clone with at least two commits
umask 077
BASE=$(git rev-parse HEAD~1)
HEAD_SHA=$(git rev-parse HEAD)
OUT=$(mktemp -d)
csb review --repo . --base "$BASE" --head "$HEAD_SHA" --out-dir "$OUT"
csb verify --dir "$OUT"
csb serve --dir "$OUT" --open
```

For an independently verified, locally available container, set
`CSB_IMAGE_DIGEST` to its approved multi-platform index digest including
`sha256:`. Use the same commit pair and a fresh private output. The image
targets `linux/amd64` and `linux/arm64`; this candidate has not been pushed.

```sh
IMAGE="ghcr.io/ssc-sde/csb@${CSB_IMAGE_DIGEST:?verified digest required}"
OUT=$(mktemp -d)
docker run --rm --pull=never --network none --user "$(id -u):$(id -g)" \
  --read-only --tmpfs /tmp:rw,nosuid,nodev,noexec,size=256m \
  --cap-drop ALL --security-opt no-new-privileges --cpus 2 --memory 2g --pids-limit 128 \
  -v "$PWD:/repo:ro" -v "$OUT:/out" "$IMAGE" review \
  --repo /repo --base "$BASE" --head "$HEAD_SHA" --out-dir /out
docker run --rm --pull=never --network none --user "$(id -u):$(id -g)" \
  -v "$OUT:/review:ro" "$IMAGE" verify --dir /review
docker run --rm --pull=never --read-only --user "$(id -u):$(id -g)" \
  -p 127.0.0.1:8080:8080 -v "$OUT:/review:ro" "$IMAGE" serve --dir /review --host 0.0.0.0
```

Use a trusted isolated Docker network when serving. The container listener
is accessible to peers on its network; binding the published host port to
loopback alone does not isolate peers. Do not use a shared host for private reviews.

## Output

```
review/
├── index.html       Self-contained interactive review
├── index.json       Machine-readable index and verdict
├── manifest.json    Content-addressed list of every artifact
├── review.json      Structured review evidence
├── canonical.json   Private csb-findings-v1 JSON, not a public bundle
├── review.md        Full Markdown report
├── summary.md       Restricted pull-request summary (no source text or file names)
└── sources/         Per-file patch and flow evidence
```

`index.html` inlines its CSS, JavaScript and data. It renders from `file://` in
most browsers, but `csb serve` is the supported path because some browser
profiles block local file reads.

## Commands

### `csb review`

```
csb review --repo <path> --base <sha> --head <sha> --out-dir <new-dir>
           [--merge-base] [--context <scope.tsv>] [--cache-dir <path>]
           [--allow-dirty] [--summary check|markdown|json]
```

| Flag | Meaning |
|---|---|
| `--repo` | Standalone worktree root. No linked Git directory, parent traversal or alternate object store. |
| `--base`, `--head` | Exact 40-character commit IDs. Required. |
| `--out-dir` | New path or empty directory. Non-empty paths are refused. |
| `--merge-base` | Compare the merge base of base/head with head. |
| `--context` | Local tab-separated manifest: kind, name, repository, revision, includes, excludes. Use literal comma-separated paths and `-` for no excludes. |
| `--cache-dir` | Analysis cache. Defaults to a per-repository temp directory. |
| `--allow-dirty` | Skip the clean-worktree check. Analysis still reads commits only. |
| `--summary` | Stdout: `check` (default coverage line), `markdown` (restricted story), `json` (legacy verdict, counts, manifest). |

`--baseline` and `--proposal` alias `--base` and `--head`. Merge-base
requires complete local history and a unique common ancestor. The index
distinguishes the selected baseline from the effective comparison commit.

A dirty worktree is rejected by default because uncommitted changes are not
part of the comparison. CI should pass `--allow-dirty` when the runner holds
build outputs outside the reviewed commits.

### `csb serve`

```
csb serve --dir <review-dir> [--host <addr>] [--port <port>] [--open] [--site-sha256 <digest>]
```

Read-only HTTP server for the generated site. Defaults to `127.0.0.1:8080`.
Use a numeric address or `localhost`. Only verified manifest members are
served, with no cross-origin read grant. Do not expose the local site to
untrusted users. Keep the directory immutable while serving.

To preview an **already approved and assembled** public site locally,
use `csb serve --dir "$SITE" --site-sha256 "$TRUSTED_SITE_SHA256"`. Take
the receipt from the trusted assembler, not from an untrusted directory.
`/` opens the landing; `/workspace/` reads the public index. A nested path
ending in `/` serves `index.html` only when that exact file is a verified
manifest member. This is not a publication or consent check. A raw public
bundle, private broker artifact or SQLite database is not a site.

### `csb verify`

```
csb verify --dir <review-dir>
```

Recomputes every SHA-256 in `manifest.json`, checks file sizes, and confirms
that `index.json` matches `content_sha256`. Prints `OK <n> artifacts · index
<sha>` or the first failure.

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

## CI integration

The [inactive templates](../templates/csb-ci/) use digest-pinned images
and provider commit IDs. GitHub can update a bounded source-free advisory.
Source-rich uploads require a separately authorized private audience.
Bitbucket retains only the summary. Local CLI exit codes do not change
the Architecture Check policy. No template activates the GitHub App.

## Determinism and verification

Two runs over the same repository and commit pair produce identical bytes. The
manifest records:

- `content_sha256`: SHA-256 of `index.json`
- one `sha256` and byte count per emitted artifact

`index.json` also carries `canonical_sha256`, the engine's hash of the
canonical wire bytes, **not** the SHA-256 of the JSON file. This is distinct
from the legacy `review.json` projection. A local manifest establishes file
integrity against that manifest, not authenticity of its producer. Use
trusted output only. The local inventory is bounded to 1 GiB of artifacts.

`csb verify` fails if any file changes, is missing, changes size, or if
`index.json` no longer matches `content_sha256`. Volatile cache counters are
excluded from the site so a warm cache cannot change the output.

## Scope and limitations

- Behavioral flow extraction supports Rust plus the parser's JavaScript,
  TypeScript and Python profiles. Unsupported files are counted and disclosed;
  they are never silently treated as unchanged.
- Local Git review considers up to 1,000 changed files and 512 KiB per blob.
  Source and patch size limits still apply. Inspect coverage for truncation
  and deferred analysis.
- Cross-file arrows are lexical call-name candidates, not resolved execution
  paths. The report says so in place.
- HLD and LLD cards require a confirmed onboarding context and the server
  feature. The local CLI site shows them as unavailable rather than inventing
  design evidence. Use `flowdiff review --onboarding-context <file>` for that
  workflow.
- The review is advisory. It is not a merge approval and does not prove runtime
  behavior.

## Security model

- Git commands run with `core.hooksPath=/dev/null`, `protocol.allow=never`,
  `GIT_TERMINAL_PROMPT=0` and `GIT_NO_LAZY_FETCH=1`.
- `csb serve` binds loopback by default, rejects linked members and rechecks
  sizes and hashes on reads. It does not serve the App's authenticated API.
- The generated HTML uses a restrictive Content-Security-Policy with no network
  origins.
- No credentials are required. Committed source may itself contain secrets;
  protect the entire output, including Markdown, the index, cache and context.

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
