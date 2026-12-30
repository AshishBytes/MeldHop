# MeldHop automation audit and rollout

Baseline on 18 December 2026 was main at `6486e9c`, stable v0.3.0. This report describes the proposed branch. Historical successes refer to the workflows at the time. New workflow execution still requires GitHub.

## Findings

The audit used local history, the GitHub API, ten pages of run history, available attempts, job logs, release metadata, tags, labels and dependency PRs. The CLI could not connect from this environment. The API integration could read the repository but could not retrieve check annotations, cache usage or Pages deployment records. Rulesets returned an empty list. Branch protection returned 403, so existing required checks are unknown.

| Classification | Evidence and action |
| --- | --- |
| Active defect | A manual release could publish with `dry_run=false` and previews used production signing. Dispatch now has only test-signed release or nightly preview channels. |
| Active defect | The old certificate check printed the certificate without comparing it to the existing public trust anchor. The verifier rejects missing, multiple and mismatched signers. |
| Active defect | Prior-tag-only comparisons could miss a higher distributed Android code. Remote tag identity, existing drafts and stable downgrade protection needed explicit checks. The new policy examines all published channels and rechecks before promotion. |
| Active defect | v0.3.0 generated notes covered PR #22 but omitted direct changes among the eight commits since beta. The [proposed notes](release-notes-v0.3.0.md) include the theme work, migration and QA fixes. Published notes and assets remain unchanged. |
| Active defect | The stable badge included previews, platform downloads led to a generic listing, and the security policy named 0.1.x as current. The corrected links resolve exact asset names and fail back to GitHub Releases. |
| Historical and already resolved | Release runs 48862044676 and 48868318127 failed on the obsolete SDK tools package. Explicit SDK packages were already in place. Releases 48957169339, 48963623836, 49813942189 and 50155517186 succeeded. |
| Historical and already resolved | CI 49284624003, 49287710442, 49399054366 and 49399131162 hit formatting failures. Main CI 50154126896 succeeded. The rustls PR failure alone does not establish an API regression. |
| Historical and already resolved | Pages 48962503597 initially lacked its deployment artifact. Attempt two passed, as did all four later runs. The initiating cause was not established. |
| External service failure | CI 49399131162 also saw Maven HTTP 429. Retry after the limit clears. This does not establish a gradle/actions defect. |
| Dependency incompatibility | 48953734199, 48953874127 and 48957399015 encountered Android toolchain incompatibilities with Gradle 8.7. 48953739579 hit JNI 0.22 API changes, 48953758084 hit eframe 0.38 Windows graphics type errors, and 48957259172 hit rcgen E0609 for `CertifiedKey.key_pair` on both jobs. |
| Active defect (external policy) | Labeler runs (11/11 since 2026-12-14, including `51175843780` and `50904996299`) fail at startup with zero jobs because GitHub blocks `pull_request_target` workflows by default on public repositories (effective December 2, 2026). Fix requires either enabling `pull_request_target` under **Settings → Actions → General → Actions event policies** (the current base-SHA + `python3 -I scripts/automation/labels.py` flow is hardened for it) or migrating to `pull_request` (which drops fork-PR write access). |
| Insufficient evidence | CI 48958151475 and 48956184430 were cancelled. No specific actor or cancellation reason is assumed. |
| Expected skip | Downstream publication was skipped when its prerequisites failed. Planned platform skips now require an explicit change decision. |
| Intentional manual execution | Release 48962507652 and 50154126453 were manual rehearsals. Neither demonstrates the new preview isolation. |
| Redundant automation | Meld product checks ran on every branch push and PR, duplicating checks. The consumer already polls public release data. |
| Missing automation | CI aggregation, targeted routing, immutable draft checks, post-verification, size labels, explicit retention and manual nightly history are implemented on this branch. |

Nineteen closed Dependabot PRs and no open dependency PRs were visible. The public repository description already describes local transfers. No CODEOWNERS file was present and no owners were inferred. The historical NexRelay package, wire, data migration and installer identifiers remain intact.

