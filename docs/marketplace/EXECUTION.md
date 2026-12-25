# First-launch execution packet — `release/rc2`, candidate `v0.2.0-rc.3`

Execution state: local only. The previous `v0.2.0-rc.1` publication and RC2 QA commit `3cc4381ce0` are immutable. This packet never authorizes a GitHub write, App change, charge, credential issuance, repository creation, DNS, deployment or publication. Use the exact locally attested source/archive and digests for separate approvals.

## 1. Materialize and qualify the synthetic canary

Run these commands in an already-approved no-egress environment with Git, Python and pinned Rust 1.87. An unused absolute scratch directory (`WORK`), local offline Cargo cache and the qualified CLI (`CSB`) are required. The commands never contact GitHub.

```sh
umask 077
python3 -I -B scripts/prepare_public_canary.py "$WORK/canary"
fixture="$WORK/canary"
git -C "$fixture" fsck --strict --no-reflogs
base=$(git -C "$fixture" rev-parse refs/heads/main)
head=$(git -C "$fixture" rev-parse refs/heads/canary/pr-101-normal)
"$CSB" review --repo "$fixture" --base "$base" --head "$head" --out-dir "$WORK/review"
"$CSB" verify --dir "$WORK/review"
```

Read the generator receipt under `.git/csb-fixture/` and `fixtures/canary/scenarios/`. The normal PR compares `main` to `canary/pr-101-normal`; fulfillment now requires both payment and reserved inventory. Verify exact revisions, evidence and advisory Check wording. Push the separately pinned `canary/pr-104-newer` as a second head only during the approved out-of-order delivery test. The draft, fork and private vectors exercise denial, not live installation of private or forked code. Abort on a stale/different selected base or head, unauthorized grant, wrong Check or report, or exposure of a rival/draft/withdrawn result; do not weaken the assertions. Use the exact revocation, expiry and signed readback/recovery expectations included in the fixture.

**Ownership blocker.** `SSC-SDE/csb-public-canary` is the approved name to prepare locally, not permission to create it on GitHub. A GitHub App installation is account-scoped. The protected `SSC-SDE` installation is identified in the private owner receipt, not this repository. A collaborator, fresh token, second same-account installation, or Marketplace purchase cannot authorize the canary. To preserve that grant, obtain approval to change the canary namespace to a separate owner-controlled account, create the public fixture repository there, and install the **same App ID `5203296`** on that account with only the new public repo selected. If the namespace must remain `SSC-SDE`, stop until the owner explicitly changes the no-grant-modification decision. A public CI/CLI-only trial can leave the grant untouched but does not qualify the existing hosted App.

## 2. Qualify native polling first; keep the App-wide webhook off

For a separate public-only installation, leave App webhook delivery disabled in GitHub. Omit all three `--webhook-*` options on `csb-app-host`; with the standard execution options, the dispatcher still polls enabled operator grants and does not mount or drain a webhook inbox. Start with `--dispatch-mode paused`. Verify the exact separate selected installation and repo, published HTTPS readback, signed activation, and the source worker sandbox before switching to `consented`. Do not enable or renew any grant for the protected private installation. A polling result is not a webhook qualification.

Allow for provider pagination and the hourly inventory sweep. Exercise same-repo public open and update, draft/fork exclusion, provider revocation, report expiry and host restart; verify no disabled or stale grant mints work or regains report access. Pause the dispatcher and revoke only the canary grant for rollback; keep the App webhook off.

## 2a. Optional webhook qualification requires a separate privacy decision

1. Supply an independently qualified Linux host and native App/worker/report binaries, verified TLS names and certificate, private loopback, hard-zero quotas, approved GitHub egress, and current rollback pins. Qualify positive and negative routing, withdrawal, current provider authorization, source-worker isolation and pause on that exact host. Use `csb-app-operator verify-evidence` and keep dispatch paused until the separate activation decision.
2. Install the webhook-only template `templates/github-app/isolated-webhook-apache.conf` on a dedicated TLS socket/process. Bind the App runtime privately; pass the exact new installation and repository IDs via `--webhook-installation-id` and `--webhook-repository-id` together with `--webhook-secret-file`. Use trusted owner-only state paths and secrets. Do not publish a generic setup listener, Marketplace listener or private viewer on this webhook vhost. No other route on the webhook origin.
3. Independently attest the **entire** delivery path: GitHub TLS termination, proxy, App listener and OS. No CDN, shared load balancer, WAF, body inspection/dump, request or payload logging, error tracking, distributed tracing, swap or crash dumps carrying bodies, spool files, packet captures, raw requests in queues/backups, or inherited diagnostics. Bound connections, header/body time and size at ingress; restrict network access between dedicated ingress and the exact loopback backend. Audit transient handling of private deliveries with synthetic sentinel negatives. Never use an actual private payload for qualification.
4. GitHub sends App webhooks globally. Even with a separate canary installation, GitHub can transmit the existing private installation's metadata to the approved first TLS terminator. Signed pre-storage rejection protects downstream analysis and durable state, not transport from GitHub. If transient private delivery is not explicitly acceptable on this isolated endpoint, keep the App webhook off; an independently approved discovery-only canary may qualify polling, not the webhook. For zero delivery with the same App and active App-wide webhook, owner approval to withdraw/suspend the protected installation or its private grant would be required, and is not recommended under D1.
5. Only with approval: in the existing App General and Permissions pages keep App identity, device flow, token expiry and the existing reads. Add Checks **Read and write**; only the approved public installation should accept it. Expect GitHub to notify existing installation owners automatically; do not accept the new grant on the protected private installation. Configure native setup `/github-app/setup`, its callback `/v1/github-app/callback`, and the approved dedicated native webhook HTTPS URL ending `/v1/github-app/webhook`. Keep OAuth-on-install and redirect-on-update off; setup initiates OAuth. Subscribe to `pull_request`, `check_run`, and `repository`; verify signed ping and the provider-delivered installation and repository-selection notifications. Keep private admission disabled and the separate private-viewer callback unset. Do not point Marketplace events at this URL.
6. With a separate activation approval: enable only the pinned public grant with signed operator evidence. Run the synthetic workflow and confirm signed exact readback, revocation, expiry, blocked restore and no impact on the protected private installation.

