# Testing and evidence

English | [简体中文](zh-CN/TESTING.md) · [Documentation](README.md)

## Intel support validation: 2026-09-11

Current source passed dual-architecture builds and verification of both architecture-specific DMGs; 34 GUI XCTest cases and 53 Rust core tests passed under Rosetta. Fifteen packaging tests passed. Detailed records appear at the end of this page. Physical Intel hardware and official Intel client login have not been accepted; Rosetta tests are not Intel hardware acceptance. Earlier dated checks and release records below are historical evidence.

## Documentation audit: 2026-09-08 (historical)

These checks were run on September 8 against the source at that time. Their versions and test counts are retained as a historical record.

| Check | Result |
|---|---|
| `cargo metadata --locked --no-deps --format-version 1` | Packages `harbor-cli` / `harbor-core`, Cargo version `0.0.1`; CLI binary target remains `harbor`. |
| `sh scripts/check.sh` | Exit 0: formatting, 74 Rust tests, Clippy with warnings denied, release build. |
| Rust test breakdown | 4 JSON + 13 CLI root-guard + 40 core unit + 11 profile + 6 version tests; zero failures. |
| `swift test --package-path apps/Harbor --scratch-path target/swift-harbor` | 12 passed, zero failures. |
| Documentation validation | 12 pages / 6 language pairs; 122 local links/anchors; 32 fenced blocks; paired technical identifiers and 13 CLI commands checked. |
| Local toolchain | rustc/Cargo `1.97.1`, Apple Swift `6.3.2`, macOS arm64. |

Rust and native Swift tests use temporary fixtures and subprocesses, including temporary Trash/restore operations. They do not need real account files. Process inspection and signing/native tests require the relevant macOS tools and permissions. This run used the local environment outside the restricted execution sandbox.

Documentation validation checks local links/anchors, paired pages, matching command blocks and the actual CLI help. Remote CI, external reference URLs, fresh client cloning, real account login, GUI clicks and Dock rendering were not revalidated during this documentation-only audit. That audit found independently maintained GUI/Cargo versions; the subsequent version-unification check is recorded below.

## Reproduce checks

From the repository root:

```bash
sh scripts/check.sh
swift test --package-path apps/Harbor --scratch-path target/swift-harbor
./scripts/build_and_run.sh --verify
cargo run --locked -p harbor-cli -- --help
```

The Rust script checks formatting without rewriting files, uses `--locked` for tests/Clippy/release, and exits on failure. Keep Cargo.lock with the source. `--verify` also rebuilds/restarts this checkout's Harbor GUI; it checks process survival, not visible interaction. [CI](../.github/workflows/ci.yml) runs the Rust script on macOS and Ubuntu and Swift tests/packaging on macOS. No remote CI result is asserted here. Platform-specific tests are gated, so Linux test counts need not equal the macOS count.

## Coverage and limits

| Area | Automated coverage |
|---|---|
| Storage | Names, overlapping paths/default-account guards, aliases/case variants, no-overwrite registration, lock release, symlink logs and log tails. |
| Environment/launch | Allowlist and reserved keys, exact command matching, detached session/stdio, early exit, short-version/build gates and unchanged manifests. |
| Clone | New empty profiles, conflicts, preparation failure, exclusive publication races, entitlement filtering and unsigned source rejection. |
| Icons | Synthetic PNG validation, resource sizes, local signing, unchanged data/metadata, running main-process refusal and unsafe resource layouts. |
| Lifecycle | Keep-data removal, explicit data removal, rollback, running/adopted/rerouted-data refusal, known helper paths, active child preservation and orphan exit. |
| Swift | JSON/exit/protocol validation, literal arguments, draining both pipes, state flow/retry, quit refusal preventing removal, image conversion, wrong native identity and Trash rollback. |

Unit/mock tests are not proof of all app capabilities. They use generated plists/scripts or copied system programs, not bundled vendor apps or credentials. Source inspection also found differences between main-only text status and auxiliary-aware JSON status, and between CLI and GUI icon guards; those are documented in [Architecture](ARCHITECTURE.md).

## Historical local experiments: 2026-09-08