## Trigger and permission matrix

| Workflow | Before | Proposed trigger and dependency path | Token change | Status |
| --- | --- | --- | --- | --- |
| CI | Main push, PR to main, manual. Windows and Android always built. | Same events. Change plan and quality checks, affected builds, always-run **CI result**. | Default token replaced with contents read. No persisted checkout credentials. | Locally validated |
| Release | Version tag or manual dispatch, including a publish switch. Windows matrix, Android signing, bundling, smoke and draft publication. | Version tag or manual preview. Validate → parallel builds → package and verify → tag-only publish → read-only post-check. | Read by default. Preflight also reads Actions. Only publisher writes contents, OIDC and attestations. Post-check reads contents and attestations. | Awaiting GitHub execution |
| Pages | Site or workflow changes on main, manual. Workflow-wide Pages and OIDC writes. | Same path scope, main only. Validate before upload, then deploy without cancelling active runs. | Build reads contents and Pages. Only deployment writes Pages and OIDC. | Awaiting GitHub execution |
| Meld | All pushes, PRs, release publish/edit and manual. | Static validation in CI, direct live check in release post-job, release publish/edit and manual on main data. | Contents read only. No cross-repository credential. | Locally validated |
| PR labels | PR target open, sync and reopen. Mutable action with workflow-wide writes. | Same events to main. Immutable base checkout, API file data and existing label intersection. Superseded runs cancelled. | Contents read and PR write on one job only. No PR checkout, imports or shell evaluation. | Awaiting GitHub execution |
| Stale | Daily and manual with workflow-wide writes. | Weekly Monday and manual on main. Skip when the stale label is absent. | Issue and PR writes only on the maintenance job. | Requires maintainer action |

