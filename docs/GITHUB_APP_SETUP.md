# CodeShouldBehave GitHub App connection

The local browser app uses GitHub App device authorization by default. It is
not the hosted App. The local Rust server exposes an inactive setup page at
`/github-app/setup` but never accepts hosted credentials or webhooks.

## Registered public configuration

The owner supplied these identifiers and confirmed Device Flow enabled and installation on only `SSC-SDE/codeshouldbehave` on 2026-10-06:

- App: [codeshouldbehave](https://github.com/apps/codeshouldbehave)
- App ID: `5203296`
- Client ID: `Iv23liFILwUL4090Zfys`
- Public configuration: `config/github-app.json`

These are public identifiers. The broker accepts only the four documented public fields; secret-bearing configuration is rejected. Keep **Expire user authorization tokens** enabled. Minimum repository permissions are **Contents: Read-only**, **Pull requests: Read-only** and **Metadata: Read-only**. Installation permission and reviewer permission are checked separately.

## Use the local App connection

1. Start with `scripts/start_github_mvp.sh /absolute/path/to/clone`, or use the already running [local landing page](http://127.0.0.1:3195/).
2. Click **Connect GitHub**. The broker obtains a short-lived device code and shows only its human-facing user code.
3. Click **Authorize on GitHub**, enter the displayed code and approve the reviewer login on GitHub. Do not send the code or any credentials into chat.
4. Return to the app. Successful authorization displays **GitHub connected**. The repository list appears only when the current reviewer and this App can both access the operator-selected repository.
5. Select **Set up repository context** for an explicit committed scan boundary, or **Review PR** to fetch and analyze exact provider-reported commits. The approved dark `/workspace` is the review destination.
6. Use **Cancel authorization** for a pending login or **Disconnect** for a connected session. Reconnect after expiry or server restart. Disconnect clears local credentials; revoke the authorization on GitHub to remove the provider-side grant too.

This local device flow needs no App private key, client secret, HTTPS callback or webhook URL. Access/refresh/device tokens never enter browser responses, reports, repository files or logs. Access tokens live only in broker memory; refresh tokens are discarded. Git fetch receives an ephemeral, repository-scoped HTTP credential in its private environment; the Rust worker receives a separate credential-free environment. The broker does not fall back to the user's GitHub CLI credentials.

Grant checks use the current viewer's installations and accessible repositories on every protected operation, including selected context repos. Suspended/wrong-App installations, missing read permissions, revoked access and changed accounts fail closed. UI provider observations are cached separately from authority. Token expiry/401 clears or denies the connection; rate limits produce an unavailable state and require waiting.

[GitHub's device-flow documentation](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/generating-a-user-access-token-for-a-github-app#using-the-device-flow-to-generate-a-user-access-token) defines the client ID, polling interval and token exchange. Its [installation endpoints](https://docs.github.com/en/rest/apps/installations) support checking the App/viewer intersection.

## Operator boundaries

The repository root is configured by the trusted local operator, never a browser path. This profile uses the primary clone only; the multi-repo picker and hosted onboarding remain pending. Keep the service loopback-only. Replacing a running process discards its temporary review annotations and credentials; preserve needed review state before restarting. Generated artifacts and onboarding SQLite records remain on disk.

An explicit legacy profile remains available: `CSB_AUTH_PROFILE=gh-cli scripts/start_github_mvp.sh /path/to/clone`. Change profiles only after stopping the prior process. GitHub CLI is not needed for the App profile.

## Native hosted App · local integration candidate only

The native host, operator, recovery and PR worker build with `github-app`.
The preview worker also builds with `server`. The native database uses the
verified v25 migration chain. Never point the candidate at existing App
state. Use the pinned, networkless Linux launchers for actual hosted workers.

For a setup-only smoke on an approved private loopback with external egress
denied, set `SETUP_ORIGIN` to an HTTPS origin under the reserved `.test`
domain. These dummy values do not register the App or enable authorization,
dispatch, workers or public reports. Do not try to sign in against GitHub.

```sh
cargo build --locked --offline --features github-app --bin csb-app-host
umask 077
state=$(mktemp -d)
SETUP_ORIGIN=https://setup.example.test
printf '%s' 'synthetic-fixture-not-a-real-credential' > "$state/client-secret"
target/debug/csb-app-host --listen 127.0.0.1:18081 --state "$state/app" \
  --app-id 1 --client-id fixture --origin "$SETUP_ORIGIN" \
  --client-secret-file "$state/client-secret"
```

Omit dispatch and report options for the setup-only host. Open
`/github-app/setup` on private loopback to inspect onboarding. The capability
route (`/v1/github-app/capability`) reports activation off and Checks
unavailable; `/workspace` does not serve reports in this mode.

For the supported local review path, build and run the offline `csb`
review/verify/serve commands in the [README](../README.md); use only pinned
synthetic or independently approved commits and new private output paths.
An unsigned or private review directory is not a public site.

The authentication origin owns setup, web login with PKCE and signed event
intake. An administrator selects installed public repositories and confirms
scope before any source preview. Architecture acceptance, public source
consent and qualified operator activation are separate decisions. Dispatch
defaults to paused. No registration, permission or credential change is
part of this candidate.

For an authorized comparison, the provider pins the selected base, merge
base and head. An isolated worker compares the latter two without credentials
or a checkout. Only the consent-scoped public projection can reach the
separate, cookie-free report origin. Its story, design detail and permitted
excerpts are subject to publication, revocation and seven-day retention.
The advisory Check links to the review only after complete readback. It
uses source-free wording, not excerpts or reviewer-supplied text. Legacy
signed results retain their original detail links and conclusions.

The hosted candidate rejects private repositories and fork comparisons.
Use the [local CLI](CLI_USAGE.md) for private reviews. Do not publish private
output to the report origin or Pages. The hosted profile also needs Checks:
Write and webhook delivery; the local device-flow permission set is not
sufficient. Verify permission and event changes with the existing App owner
before asking any installation to grant them.

For a later approved public canary, keep Metadata, Contents, and Pull
requests at Read, and request only Checks: Write in addition. Keep user
authorization expiry enabled. Set the webhook to the approved dedicated
webhook origin at `/v1/github-app/webhook` and subscribe to `pull_request`, `check_run`,
and `repository`. Verify GitHub's installation, installation-repositories
and ping deliveries as well, including removal, suspension and deletion.
Use an authorized installation narrowed to one synthetic public repository.
Supply `--webhook-secret-file`, `--webhook-installation-id` and
`--webhook-repository-id` together. With all three omitted the route is absent.
A partial configuration fails startup. The receiver checks the exact pinned
identities and public visibility before durable intake and only persists a
public notification projection; a signed privatization or removal may only
fence the pinned repository. Do not point the App webhook at the ordinary
setup vhost. Use a dedicated no-log TLS ingress like
`templates/github-app/isolated-webhook-apache.conf`.
An App webhook is global: GitHub can still transmit private metadata to the
first TLS terminator. An application denial is not a provider-side filter.
Each affected installation owner must approve any new grant; the existing
private installation is not a canary. See `docs/MARKETPLACE_FIRST_LAUNCH.md`
for the approval gates.

## Separate private report viewer · local qualification only

`csb-app-private-reports` is a separate HTTPS origin behind an owner-managed
proxy, with its own private state and loopback listener. It is not a mode of
the public host, does not start workers, and does not admit private PRs. Do
not register a new GitHub App. The existing App would need a separately
approved callback on the private origin before actual GitHub sign-in:
`https://<private-origin>/v1/github-app/callback`. Keep the existing setup
callback unchanged. Forward the canonical `Host` from the trusted HTTPS
proxy and overwrite `X-CSB-Client-IP` with the proxy's trusted client
address for private login throttling. Never forward a client-provided value.
Suppress OAuth query strings, cookies, report IDs and private body content
in all ingress logs. Do not mount this origin on public Pages.

For offline local qualification, use an owner-only canonical state path
outside all public artifact roots, under a trusted non-replaceable parent.
Use a new state directory: the experimental unsigned schema is refused.
`stage` verifies a detached 64-byte Ed25519 signature over the exact
mode-0600 JSON input, using a pinned 32-byte raw verification key file.
Provision these files from a trusted, independently qualified producer
offline. The service never holds the signing key. A valid signature binds
the declaration and bytes, but does not independently qualify the producer.
Required fields are `schema` (`csb-private-report-input-v1`), `app_id`,
`engine_sha256`, `baseline`, `proposal`, `installation_id`, `repository_id`,
`viewer_ids`, `scope_sha256`, `expires_at_s` (UTC epoch seconds, at most seven
days ahead), and `resources`.
Each resource has a `resource` selector (`{"kind":"metadata"}`,
`{"kind":"detail"}`, `{"kind":"chunk","number":1}`, or `{"kind":"export"}`)
and a `body` string containing JSON or, for export, Markdown.

```sh
cargo build --locked --offline --features github-app --bin csb-app-private-reports
target/debug/csb-app-private-reports stage --state "$PRIVATE_STATE" \
  --app-id 5203296 --input "$PRIVATE_INPUT" --signature-file "$SIGNATURE" \
  --artifact-key-file "$ARTIFACT_KEY"
target/debug/csb-app-private-reports revoke --state "$PRIVATE_STATE" \
  --app-id 5203296 --report "$REPORT_ID" --artifact-key-file "$ARTIFACT_KEY"
```

The `stage` output is the opaque report ID. Keep it private. The viewer
routes are `/reports/<id>`, `/reports/<id>/detail`, `/reports/<id>/chunks/<n>`
and `/reports/<id>/export`; authentication and current repository access
are required on each request. `serve` also requires `--listen`, `--origin`,
`--client-id` and `--client-secret-file`; see its local usage. Never use
production credentials for synthetic qualification. Private source and
report IDs must not appear in Checks or public exports. Revocation removes
the staged resource payloads; expiry denies access before cleanup. Run
`prune-expired` periodically with the same state, App ID and artifact key;
each invocation deletes a bounded batch. Do not restore an artifact database
to service from a stale backup: keep the old origin off and restage into
fresh state only from a current verified allowlist and revocation record.
Do not copy this state to public hosting. Independent Linux, proxy, live
OAuth and producer provenance acceptance remain required before connecting
production or enabling private admission.

## Historical local device-flow evidence

The live device-code initiation and cancellation were verified against this
Client ID. Reviewer login, repository PR discovery and authenticated PR33
review succeeded. Those historical checks do not qualify current hosted
permissions, revocation or report delivery.