These experiments were run on September 8. The observations below describe the app and test environment used that day.

| Experiment | Recorded result and boundary |
|---|---|
| Lock regression | An inherited/duplicated handle could delay release. Explicit unlock on drop and a regression test were added. The then-current 15 core tests passed 100 consecutive runs (1,500 executions); this is not 100 runs of today's 74-test suite. |
| Fresh official copy | Source `/Applications/ChatGPT.app`, version `26.901.51231`, build `8109`; temporary clone passed source/copy/local-signature checks, had empty data, reached a visible sign-in page and rejected duplicate launch. Source/existing-copy executable and plist hashes were unchanged. No account login or OAuth test. |
| Persistent profile move | A temporary `work` profile was moved to persistent storage with explicit user authorization; codex/gui inode identities were retained and patched app routing/signature checked. This was a one-off maintenance operation, not a shipping migration command. |
| Instance icons | A real temporary copy accepted Dock/menu resources; signature/doctor passed, ASAR and manifest stayed unchanged, data stayed empty. It was not launched for that icon test. Synthetic icon tests also ran. |
| Stop/remove | Real temporary copies exposed registration timing and orphan-helper issues, which were fixed. Final trials stopped immediately after launch twice, rejected running removal, retained synthetic data by default, and verified explicit data Trash/removal/restoration. Temporary files were cleaned. No automatic deletion test targeted a real account. |
| GUI interaction | Computer Use connections repeatedly failed with `native pipe closed`; some later reads captured the deletion sheet/errors and the final empty list. Complete click/close/reopen acceptance was not established. An empty list then is not a statement about today's registry. |
| Harbor icon | Ten ICNS sizes, resource identity, signatures and GUI startup were checked. The blue tile was later replaced with a transparent white sailboat outline; alpha and outline colors were checked. Final Dock cache rendering was not directly verified. |
| Package/scripts cleanup | CLI package/directory became `harbor-cli`, binary stayed `harbor`; scripts were consolidated under `scripts`, including Run/CI/docs references. Relevant build/check steps passed at those stages. Earlier `harbor 0.1.0` output is historical, not the current Cargo version. |

`SOURCE_CHECKS.txt` remains the original source-generation snapshot, including its older package names and NOT RUN entries. Earlier Python-launch and supplied plist/window observations informed the adapter; they are not acceptance results for the current Rust implementation.

## Manual acceptance still needed

Use an explicitly disposable profile for destructive/recovery checks, and have the user perform actual sign-in. Keep production account data out of automated fixtures.

| Action | Observe |
|---|---|
| Fresh clone | New bundle and empty data; original and existing profiles unaffected. |
| First start and duplicate start | Correct sign-in window; no second instance from repeated start. |
| Close terminal / Harbor | Client remains independent. |
| Stop or cancel quit | Correct client exits, or refusal/timeout preserves the profile and prevents deletion. |
| Remove with/without data | Scope matches confirmation, exact retained/Trash paths are recoverable. |
| Icon and window/menu lifecycle | Dock/Finder/menu appearance, restart/cache behavior, close/reopen and busy-state controls. |
| Separate accounts across restarts | Intended accounts and conversations persist in each instance. |
| OAuth / Browser / Computer Use | Correct instance routing and actual feature availability. |
| Skills / MCP / tools | Record actual shared/instance sources, PATH, SSH and Docker behavior. |
| Version changes | Review warnings, startup blocks, one-shot override and database compatibility. |

