# CodeShouldBehave for coding agents

`csb-mcp` is an experimental local stdio MCP server. The agent client starts it as a subprocess; there is no server URL or CodeShouldBehave account. This separate release uses the RC5 analysis engine and does not change the published CLI, container, or Marketplace Action.

## Install and connect

1. Download the archive for your system and `SHA256SUMS` from the [MCP v0.1.0 prerelease](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/csb-mcp-v0.1.0).

   | System | Archive |
   |---|---|
   | macOS 15, Apple Silicon | `csb-mcp-v0.1.0-aarch64-apple-darwin.tar.gz` |
   | Ubuntu 22.04, x86-64 | `csb-mcp-v0.1.0-x86_64-unknown-linux-gnu.tar.gz` |
   | Ubuntu 22.04, ARM64 | `csb-mcp-v0.1.0-aarch64-unknown-linux-gnu.tar.gz` |

   Put the archive and checksum file in a fresh directory. On macOS, run `shasum -a 256 -c SHA256SUMS --ignore-missing`; on Linux, run `sha256sum --ignore-missing -c SHA256SUMS`. Confirm **your archive** reports `OK`, then extract it and install the binary to a directory you own:

   ```sh
   tar -xzf "$ARCHIVE"   # Set ARCHIVE to the filename from the table.
   mkdir -p "$HOME/.local/bin"
   install -m 755 csb-mcp "$HOME/.local/bin/csb-mcp"
   "$HOME/.local/bin/csb-mcp" --version
   ```

   The macOS archive is not Apple-notarized. No Windows or Intel Mac binary is provided. For a source install from the published tag instead, use Git, Rust 1.96.0, and Cargo:

   ```sh
   cargo +1.96.0 install --locked --git https://github.com/SSC-SDE/CodeShouldBehave.git \
     --tag csb-mcp-v0.1.0 --bin csb-mcp flowdiff
   ```

2. Choose one trusted, standalone Git clone and a private cache directory outside it, then create the cache directory with owner-only permissions:

   ```sh
   mkdir -m 700 "$HOME/.csb-mcp-orders-cache"
   ```

3. Add a local **stdio** server in your MCP client. For clients that use an `mcpServers` JSON object, use absolute paths (the client usually does not expand `~`):

   ```json
   {
     "mcpServers": {
       "codeshouldbehave": {
         "command": "/absolute/path/to/.local/bin/csb-mcp",
         "args": ["--repo", "/absolute/path/to/orders", "--cache-dir", "/absolute/path/to/.csb-mcp-orders-cache"]
       }
     }
   }
   ```

   Name another server entry and give it a separate cache if you want to authorize another repository. Don’t expose the stdio server over HTTP.

4. Resolve the two commits locally (`git rev-parse main`, `git rev-parse HEAD`). Ask your agent:

   > Use CodeShouldBehave's `review_commits` tool to compare these exact commits. Show me its four-line brief first, including coverage. Then check the source only if I ask.

   The tool takes `base` and `head`, both full 40-character commit IDs. It compares those snapshots directly, not the merge base. It does not fetch refs or analyze dirty files.

## What the reviewer gets

The first screen is four lines: **observed Rust components**, **dependency candidates**, **one behavioural signal and a question**, and **coverage**. Component samples use `+`, `−`, and `~` for observed additions, removals, and modifications; incomplete coverage can hide changes. The dependency line shows at most one removal and one addition and skips shared call names where it cannot pick a unique definition. Even unique matches are not resolved calls. The behaviour line points to an available source location, not a runtime conclusion. The five-to-ten-second target is reading time, not an analysis latency guarantee.

Clients negotiating MCP `2025-06-18` or newer supported versions also get structured fields with the exact commit IDs, engine outcome and coverage counts. Incomplete analysis returns a brief with a warning, not a successful coverage claim.

## Enable interactive HTML (optional)

1. Create a private report directory outside the repository:

   ```sh
   mkdir -m 700 "$HOME/.csb-mcp-orders-reports"
   ```

2. Append `"--reports-dir", "/absolute/path/to/.csb-mcp-orders-reports"` to the MCP server's `args` array and restart the client connection. On Unix the directory must not grant permissions to group or other users. Use a folder you control; a symlink is not accepted as the output directory.
3. Ask your agent: **“Generate the interactive CodeShouldBehave report for the same two commits and show me the storyboard link.”** `generate_interactive_report` takes the same `base` and `head` as `review_commits`. It writes a new report directory each time and returns the local path, a browser URL on Unix, and any incomplete-coverage warning. The brief tool still does not write reports.
4. Open the full browser URL to see the Architectural Storyboard with the brief's behavioural finding expanded. If there is no supported behavioural finding, the link opens the storyboard overview. If the client blocks `file://` links, paste the URL into your local browser. If the browser restricts local files, run `csb serve --dir "<directory containing index.html>" --port 0` with a compatible CLI and append `#` plus the returned `entry_fragment` to the printed URL. The MCP server does not launch a browser, run an HTTP server, or upload the report. Delete report directories you no longer need.

## Design and privacy

- **Reuse the engine.** The server calls the typed Rust analysis interface. No second analyzer, HTML scraping, or separate CLI installation.
- **One repository per process.** Only the operator configures filesystem paths. Use a trusted checkout, cache, and report directory. Tool calls cannot fetch or write to GitHub. This is not a sandbox against someone who can modify those directories.
- **Small output.** No source excerpts or HTML are returned to the client. An explicitly requested report and its companion files can contain source and should stay private. Paths and call names in tool results can still be sensitive; the client's model-provider settings govern where those results are sent.
- **Bounded local work.** Requests are processed serially. The server has a 16 KiB input frame limit and a 45-second cooperative analysis deadline in addition to the engine's limits. The deadline is not a hard process kill, and the client may have a shorter timeout.
