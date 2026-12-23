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
printf '%s' 'synthetic-fixture-not-a-real-credential' > "$state/client-secret"
target/debug/csb-app-host --listen 127.0.0.1:18081 --state "$state/app" \
  --app-id 1 --client-id fixture --origin "$SETUP_ORIGIN" \
  --client-secret-file "$state/client-secret" --dispatch-mode paused
```

Open `/github-app/setup` at the private loopback listener for onboarding.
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

## Historical local device-flow evidence

The live device-code initiation and cancellation were verified against this Client ID. Reviewer login and repository PR discovery also succeeded. Authenticated PR33 fetch, generation and dark-workspace source review succeeded. Fork and revocation cases remain tracked in [connection evidence](evidence/github-app-local/acceptance.md). Registration alone does not complete the Phase 3 release or real HLD/LLD features.
