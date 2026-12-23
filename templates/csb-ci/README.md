# CI templates

Inactive examples, not installed workflows. Use only after a separate review of the
runner, trusted repository, artifact audience, immutable pins, time and spending
limits. Do not run PR-controlled workflow definitions with privileges. These
examples are not the consent-based public Pages controller or the GitHub App.

| Provider | Template | Destination |
|---|---|---|
| GitHub Actions | `github-actions.yml` | `.github/workflows/csb-review.yml` |
| GitLab CI | `gitlab-ci.yml` | merge into `.gitlab-ci.yml` |
| Bitbucket Pipelines | `bitbucket-pipelines.yml` | merge into `bitbucket-pipelines.yml` |

Set `CSB_IMAGE_DIGEST` to the approved `sha256:` index digest (not a tag) and
`CSB_CI_APPROVED=true` only in the admitted repository. Bitbucket needs a
non-secret YAML substitution variable. GitLab needs an entrypoint override
and support for maintainer-only artifacts. Use disposable, resource-bounded
runners, full clone history, a matching Git owner, and deny analyzer egress.
Admission, fork restrictions and spending limits must be enforced outside PR
control. Pipeline-level variables are not an authorization mechanism.

All three use exact provider commits and `--allow-dirty` to ignore runner
outputs. Only committed objects are analyzed. They verify the resulting site
before delivery. Exit 1 means incomplete coverage, not approval; GitHub keeps
it advisory, GitLab and Bitbucket propagate it. Other failures stop delivery.

- GitHub: `CSB_COMMENT_APPROVED=true` enables one source-free bot comment
  (one bounded read, at most one write). Remove `pull-requests: write` when
  not commenting. No automatic upload on a public repository.
- GitHub/GitLab: `CSB_PRIVATE_ARTIFACTS=true` is for separately authorized
  **private** projects only. Everyone with artifact access must be authorized
  for all source, context, paths and revisions. Retention: one day. Otherwise
  GitLab retains the restricted summary only. Bitbucket retains only the
  restricted summary; configure provider retention before activation.
- A local site is **not** a public export. Never send it to the public
  workspace. Use the separate [public profile](../public-ci/README.md) for
  scoped, consented public evidence.

`publish-container.yml` belongs to the product release team, not consumer
repositories. Keep it here and inactive. It requires an independently
qualified source/tag, unused GHCR destination, protected `csb-release`
environment, explicit approval, and verified Rust, Alpine, binfmt and
BuildKit image digests. The disposable builder needs authorized ARM64
emulation. Verify the index, both platform digests, SBOM and attestations
before promotion. No `latest` tag or push trigger.

See the [CLI guide](../../docs/CLI_USAGE.md) for the local contract.
