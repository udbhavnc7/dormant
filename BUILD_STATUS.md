# Verification status

## npm distribution: dormanq (registry publication pending)

[npm package #2](https://github.com/udbhavnc7/dormant/actions/runs/52531359665) passed package assembly and Windows/Linux global and local npm installation at commit `37ec511f6101ac10549508ef1ab66c6be6147812`. Tests installed the real tarball with lifecycle scripts disabled, verified both `dormanq` and `dormant` command aliases, checked version/help, and launched through local offline `npm exec`. It bundles the checksum-verified Windows/Linux beta.2 executables with no install-time downloads, no Rust build and no JavaScript dependencies. Node launcher and Python archive-verification tests also passed locally.

The tested `dormanq-0.2.0-beta.2.tgz` and its checksum are public assets on the existing beta.2 release. Tarball SHA256: `dd60111eff722103985a89f657668fbe2774d68677fb0a59b782e2a214318cb3`. The public registry returned 404 for `dormanq` during the check; name ownership is established only by successful npm publication. The npm name `dormant` is owned by an unrelated package. Neither the local npm CLI nor repository Actions secrets has npm publishing credentials. Registry publication was deliberately skipped and remains blocked on owner authentication. See `npm/PUBLISHING.md` for the one-time owner publication step and future trusted publishing setup.


## v0.2.0-beta.2 usability release

Published [v0.2.0-beta.2](https://github.com/udbhavnc7/dormant/releases/tag/v0.2.0-beta.2) with Windows x86_64 and Linux x86_64 packages. [Release native downloads #3](https://github.com/udbhavnc7/dormant/actions/runs/52469232367) passed at pinned commit `7a5d097d7b2d63dea30c71af8b0a93d292780865`: formatting, Clippy, regression tests, real public npm restoration, release compilation, archive packaging and repeated Windows user installation including Start shortcut and PATH checks. Linux was built on Ubuntu 22.04. The publisher verified the package version label, generated SHA256SUMS and attached the archives automatically.

Adds an Enter-driven action menu, first-run guidance, quoted path input, completion explanations, an offline practice project, and portable Windows launch/install helpers. Lifecycle guards are unchanged. New coverage exercises practice registration and reversible sleep/restore plus small terminal rendering. Interrupted reclaim coverage repeats four interruption points 20 times. One earlier Linux run refused recovery unexpectedly; the expanded diagnostics and release tests subsequently passed, but the earlier intermittent refusal has not been explained. Recovery still preserves evidence and refuses unsafe continuation; partial purges can require manual inspection.

macOS is not included in this release. The previous inspection-only beta remains available. A macOS-only test assumption was corrected on main to expect unsupported mutation refusal; that test-only follow-up is outside the release tag. Local Rust formatting, packaging layout and PowerShell syntax checks passed. A full local Rust build remains blocked by unavailable crates.io DNS and an uncached dependency; validation above was performed on GitHub's native runners.

Published archive SHA256 values:
- Windows: `5ad3cead4c9e7c79b5a138addfe26eedec9c0337415619e79ffb5f5c6fdfe21c`
- Linux: `fd0dd16b0fd82687030c413d08da191fedd157c548907f73e416964d1d18cedc`

DORMANT v0.2.0-beta.1 adds a native Windows NTFS lifecycle backend.

## Verified builds

- Application commit `44f7273bae1e83572369e0eefa2cbe7afc42c896` passed [Rust checks #17](https://github.com/udbhavnc7/dormant/actions/runs/52369641410) on Windows, Linux and macOS: formatting, Clippy with warnings denied, regression tests and locked release builds.
- Candidate commit `99ad053305d1d24456a11941bff1a9b3a785c467` passed [Release native downloads #1](https://github.com/udbhavnc7/dormant/actions/runs/52370365357): tested native archives for Windows x86_64, Linux x86_64 built on Ubuntu 22.04, and macOS arm64. This was a build-only run; publication was deliberately skipped.
- Both Windows and Linux passed the real public npm fixture: direct sleep/wake and rehearsal/reclaim/regeneration reproduced complete original file fingerprints. Lifecycle scripts never ran. Windows CI used Node.js 22.
- The downloaded Windows archive and executable were verified locally on 29 December 2026. Interactive CLI sleep/wake restored all eight disposable fixture files byte-for-byte, returned to `awake`, and a fresh scan reported zero blockers.

Windows regression coverage includes stable file IDs, held writers, pinned ancestors, junctions, UNC refusal, hard links, file/directory streams, collision protection, all filename buffer alignments, canonical home/system roots, private state setup, interrupted moves, partial purge recovery, changed tools, changed manifests and protected-source preservation.

The native archives include the executable, README, LICENSE and NOTICE. SHA-256 checksums accompany them. Windows/macOS binaries are unsigned. Cargo is needed only to build from source, never to run a downloaded executable.

## Platform boundaries

Windows mutations require a fixed local NTFS volume and private same-volume state outside all projects. Network/removable drives, junctions, cloud placeholders, alternate streams and hard links are refused. Windows has no unprivileged directory-fsync equivalent: journal reconciliation is available, but sudden power-loss durability is not guaranteed. State roots must be dedicated directories; unrelated nonempty directories are refused before permission changes. Ordinary other users are refused by the state DACL; privileged SYSTEM/Administrators may retain access.

Linux mutations require local ext4/tmpfs, `/proc`, pinned descriptors and collision-safe rename support. macOS currently supports inspection, Git audit and the terminal UI; native APFS mutation guards remain unimplemented. Additional ecosystems, automatic cleanup and automatic identity migration are not implemented. Existing v0.1.0 Windows registrations require a reviewed fresh state root because their identity format differs. Partial purge conflicts preserve evidence and require manual inspection.

## Earlier terminal measurement

The earlier Linux application revision `24f9af9` passed a 60-second 120x36 truecolor PTY check in run `52361792163`: idle CPU 0.45% of one core, input-to-picker p95 2.091 ms, original terminal mode restored, exit code zero. These are historical reference-machine measurements, not guarantees for every computer. The newer normal CI also runs the terminal performance/teardown check.

GitHub Actions emitted infrastructure action-runtime deprecation notices; application formatting, Clippy, tests and native build checks passed. The repository is public. [DORMANT v0.2.0-beta.1](https://github.com/udbhavnc7/dormant/releases/tag/v0.2.0-beta.1) was published on 29 December 2026 with owner approval. Native assets and SHA256SUMS were published from the successfully checked release candidate run `52370365357` (commit `99ad053`); the release tag adds verification documentation only. The tag-triggered duplicate run `52464391298` passed Windows/Linux builds but was cancelled while macOS waited for hosted capacity. The published candidate includes the previously successful macOS build.