All jobs have timeouts. Direct action references use full upstream commit hashes and version comments. The tag and deployment concurrency groups leave active production runs running. The later [release PR workflow](../.github/workflows/release-pr.yml) uses a dedicated GitHub App. See [credential setup](../CONTRIBUTING.md#release-process). Production signing stays isolated in Release.

### Required and conditional checks

| Change | Plan, quality and CI result | Windows Checks & Build | Android Debug Build |
| --- | --- | --- | --- |
| Documentation, website, product metadata, label rules, routine repository policy | Required | Planned skip | Planned skip |
| Android app or Gradle inputs | Required | Planned skip | Required, including shared Rust checks |
| Desktop, CLI or installer | Required | Required, including workspace checks and Inno compile | Planned skip |
| Shared Rust, manifests, Cargo.lock, common assets, CI or release workflow, build scripts, unknown paths, manual | Required | Required | Required |

Deleted files and both sides of renames count. Missing diff history triggers the broad plan. The final job rejects unexpected skips, missing outputs, failed and cancelled prerequisites. The two platform display names are preserved. PR labels and stale maintenance are optional. Native x64 installer smoke and static ARM64 checks belong to release workflows. Native Windows ARM64 execution and physical Android upgrade testing remain separate checks.

## Measurements and storage

| Baseline | Count | Created-to-updated seconds |
| --- | ---: | ---: |
| CI | 44 | 12,607 |
| Release | 8 | 2,886 |
| Pages | 5 | 745 |
| Meld product checks | 6 | 82 |
| Stale | 6 | 82 |
| PR labels | 4 | 0 |
| Other managed runs | 18 | 1,649 |
| Total | 91 | 18,051 |

There were 73 successes, 10 CI failures, two release failures, four startup failures and two cancellations. Intervals include queueing and retry effects. They cannot establish billable minutes. The 63 retained artifacts totaled 506,422,232 bytes, including 37 Android debug outputs totaling 166,250,232 bytes. The sampled debug expiry was about 90 days. The new retention limits apply only to future uploads.

| Output | Days |
| --- | ---: |
| PR debug, unsigned APK, nightly preview | 3 |
| Main or manual debug | 7 |
| Windows intermediate packages, notes and production staging bundle | 5 |
| Release preview | 10 |
| Recovery diagnostics | 14 |
| Pages staging | 1 |
| Published release assets | Permanent |

Only main push jobs opt into dependency caching. Keys separate OS, platform and dependency inputs. No PR, preview or production job imports these build caches. Gradle action caching is disabled in favor of selected dependency files. No compiled target directory, signing storage or untrusted artifact is reused. The release matrix packages binaries once per CPU. Documentation-only changes avoid both platform jobs, and weekly stale checks replace daily runs. Measure duration, cache hits, artifact byte-days and failure rates over comparable merged changes before claiming cost savings. No historical item was removed.

## Release and distribution

The [maintainer procedure](../CONTRIBUTING.md#release-process) covers local validation, version and changelog files, preview and future single-tag delivery. [Signing and recovery](code-signing.md) covers signer continuity and interrupted drafts. The proposed [v0.3.0 notes](release-notes-v0.3.0.md) are a review document only. Stable and numbered alpha, beta and rc assets use the same six-name contract. The historical unnumbered beta is accepted. Manual nightlies retain the checked-in binary versions and cannot publish.

| Existing tag | Source | Android code | Public assets |
| --- | --- | ---: | ---: |
| v0.1.0 | a463475 | 1 | 4 |
| v0.2.0 | 0af1ed3 | 2 | 6 |
| v0.3.0-beta | b13d4d2 | 3 | 6 |
| v0.3.0 | 6486e9c | 4 | 6 |

Pages keeps the project-relative script URL and adds the deployment commit as a cache key. It resolves both CPU installers and ZIPs, the APK and checksums from the stable endpoint. Known GitHub download URLs, names, upload state and nonzero sizes are mandatory. The prerelease link uses a separate listing. Offline, incomplete or rate-limited metadata leaves the GitHub Releases fallback. The small-screen layout continues to stack table rows.

Meld already polls at minute 17 every six hours and reads each product's `meld.json` and public releases, including the preview flag. MeldCut remains an independent companion. Token-created releases may suppress downstream events, so the release post-job calls the same live metadata checks directly. Check the release summary and, if needed, run the read-only Meld workflow manually. Compare the catalogue after its next poll. A product check proves input availability only. No external workflow change, dispatch token or additional scheduler is needed.

## Maintainer rollout checklist

1. Review and merge through a normal PR. Inspect the current required contexts before changing anything. Require **CI result** after observing it on a PR. Retain unrelated protections. Protect main and restrict creation, update and deletion of `v*` tags to trusted release maintainers. Unprotected tags fail validation.
2. Confirm signing secrets remain restricted to trusted production contexts. Review workflow changes as security-sensitive, verify the existing public fingerprint independently, and consider a protected production environment with reviewers before moving credentials. Confirm publisher OIDC and attestation permissions. Never share a production key with previews.
3. Check **Settings → Pages → GitHub Actions** and the github-pages environment restriction to main. After deployment check narrow and desktop widths, badge rendering, the six resolved downloads, prerelease and fallback links.
4. Create labels only after maintainer review. Missing areas are `security` (red), `website` (blue) and `installer` (purple). Add `size/XS`, `size/S`, `size/M`, `size/L` and `size/XL` in ascending size order and `stale` in grey if inactivity automation is wanted. Optional protected labels absent are `accepted`, `roadmap`, `pinned` and `keep-open`. Existing `bug` is protected. Review fork and Dependabot PR labels on a real event.
5. No other repository requires a change. Confirm catalogue ingestion after the existing poll. Provide current, privacy-reviewed Windows and Android captures using the [capture checklist](readme/README.md). No suitable gallery images were found. Workspace, transfers, pairing without credentials, folder browsing, clipboard, remote approval and appearance in both themes remain to capture.
6. Review usage before any separately authorized cleanup. Inventory with `gh run list --limit 100`, `gh api --paginate repos/AshishBytes/MeldHop/actions/artifacts` and `gh cache list`. Prefer automatic expiry. A future reviewed operation on one obsolete artifact would use `gh api --method DELETE repos/AshishBytes/MeldHop/actions/artifacts/REVIEWED_ID`. For one obsolete cache use `gh cache delete REVIEWED_ID`. Preserve release evidence and never bulk-delete runs or published assets. These proposals were not executed.

## Reference comparison

The read-only [ytm-rs](https://github.com/grapedjuice/ytm-rs) review included the README, screenshot layout, test, release, PR-label and Pages workflows, label policy, automation scripts, stable v0.4.2, recent nightlies including v0.4.3-nightly.20261217.2 and release history. The implementations here use MeldHop's own assets, constraints and tooling.

| Reference feature | Existing MeldHop implementation | Recommended adaptation | Implemented change | Verification status | Reason for deferral |
| --- | --- | --- | --- | --- | --- |
| Compact landing page and WebP gallery | Logo and large setup guide | Keep common actions visible | Centered branding, stable downloads, details and capture policy | Links checked locally | No approved current screenshots |
| Change-aware tests | Both builds always ran | Keep a required aggregate | Conservative diff and planned skip validation | Fixture tested | Hosted routing pending |
| Matrix builds and staging | Windows matrix, Android APK, smoke, draft, attestations | Preserve stronger release safeguards | Shared gates, verified staging and post-check | Mocked | Real publication excluded |
| Release presentation | Generated PR notes | Use reviewed changes and direct commits | Exact changelog extraction and proposed notes | Regenerated locally | Published text left untouched |
| Automated nightlies | None | Manual previews only | History check, archive label, temporary signer | Fixture tested | Public channel needs Android identity policy |
| PR size and coverage checks | Area labeling | Trusted base, existing labels only | Size thresholds, rename and coverage tests | Fixture tested | Missing labels and hosted event |
| Versioned Pages assets | Static site and generic links | Resolve platform assets on demand | Versioned resolver and safe fallback | Node and metadata tests | Live deployment pending |

## Verification record

- **Locally validated** — 19 Python tests, three Node tests, dry-run version check, exact regeneration of proposed notes, real release API metadata, six workflow checks with the official actionlint WebAssembly build, 12 YAML files, seven PowerShell scripts, Bash syntax via Tree-sitter, and all 27 inline workflow steps. The WebAssembly and parser files were checked against upstream Git blob hashes. Native Bash and WSL were denied. CI also runs native actionlint and Bash validation.
- **Passed locally** — Markdown link checks, Rust formatting, locked workspace Clippy with warnings denied, both Windows release builds and x64 PE inspection, ARM64 JNI build, offline Gradle debug assembly, APK identity, version and ARM64 library inspection.
- **Blocked** — Rust workspace tests yielded 47 passes and 15 failures. Desktop HTTP loopback returned WinHTTP 12029, the isolated registry test returned access denied, and 13 transfer tests failed on loopback timeouts or missing recovery state. No test was weakened. Android release assembly could not obtain `lint-gradle:31.6.1` offline or on retry from Google or Maven Central. Rerun on a network-enabled hosted runner with loopback and registry access.
- **Awaiting GitHub execution** — real event permissions, branch checks, label writes, cache restoration, Pages deployment, public badge and link reachability, hosted Inno smoke, native ARM64 execution, test-signed preview packages and production-only steps. External browser requests could not establish availability for all public links. The API confirmed the release records and download metadata. No installer, production signing, real tag or publication was used for these tests.

Changed areas are the six existing workflows, Dependabot, label and release rules, issue and PR templates, `scripts/automation`, the link checker, installer metadata, product metadata, the site, README, contributor and security instructions, changelog, release verification guide and supporting documents. Application code, version numbers, keys and compatibility identifiers are unchanged.
