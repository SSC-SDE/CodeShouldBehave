<a href="https://ssc-sde.github.io/CodeShouldBehave/"><img src="docs/readme/banner.png" alt="CodeShouldBehave" width="100%"></a>

## See how a Rust pull request changes behaviour.

Compare two commits without running the code.

<a href="https://github.com/marketplace/actions/codeshouldbehave-architecture-review"><img src="docs/readme/action.png" height="30" alt="GitHub Action v0.2.1"></a>
<a href="https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/v0.2.0-rc.6"><img src="docs/readme/cli.png" height="30" alt="Linux CLI RC6"></a>
<a href="https://github.com/SSC-SDE/CodeShouldBehave/pkgs/container/csb"><img src="docs/readme/docker.png" height="30" alt="Docker RC6"></a>
<a href="LICENSE"><img src="docs/readme/license.png" height="30" alt="MIT license"></a>

<a href="https://ssc-sde.github.io/CodeShouldBehave/#report">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/readme/Tide.png">
    <img src="docs/readme/demo.gif" width="100%" alt="Before, a blank order reached storage. After, validation returns an error before save_order. Nonblank orders still reach storage.">
  </picture>
</a>

**[Explore the interactive report →](https://ssc-sde.github.io/CodeShouldBehave/#report)** · [See the GitHub summary](https://github.com/SSC-SDE/CodeShouldBehave-Action/actions/runs/53285322272) (sign-in required)

## What changed for the caller?

- **Build time:** `submit_order` now returns a `Result`.
- **Runtime:** Blank orders return an error before reaching storage.
- **Review focus:** Could the caller still send a confirmation?

## Review your first pull request

Save this as `.github/workflows/review.yml` in a public Rust repository.

```yaml
name: Behaviour review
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
      - uses: SSC-SDE/CodeShouldBehave-Action@0c0d4874f857f40a31e90ce2937b7bbe32ac966d # v0.2.1
```

Open a PR from a branch in the same repository, then go to **Checks → Behaviour review → Summary**. The Action skips forks and private repositories. No checkout, secrets or write permissions required.

<details>
<summary><strong>Run locally with the Linux CLI</strong></summary>

[Download and verify v0.2.0-rc.6](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/v0.2.0-rc.6) for AMD64 or ARM64. Put `csb` on your `PATH`. From a clean checkout with at least two commits:

```sh
csb review --repo . --base "$(git rev-parse HEAD~1)" \
  --head "$(git rev-parse HEAD)" --out-dir review/
csb verify --dir review/
csb serve --dir review/ --open
```

Use a new or empty output directory. Exit code `1` from `csb review` means coverage is incomplete. Keep the generated report private if it contains private source.

For coding agents, the [local MCP development build](docs/MCP_USAGE.md) compares two commits and returns a four-line brief. Interactive HTML is opt-in and stays on your machine.

</details>

<details>
<summary><strong>Get the Docker image</strong></summary>

Use `ghcr.io/ssc-sde/csb:latest` for the default Linux AMD64 or ARM64 image. Pin RC6 explicitly to keep the same interactive report across updates:

```sh
docker pull ghcr.io/ssc-sde/csb:v0.2.0-rc.6
docker run --rm ghcr.io/ssc-sde/csb:v0.2.0-rc.6 version
```

For a reproducible pull, pin the multi-platform digest:

```sh
docker pull ghcr.io/ssc-sde/csb@sha256:a04f547c4e765174ab1142dfe48a46207b607fcb37b335c34f389512c75d3970
```

</details>

## Four themes, one review

Switch themes without losing your place. Select a screenshot to see it at full size.

| [![Tide: light teal report](docs/readme/Tide.png)](docs/readme/Tide.png) | [![Signal: dark report with amber accents](docs/readme/Signal.png)](docs/readme/Signal.png) |
| :---: | :---: |
| **Tide** | **Signal** |
| [![Bloom: rose report with serif headings](docs/readme/Bloom.png)](docs/readme/Bloom.png) | [![Blueprint: high-contrast blue report](docs/readme/Blueprint.png)](docs/readme/Blueprint.png) |
| **Bloom** | **Blueprint** |

<details>
<summary><strong>What the analysis can and cannot tell you</strong></summary>

The diagrams compare source paths, not recorded executions. For supported Rust changes, you can follow a new early return before a direct call **Side by side**, in **Shared lanes** or through a **Walkthrough**. Other changes use plain comparisons.

**Balanced**, **Optimistic** and **Pessimistic** change the review questions, not the findings. Local reviews cover up to 1,000 changed files within size limits. Check **Coverage and provenance** for gaps.

The GitHub Action compares the exact base and head. Findings are advisory, not merge approval. Processing failures fail the job. The Action does not host reports.

</details>

<details>
<summary><strong>Documentation and contributing</strong></summary>

- [GitHub Action setup](https://github.com/SSC-SDE/CodeShouldBehave-Action#readme) · [CLI and Docker releases](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/v0.2.0-rc.6)
- [Interactive demo](https://ssc-sde.github.io/CodeShouldBehave/#report) · [Full sample report](https://ssc-sde.github.io/CodeShouldBehave/home/sample.html)
- [Build and contribute](CONTRIBUTING.md) · [Report a security issue privately](SECURITY.md) · [Changelog](CHANGELOG.md)
- [MIT license](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.md) · [Font notices](src/fonts/README.md)

Created by Shankhya Subhra Chatterjee. Contributor attribution is retained in the license.

</details>

<p align="center"><em>Made for humans by humans with love.</em></p>