Do not publish complete client logs or copy real credentials into tests. `doctor` checks neither all configuration overrides nor account identity, and may report version/conflict warnings without failing. For rollback of an adopted profile, continue using a previously verified launcher with the same paths; adoption itself did not migrate databases or re-sign the app. Never delete account databases, Singleton files or registry locks as a shortcut to recovery. For removal recovery, follow the [current procedure](GUI.md#removal-and-recovery).

## Version unification: 2026-09-08

CLI, core and GUI versions were unified at `0.0.1`; packaging reads the CLI version from Cargo metadata instead of a second hard-coded version. The macOS build number was `1` at that point. Old version text in an application-layout error and comments was removed.

Formatting/shell syntax checks, 11 profile tests and 6 version tests passed. Packaging, local signature verification and GUI startup passed; the built app's Info.plist and bundled `harbor --version` were checked against Cargo metadata and all report `0.0.1`. The full Rust/Swift suites were not rerun for this version-only change.

## GUI language switching (2026-09-08)

- Full Swift suite: **16 tests passed**, including 4 localization tests for default language resolution, saved preferences, live message updates, argument preservation and unchanged backend diagnostics.
- Catalog audit: 114 Chinese GUI string occurrences have English translations; process and progress states and translation argument counts are covered.
- Packaged `Harbor.app` build, signature verification and process launch passed. UI checks covered immediate English/简体中文 switching, the English creation form, preserved form input and saved English selection after rebuilding/relaunching. No client instance was created or removed for these checks.
- Rust logic did not change; the prior Rust results above are historical for this GUI change. CLI/backend diagnostics and system-owned text are outside GUI translation coverage.
- Strict Swift lint still reports 11 pre-existing snake_case JSON field names in `Profile.swift`; these protocol model names were preserved. This is not a passing full-lint claim.

## Release build preparation (2026-09-08)

- GitHub Actions for commit `edef48f` completed successfully on macOS and Ubuntu.
- Local release compilation of the Swift GUI and native helper passed. The development bundle still passes build, signing verification and launch checks.
- Five Python release-gate tests passed. An actual ad-hoc development bundle was rejected by the release verifier. Shell syntax, paired documentation and local links passed (12 pages, 124 links/anchors, 34 fenced blocks).
- No valid Developer ID Application identity was available in the local keychain. That check covered the signing configuration and validation gates, without a Developer ID signing or notarization run.

## Instance name badges (2026-09-08)

- Local Rust checks passed: **76 tests**, formatting, Clippy and release build. Local Swift suite: **22 tests passed**. Added coverage includes immutable original-image snapshots, symlink refusal, badge rendering, unclipped menu initials, saved label/color choices and post-clone icon failure recovery.
- A real official-app clone was created under an isolated temporary directory and received two consecutive generated icon updates. Original snapshot bytes remained unchanged, and both final signatures passed deep/strict verification. The client was never launched or signed in.
- The preview artifact was rendered by the actual GUI icon code and visually inspected at large and small sizes. The development app rebuilt and remained running. Native UI automation failed with a closed pipe, so clicking through the new forms and checking the live Dock/menu bar remain unverified in this change.

## Copy update validation (2026-09-10)

- Local Rust suite: 86 tests passed, including preparation/identity/helper-race/final-signature/manifest-publication failure recovery, numeric build ordering, identical-version no-op, adopted-copy rejection and pristine icon detection. Formatting, Clippy and release build passed.
- Local Swift suite: 28 tests passed; update uses the stable identifier, remains stopped and reports failures without losing selection. The local GUI build/start check passed; no manual UI-click acceptance was performed.
- A temporary copy of the old 8109 application was updated from official 26.903.61454 / 8378. Identity, display name, routing, six custom icon files and synthetic data remained unchanged; final deep/strict signature and same-version repeat passed. No real account directories were accessed and neither test client nor real Toobit was launched or updated.

## Harbor self-update checks (2026-09-10)

Sparkle 2.9.6 resolved with a pinned revision/checksum. The 30-test Swift suite passed before adding the relaunch-wait case; both updater tests then passed. All 10 Python signing/update tests passed. Release and debug bundles passed deep signature validation; the release launched against an isolated empty registry, and debug disables online updates. A real ZIP and signed appcast were generated and verified with the Keychain signing identity. The extracted app passed signature checks; changing ZIP or feed bytes caused verification failure. This is local packaging and guard evidence, not a completed two-version online installation/relaunch, Developer ID/notarization, CI result, or new public release.

## Calendar version checks (2026-09-10)

The initial release label was `v26.09.101046`, derived from Cargo `26.9.101046`. Cargo check and 13 Python tests passed, including date validation, padding and version gates. Three updater tests passed, including Sparkle's actual comparator for same-day increments and day/month/year rollovers. The release build and signed ZIP/appcast generation passed; display version, canonical build and download filename were checked. Historical 0.0.1 results above remain historical.

The final date/time format supersedes padded labels: `vYY.M.DHHmm`. Both midnight (`26.9.10000`) and 11:56 on the 10th (`26.9.101156`) are covered. Thirteen Python tests and three Sparkle updater tests passed; invalid times are rejected and actual Sparkle comparisons cover minute/hour/day/month/year boundaries. Release packaging, signatures and appcast generation passed with matching GUI/build version `26.9.101046`.

Browser cleanup follow-up: an isolated process-tree test preserves the browser parent, another profile and an unrelated active server while terminating the selected native host/server. Registration tests cover repeatable pause/restore, preserving other registrations and rejecting symlinks. On local Toobit, a signal-only cleanup initially succeeded but Brave automatically reconnected. With matching registrations paused, Toobit remained stopped at the delayed recheck and Brave retained PID 84969. Real registration restore was not exercised; it is covered by the isolated test. Workspace tests, Clippy and the development app build passed. This fix was delivered in v26.9.101853.

Universal support (2026-09-11): the release GUI, CLI and native helper each contain arm64 and x86_64 slices. The ad-hoc DMG passed mount, signature and byte-content verification. The x86_64 CLI ran under Rosetta; 34 GUI XCTest cases and 53 Rust core tests passed under Rosetta. SwiftPM’s default ARM test loader could not load the Intel bundle, so GUI tests were rerun successfully using `arch -x86_64 xcrun xctest`. Fifteen Python packaging tests, native helper cleanup tests, Clippy and native development build passed. Intel physical hardware and the official Intel client have not been validated.

Architecture-specific DMGs: both `aarch64-apple-darwin.dmg` and `x86_64-apple-darwin.dmg` passed executable-architecture, signature, mount and content verification. A transient busy detach was recovered; the packager now retries detaching up to five times. The original Universal app remains the update ZIP source. Fifteen packaging tests pass, including rejection of a missing Intel DMG.

## Memory investigation (2026-10-15)

Read-only sampling separated the Harbor process from the client tree. Harbor had a physical footprint of about 65 MiB and a lifetime peak of about 86 MiB after roughly 65 hours. The client tree had about 645 processes and a summed footprint near 23 GiB. The largest groups were 354 Node processes (10.8 GiB), 69 Python processes (4.4 GiB) and 11 renderers (3.35 GiB). These are one-time measurements, not performance targets.

The client and Harbor shared resource-coalition IDs, and the client's responsible PID was Harbor. Reparenting to launchd and calling `setsid()` did not change that accounting. Consequently, two identical values in the macOS memory warning should not be added as independent allocations. Diagnostic-only coalition/responsibility queries were used; no account contents, environment values or process arguments were printed.

Client logs recorded repeated MCP initialization across roughly 188–221 distinct thread IDs, depending on the server. The project MCP wrapper starts a server per invocation without cross-session reuse. Its signal forwarding covers only the direct child; it has no explicit EOF/parent-exit shutdown deadline. A separate synthetic Node test confirmed that `child.killed` means a signal was sent, not that the child exited. These findings explain how parallel service instances can accumulate, but do not establish that every remaining process is unused or safe to terminate. No real client or MCP process was stopped, and no project configuration was changed.

A disposable app launched through `/usr/bin/open` received an independent resource coalition and retained arguments and append-only logs. Its actual working directory became `/`, despite a different `PWD`. That approach was rejected because Harbor must preserve the configured working directory.

The implemented launch path uses a one-shot launchd job and a same-PID CLI `exec`, with configuration sent through a private Unix socket. The real CLI plus a locally signed synthetic Cocoa app passed checks for independent resource accounting, preserved cwd (including Chinese/spaces), exact argv, allowed/dropped environment variables, non-terminal stdin, append-only stdout/stderr, duplicate-start refusal and automatic job removal after normal exit. All 94 Rust tests, formatting, Clippy, the release CLI build and an Intel-target workspace compilation check passed locally. Debug launch fixtures use separate signed CLI copies to avoid mutable build outputs and first-load AMFI failures. No running account instance was restarted for validation; macOS 14 and native Intel acceptance remain outstanding.
