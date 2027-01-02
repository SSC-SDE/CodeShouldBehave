# Historical Linux release checkpoints

For current downloads and checksums see the [interactive CLI release](https://github.com/SSC-SDE/CodeShouldBehave/releases/latest).
The following records describe earlier canary builds and the retired hosted
workspace. Their deployment claims apply only to the recorded runs.

CodeShouldBehave is the public MIT-licensed project at
https://github.com/SSC-SDE/CodeShouldBehave (repository ID 1423092555).

The Linux candidate is built from exact public commit
`2917f1bb352bd5cee38d5da9be5bf79817434eab`, including Studio HLD and the MIT
owner/contributor notices. The trusted workflow is manually dispatched on main;
it does not activate automatic PR analysis or deploy a dashboard.

Build run: https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/39753808150

Attempt 1 stopped before compilation because the operator observation used a
UTC offset rather than the required Z format. Attempt 2 uses the corrected,
locally verified observation. USD 0 Actions/Packages stops remain enabled.

Historical releases retain their old repository signer identities. Their
signatures are not rewritten to match the renamed repository. New engine pins
must refer to the new build's exact commit, artifact hashes and signer workflow.

Attempt 2 passed build and attestation. Downloaded source/runtime checksums match;
`gh attestation verify` passed for the Linux archive with exact source and signer
commit constraints and hosted runners required.

Release: https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/canary-2917f1bb352b

Updated `.codeshouldbehave/engine-pins.json` binds the new release and signer.
Merge this pin update before running the existing manual sandbox preflight.
Successful compilation and signatures do not substitute for that native startup
check or for the later PR-to-dashboard acceptance. No automatic PR workflow or
Pages deployment is enabled by this change.

The unchanged bootstrap also passed against the actual published download URLs,
verified the offline signature and ELF identities, and extracted the pinned
binaries locally. Native Linux execution remains the next manual preflight.

## Native startup verified

Public PR #1 merged at `ad26461d57b58da1b3782c3854e57672ee9e82b2`.
[Manual preflight 39756007309](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/39756007309)
passed on that exact commit: signed Ubuntu Bubblewrap provisioning, the unchanged
credential-free empty sandbox, release download/signature verification and actual
`flowdiff --version` execution inside the networkless sandbox.

This proves startup compatibility, not complete PR analysis. Repository policy,
accepted component context, controller installation, Pages/check publication and
end-to-end acceptance are still pending. No automatic PR trigger is installed.

## Refresh after PR #5 — 2026-10-24

PR #5 merged at `39b89ac088beb8823da738e9587c6ab07c315676` (provider verified).
Fresh account UI observation confirmed GitHub Free and account-wide Actions and
Packages budgets at USD 0, Usage blocked. Existing controls were not changed.
The observation remains private and expires after twelve hours.

[Build 40087980741](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/40087980741)
at that exact source passed on attempt 2. Attempt 1 stopped before compilation
on a budget proof digest mismatch from trailing-newline transport; exact-byte
normalization corrected the proof without relaxing its guard. Public contract
tests, Ubuntu 22.04/Rust 1.87 build and hosted attestation passed.

[Canary release](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/canary-39b89ac088be)
contains both exact manifest-root corrections. Downloaded asset checksums and
hosted public provenance passed verification with exact signer/source digests.
Engine pins and the disabled setup proposal now reference this package.
The unchanged bootstrap passed against the published URLs. Native startup passed
in [preflight 40088281103](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/40088281103)
on pin commit `e90ef4b6317451a4f6a0bd55155dc561109d6bcc`: signed Ubuntu
Bubblewrap installation, credential-free/networkless sandbox and actual
`flowdiff --version` execution all passed. This proves package startup, not a
complete live PR-to-dashboard journey. Activation remains off.

## Refresh after PR #9 — 2026-10-25 UTC

PR #9 merged at `6b2734e73ee14257858394ad67b672d0487b4d2f`, provider verified.
Fresh GitHub account UI inspection confirmed GitHub Free and account-wide USD 0
Actions/Packages budgets with Usage blocked. Controls were not changed.

[Build and attestation 40221410115](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/40221410115)
passed from that exact merge. Source/runtime checksums and offline attestation
verification passed with exact source and signer digests, the trusted workflow
identity and hosted runners required.

[Signed canary release](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/canary-6b2734e73ee1)
includes the native changed-path priority, public catalog paging priority,
worker sampling race fix and bounded public projection. Both engine-pins and
active public-ci engine configuration now select it on phase-6. Fresh runtime
budget evidence and its digest are updated together; policy, scope and operation
consents are unchanged. Historical setup proposals remain historical.

Native sandbox [preflight 40221747369](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/40221747369) passed on exact pin commit
`84ab8516e63d779dcd52936b7e02e5431437b469`: verified release download,
credential-free/networkless Bubblewrap sandbox and actual native binary startup.
Live PR-to-Pages acceptance requires the
pin update merged into main: the controller intentionally rejects non-default
branch runs. No branch result is claimed as a successful live deployment.

### Runtime observation correction after live attempt

The new release and sandbox preflight remain valid. The runtime observation
refresh in the pin update was incorrect for an already activated signed ledger:
it changed its immutable budget identity. Live controller `40222027727` refused
before analysis. PR #11 restores the original runtime budget identity while
retaining the new engine pins. The fresh release-build proof stays separate.
An existing attested activation may outlive the observation expiry with unchanged
policy and maintained hard-zero controls; initial activation still requires fresh
proof. This does not assert current billing controls from historical evidence.

## Corrected signed-engine release after PR #13

PR #13 merged at `3983c86730f275015a8eebf0a59cd2f55770213a`.
[Build/attestation 40223827336](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/40223827336)
passed using the still-fresh independent USD 0 release observation.
[Release canary-3983c86730f2](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/canary-3983c86730f2)
passed archive checksums, exact hosted source/signer provenance and actual-URL
production bootstrap. The extracted publisher script matches the corrected source
byte-for-byte. Only engine pins change; runtime budget, original controller hash,
policy, context, receipt identity and consent remain unchanged.
Native sandbox preflight and the pin merge are the next checkpoints. Live dashboard
acceptance is not yet complete.
Native sandbox preflight `40225424957` passed on pin commit
`9808b790ce547c5ab8597b270d29060a5470a5cf`. PR #14 contains the reviewed
engine-only deployment change. Live acceptance remains pending its main merge.

## Recovery release — 2026-10-26

Current candidate: [canary-56b23fc7edf2](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/canary-56b23fc7edf2),
source `56b23fc7edf29ad4521f3a1ea603d215c75965ef`.
[Build and attestation 40270731162](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/40270731162)
passed, including the fresh hard-zero gate and public contract tests. Checksums
and exact-source hosted provenance independently verified. This adds explicit
signed-intent recovery and category-only Pages diagnostics. The pending pin
update does not change scope, consent, controller or runtime budget identity.
Live Pages recovery and PR #15 HLD/LLD/source acceptance remain unverified.

Published bootstrap and helper byte comparison passed.
[Native preflight 40271067920](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/40271067920)
passed on `e3d0cdf9c59a3fdb2baaf0cf384a9890d134edf2`.
[Pin PR #17](https://github.com/SSC-SDE/CodeShouldBehave/pull/17) is ready for
owner merge. PR #15 remains unchanged and unmerged.

## Pages commit-version correction — 2026-10-26

[canary-54b841656901](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/canary-54b841656901)
is built from merged PR #18, exact source
`54b841656901147f77ba405e37cac8e9cead6440`.
Build/tests/attestation `40272553688`, archive checksums and exact-source hosted
provenance passed. Native sandbox preflight `40272854755` passed on pin commit
`6e1fe301511ff714c1a82803b8f80a6ad39a9041`, including published bootstrap
and networkless ELF startup. USD 0 controls were rechecked before dispatch.
[PR #19](https://github.com/SSC-SDE/CodeShouldBehave/pull/19) selects this engine
without altering workflow, scope, consent, runtime budget or signed history.
Live recovery and PR #15 HLD/LLD/source navigation still require verification.

## Empty marker readback release — 2026-10-26

[canary-c35deed32251](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/canary-c35deed32251)
is built from merged PR #20, `c35deed322516d80c0b821645b40449dc475c96c`.
Build/tests/attestation `40284382933`, exact-source hosted signature checks,
archive checksums and published production bootstrap passed.
Native networkless sandbox startup `40284804053` passed on pin commit
`a14c40d78ea67039b78ea88d4a9b7233eb9aa963`. Fresh UI-observed release budget
evidence expires 2026-10-26T19:12:17Z; runtime budget identity is unchanged.
[Pin PR #21](https://github.com/SSC-SDE/CodeShouldBehave/pull/21) is ready for
owner merge. Signed promotion and final automatic PR check link are pending.

## Explicit check report-link release — 2026-10-26

[canary-bb0bfa67cb62](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/canary-bb0bfa67cb62)
is built from merged PR #22, `bb0bfa67cb629a375f50459691b25c7a76f82e6e`.
Build/tests/attestation `40287232950`, exact-source hosted signatures, checksums,
published production bootstrap and helper byte comparison passed.
Native networkless sandbox startup `40287650116` passed on pin commit
`7b9afa5d23795c38b008d418c3ab550a9b79cf6c`. Hard-zero controls rechecked;
release evidence valid until 2026-10-26T19:12:17Z.
[Pin PR #23](https://github.com/SSC-SDE/CodeShouldBehave/pull/23) is ready for
owner merge. Signed recovery and report publication already pass; actual check
summary link delivery remains pending this rollout. PR #15 remains unmerged.

## Larger scheduler demo engine — 2026-11-05

PR #25 merge verified: `00055eaead6173451e73bb63d8dc4a7a80d710e8`.
[Build and hosted attestation 42069590687](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/42069590687)
passed from that exact source with a freshly UI-observed GitHub Free / USD 0
Actions and Packages proof. No billing settings changed.

[Signed release canary-00055eaead61](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/canary-00055eaead61)
contains HLD topology retention, bounded Markdown duplication, shared LLD catalog
and source prioritization, and exact previous-generation Pages propagation waits.
All archive checksums and exact source/signer hosted provenance independently
passed. This pin change affects only the engine identity; runtime budget, scope,
accepted context, consent and workflow remain unchanged.

PR #15 was merged by the owner on November 1. Demo PR #24 remains open with
meaningful scheduler before/after changes. Live acceptance is recorded after the
new pinned engine analyzes it and its actual check link is verified in-browser.

Production bootstrap and native sandbox preflight
[42070465549](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/42070465549)
passed on pin commit `669c390faa6263d92bfaf73bcd28ecf0fcc8ff7c`.
[Signed recovery 42069928076](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/42069928076)
also passed. [Pin PR #26](https://github.com/SSC-SDE/CodeShouldBehave/pull/26)
is ready for merge; hosted demo acceptance follows its deployment.

## 2026-11-05 — concurrent readback signed release

- PR #28 merged with explicit owner approval at
  `c46c28a509b649802ab68da2bee7594c2ff15fdd`.
- Trusted Linux build/tests/hosted attestation
  [42082187739](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/42082187739)
  passed. [Signed release canary-c46c28a509b6](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/canary-c46c28a509b6)
  is published. All archive checksums and exact-source hosted provenance passed.
- Production bootstrap from published assets passed; the extracted public_ci.py
  byte-matches the merged repair. Only engine pins change in runtime config.
- Fresh USD 0 release observation remains valid until 2026-11-06T04:53:50Z;
  runtime budget identity, workflow, scope and consent are unchanged.
- Pending signed intent sequence 42 and its exact recovery authorization remain
  intact. Deployment requires the pin PR merge; final check delivery is pending.
  Demo PR #24 stays unmerged.
- Native Linux sandbox preflight [42083297591](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/42083297591)
  passed on pin commit `451fbccd1cc19fead155dab94b00c1adadab73ea`, including
  published package verification and actual networkless ELF startup.

## 2026-11-05 — live PR demo acceptance complete

- PR #29 merged with explicit owner approval at
  `a1ca6d35749b5ee66163fff9fc6811455e6af93d`. Signed recovery
  [42083630233](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/42083630233)
  passed using the existing exact intent and the released concurrent verifier.
- Automatic controller [42083656278](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/42083656278)
  passed analysis, publication, live readback, receipt commit and check delivery.
  Final deployment record: `7581743834`; REST audit: 71/100 calls, complete
  evidence for plan, analyzer and publisher. USD 0 controls remain unchanged.
- [PR #24 Architecture check](https://github.com/SSC-SDE/CodeShouldBehave/runs/127446113035)
  is completed/neutral with title **Ready · Changes to review**. Its summary
  includes the actual public report link. Neutral denotes review is required,
  not a failed analysis and not merge approval.
- Browser acceptance followed that exact check link: Focus loads automatically;
  HLD Unified/Split shows the added csb-retry-policy dependency; Zoom to LLD
  opens seven changed declarations; fail shows baseline/proposal control flows;
  proposal Call retry_decision opens both source diffs and exact line 434.
- Source identities verified: baseline `ed06b6c8d36ce382c55abbb697145981ac124b21`
  scheduler.rs:402–445; proposal `b312bbf3c3f01299d04745b73ca3b81d24582a40`
  :407–453, selected line 434, blob `122707f0a511026cb9450112441b1b20580a98d0`.
- Hosted bundle: `4b0d25a5a53b9d0229a147a07a784f88ff3055a8b6003c518fd8dd6036abba1f`.
  Partial static coverage and unresolved effects remain explicitly visible.
- PR #24 stays open/unmerged; its description now includes the verified check
  entry and a three-minute presenter walkthrough. This completes the requested
  live demo checkpoint, not broader beta readiness or universal runtime proof.

## Landing page deployed and approved history retired

Landing source PR #33 merged at `fbe4b73340778311965d6bbf24919beb969c1c71`.
The first signed release passed its native gates, but the existing 63.1 MB
report site plus new reports exceeded the unchanged 64 MiB cap.

The owner explicitly approved retiring only the older-scope PR24 report
`7519517202cfdf944deb441c07cfece712f3e8908ca4c23700b70ee80f07a02c`
and superseded PR31 report
`aa78ab56631a941bcd4b78ec3e7058615adf2fd5ae5af92637a578651906b46b`.
[PR #35](https://github.com/SSC-SDE/CodeShouldBehave/pull/35) introduced the
base-owned exact-ID authority and durable signed withdrawals at merge
`5fb135fb7f3f550cb4373df8830679927cd0ced1`. All 125 publication tests and
an actual native-verifier replay passed without changing capacity limits.

[Trusted build 42292639339](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/42292639339)
and exact-source hosted attestation passed. Published
[canary-5fb135fb7f3f](https://github.com/SSC-SDE/CodeShouldBehave/releases/tag/canary-5fb135fb7f3f)
passed offline provenance, production bootstrap and
[native sandbox preflight 42295408429](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/42295408429).
[Pin PR #36](https://github.com/SSC-SDE/CodeShouldBehave/pull/36) merged at
`0c7da4cb8cf1b97e6c061490cce9915b642431dc`; scope, consent, runtime budget
identity and App state are unchanged.

[Controller 42309306519](https://github.com/SSC-SDE/CodeShouldBehave/actions/runs/42309306519)
successfully published and read back the complete site, committed signed
generation 12 / sequence 62, delivered checks and passed its REST audit.
The earlier pass stopped on its REST ticket; limits and counters were not bypassed.
Final site: 55,894,647 bytes, seven reports, manifest hash
`8db9c0186d3ba946ac185c65c0b336862431b44a790a0776e80ee6a3283951d4`.
The exact signed promotion receipt was cryptographically verified again locally.

The former homepage was deployed successfully.
Desktop light/mobile dark, all image/font loading, the workspace CTA and the
retained PR24 HLD/LLD/exact-source journey passed in Chrome. All six unselected
original manifests were byte-identical and accessible at that checkpoint; the two
approved obsolete versions had expiry records and no longer served source.
Details and actual receipt identities are in
[the progress tracker](implementation-progress.md#landing-page-deployed-and-approved-history-retired).
App activation and broader beta launch remain separate, unpassed gates.
