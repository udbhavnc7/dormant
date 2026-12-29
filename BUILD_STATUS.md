# Verification status

## v0.2.0-beta.2 usability candidate

Adds an Enter-driven action menu, first-run guidance, quoted path input, completion explanations, an offline practice project, and portable Windows launch/install helpers. Lifecycle guards are unchanged. New coverage exercises practice registration and reversible sleep/restore. Local Rust formatting, Python packaging syntax and PowerShell syntax checks passed; a full local build is blocked by unavailable crates.io DNS and an uncached ctrlc dependency. See the candidate CI run for native build/test results; beta.1 results below do not validate these changes.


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