**Native rollback:** pause dispatch and disable the App webhook first; remove its URL/event changes and restore Checks **No access** only under authorization. Revoke only the new public canary consent/activation; preserve revocations, legitimate prior device flow, existing App ID and private grant. Do not restore older snapshots as live authority. Verify blocked report readback before restarting anything.

## 3. Marketplace listing — separate authority and release approval

Use the existing draft at `https://github.com/marketplace/codeshouldbehave/edit`. It was observed as unpublished with no plans. On approval, record prior copy and URLs; prepare exactly the **Free / $0 / no trial** plan in [the first-launch proposal](../MARKETPLACE_FIRST_LAUNCH.md). Qualify the separate `csb-marketplace` service, its lifecycle secret, the current GitHub API and OAuth token revocation, and the provider's draft purchase/cancellation flow before entering the listing webhook. The seller webhook is not the App event receiver. Marketplace state cannot grant repository permissions, publish a report, activate a job or spend money. Keep the purchase path unavailable when identity, paid/trial status, chronology, current subscription, installation, or cancellation evidence is unclear.

For the first Marketplace launch, the GitHub App Setup URL must be `https://<approved-marketplace-origin>/github-app/setup` and both the Marketplace and native `/v1/github-app/callback` URLs must be registered on the same App. The Marketplace origin performs one-shot same-site PKCE, proves the subscription and revokes that token before provisioning, and hands off only the installation hint to the separately approved native setup origin. No shared browser state or repo authorization is forwarded. Mount `templates/github-app/marketplace-apache.conf` only on the Marketplace origin. Use the seller hook URL `https://<approved-marketplace-origin>/v1/marketplace/webhook` and its own signing secret. If no public Marketplace OAuth origin, draft plan ID or verified provider semantics exist, leave these settings unset.

Local operator command shape (run only with synthetic inputs until live approval):

```sh
csb-marketplace --listen 127.0.0.1:18084 --state "$PRIVATE_MARKETPLACE_STATE" \
  --app-id 5203296 --client-id "$APP_CLIENT_ID" \
  --private-key-file "$APP_PEM_FILE" --client-secret-file "$APP_SECRET_FILE" \
  --webhook-secret-file "$MARKETPLACE_WEBHOOK_SECRET_FILE" --free-plan-ids "$APPROVED_FREE_PLAN_ID" \
  --onboard-origin "$MARKETPLACE_ORIGIN" --native-setup-origin "$NATIVE_SETUP_ORIGIN"
```

Use a fresh dedicated owner-only directory and compatible GitHub App PEM; do not reuse the native App database or webhook secret. Both origins must be approved HTTPS origins; without the paired origin flags no onboarding routes are mounted. The receiver reconciles at most eight previously bound accounts per 15-minute pass (at most two lookup requests each), refuses to infer entitlement on an unavailable provider, and prunes expired records and checkpoints SQLite. Qualify the actual backup purge and token-revocation failure procedure before launch. The PKCE callback's local success and the plan receipt never by themselves grant repository authorization or activate a native job.

Before requesting first publication, verify the approved visibility, zero-cost plan, actual onboarding, privacy, support and security routes and live backup/purge limits against [the policy copy](PRIVACY_AND_COMPLIANCE.md). Complete the owner compliance questionnaire and Marketplace agreement truthfully; approve actual final synthetic screenshots with an isolated browser. Never use a release's local screenshots as proof of production. Ask for separate approval for the exact listing/plan IDs and publication action. No creation of a paid plan, purchase, auto-conversion or billing system.

**Marketplace rollback:** pause admission on that origin, preserve the newest verified cancellation and binding fences, reconcile before resume, and deactivate only the new seller webhook if authorized. Restore the saved draft copy in place. Do not delete or replace App `5203296` or its listing; GitHub plan retirement cannot recall an existing customer's subscription. Never resume from an older entitlement backup until newest revocations have been reapplied and read back.

## 4. Other distribution release gates

- **Source/CLI:** qualify the archive of the exact new commit before any promotion. Do not republish RC1 or RC2 QA bytes under the new name. macOS ad-hoc code signatures are not Developer ID signing, notarization or supported-version execution. Require an approved trust workflow or publish source only.
- **Linux/OCI:** require verified native Linux AMD64 and ARM64, native worker isolation, locked offline Cargo sources and preloaded verified OCI/APK inputs. No network base resolution, live runners, emulation-as-native claims, pulls, or build-at-push. Record exact manifests, ELF minimum compatibility, SBOMs and rollback digests before separately approved promotion.
- **Pages and A2:** use an independently verified no-egress browser with intact sandbox for desktop and 390 px paths. Approve exact current-generation digest, retained-report/withdrawal readback, and rollback prefix against current verified Pages state. No production URLs should advertise the preview until approved.
- **M1:** preserve the 50 prepared controlled cases and the separate existing provenance receipts. Independent truth/reviewers, lawful custody of eight held-out PR pairs, governing ADR-005 records, frozen limits/provenance and qualified isolated execution remain mandatory. Make no acceptance or scoring claim from fixture preparation.
