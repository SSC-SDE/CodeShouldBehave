# Marketplace public canary: GitHub Checks only

This profile is for the first public synthetic installation of the existing CodeShouldBehave App (`5203296`). It is not a private-repo service or blanket installation activation. Keep installation `168299318` and its private grant unchanged. Do not mount private report hosting, a report listener, or the App webhook. The Marketplace seller webhook is separate.

## App settings and installation

- Keep `Metadata: read`, `Contents: read`, `Pull requests: read`, device flow, and user-token expiry unchanged. Add only `Checks: read and write`. Keep App-wide webhook delivery off and event subscriptions empty. Do not approve new permissions on `168299318`. Existing customers may be notified of the App registration change; verify the protected installation still has its original effective permissions before continuing.
- Install the **same App** on a separate verified owner-controlled account, select only its synthetic public repository, and record the installation and repository numeric IDs. Never widen the protected installation to accommodate this canary. No forked, draft, or private PRs qualify.
- Use the qualified native HTTPS origin's `/github-app/setup` and `/v1/github-app/callback`. Use a distinct Marketplace HTTPS origin for the seller receiver `/v1/marketplace/webhook`, not the App webhook. Before configuring it, confirm the exact callback URI from `csb-marketplace`/the running service, prove domain ownership, TLS, authenticated OAuth, signed provider delivery and live free-plan reconciliation. Do not infer repository access from a purchase or Marketplace handoff.

## Run with dispatch paused first

Use a dedicated Linux host with verified zero-spend controls, isolated unprivileged `bubblewrap`, Python, and `prlimit`. Keep state directory and secret files owner-only. Require a dedicated uid, no swap or core dumps containing customer data, no request-body/application token capture, and a restrictive HTTPS reverse proxy. Do not mount customer data or secrets into the worker. Use a fresh SQLite directory rather than importing one containing hosted reports. Install only signed/verified executables and exact launcher hashes. Variables below stand for operator-provisioned values, not suggested endpoints or credentials.

```sh
csb-app-host --listen 127.0.0.1:18083 --state "$CHECKS_STATE" \
  --app-id 5203296 --client-id "$APP_CLIENT_ID" --origin "$NATIVE_SETUP_ORIGIN" \
  --client-secret-file "$APP_OAUTH_SECRET_FILE" --app-private-key-file "$APP_PEM_FILE" \
  --checks-installation-id "$PUBLIC_INSTALLATION_ID" --checks-repository-id "$PUBLIC_REPOSITORY_ID" \
  --python "$PYTHON" --preview-launcher "$PREVIEW_LAUNCHER" --preview-engine "$PREVIEW_ENGINE" \
  --preview-sha256 "$PREVIEW_SHA256" --pr-launcher "$PR_LAUNCHER" --pr-engine "$PR_ENGINE" \
  --pr-sha256 "$PR_SHA256" --dispatch-mode paused
```

The target bound to consent and activation is `https://github.com`. The activation remains separately signed by the operator, with independent engine and host qualification. Do not reuse a report-host attestation; qualify exact Check readback, real browser presentation, worker isolation, pause/revocation and recovery for this profile. If a governing gate still explicitly requires an externally hosted report, obtain approval to replace that **delivery-specific** proof with Check API readback plus rendered UI and a no-retained-report test. This does not waive ADR-005, privacy, host, cost or independent acceptance.

After consent and signed canary authorization, switch to `--dispatch-mode consented`. Polling discovers public same-repository PRs (not an immediate webhook). PR, comparison, tree and object reads are anonymous in this profile, so a change to private visibility cannot be bypassed with App or OAuth credentials. Anonymous GitHub rate limits are shared by IP; qualify the synthetic workload without bypassing them. Exact repository-scoped installation credentials are still checked and required to write Checks. Do not represent a neutral Check as approval or a security verdict.

## Seller draft copy

Keep the existing **Free ($0), no trial** plan. Do not create a second plan. The older public-report copy is historical; do not paste it into the listing.

- **Name:** CodeShouldBehave.
- **Short description:** Advisory architecture review for Rust pull requests, directly in GitHub Checks.
- **Features:** Compare architecture before and after a PR; see added, removed and modified components and dependency changes. Review possible changes in control flow and compatibility against bounded static evidence. A neutral Check is not merge approval, a runtime test or a security verdict.
- **Onboarding:** Install on a supported public repository you administer. Select the paths to review, confirm the proposed architecture and authorize GitHub Check output. Check the PR’s **Checks** tab after polling processes an eligible PR. Forks, draft PRs and private repositories are not supported by the canary.
- **Support:** [GitHub Issues](https://github.com/SSC-SDE/CodeShouldBehave/issues) for non-sensitive examples. For vulnerabilities, use the [security policy](https://github.com/SSC-SDE/CodeShouldBehave/security/policy), not a public issue.
- **Privacy disclosure:** The isolated worker handles relevant committed content and exact Git revisions temporarily. CodeShouldBehave does not retain source archives, diffs, snapshots, excerpts or review reports. GitHub stores Check results. CodeShouldBehave retains scoped operational and entitlement records, kept separate from repository permissions. Before publishing, add the actual operator contact, subprocessors, operational-data and backup timelines, and verified deletion procedures; do not present this draft as a live policy.
- **Submit only after:** Publish verified onboarding and privacy URLs, capture the actual Check with a synthetic PR, qualify OAuth and the signed Marketplace purchase/cancellation receiver, and confirm service availability complies with the Marketplace rule against preview/invite-only listings. The one-repository canary alone is not that availability evidence.

## Data retention and rollback

- Source and PR analysis output: RAM/pipes and worker tmpfs only; never a public or private Casebook, artifact store, or outbox. The setup preview lives in a bounded, expiring in-memory cache. Durable state is limited to OAuth replay protection, approved scope and component decisions without source evidence, installation/consent revisions, cursors, budgets, job and Check identity. GitHub retains the advisory result in the repository.
- Verify a real PR and a subsequent head, exact Check output, lost response/restart, absence of stale success and duplicate Checks, unauthorized repo/scope denial, revocation, cleanup and log/backup exclusions. Confirm with live GitHub UI before using a screenshot in the existing Marketplace draft. Keep its existing `$0` Free plan; wait to submit until the seller lifecycle and onboarding work end to end.
- Rollback: stop or pause the worker, revoke only the synthetic canary’s consent and optionally uninstall only that canary installation. Disable the seller receiver before rolling back its config; preserve the latest cancellation and authorization fences. Keep the App webhook off and do not restore older live grant state. Previously published GitHub Checks are subject to GitHub’s retention; disabling the App stops future reviews, not historical readback. The RC5 artifacts and public demo are unrelated and must not be rolled back for a canary failure.
