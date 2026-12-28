# DORMANT

**Let a project rest. Keep the work that matters.**

A local Rust terminal application for inspecting generated npm dependencies, with a quiet Sakura or Yuki scene. No account, daemon, external artwork, network connection or custom font is needed for the interface once built.

## Current status — inspection preview, pre-M1

This source implements the read-only foundation of the attached product specification. **It is not a completed M1 or a storage-cleanup release.** Sleep and wake open an explicitly unavailable review. No project-content mutation or deletion is implemented. Registration and appearance settings write only application metadata.

Implemented:

- Explicit npm root registration in SQLite; stable UUIDs; ambiguous-name rejection.
- Bounded deterministic directory inventory and SHA-256 fingerprints.
- Manifest/lockfile identity checks; unsupported local dependency and workspace rejection.
- Symlink/reparse point and nested Git repository refusal. Unix inventory also checks mount boundaries and hard links.
- Git status and candidate tracking inspection, without fetch or push.
- Background scan worker, live theme preview, cancel/save, ambient mode, motion pause, search, compact layouts and contextual help.
- Deterministic Sakura/Yuki tree scenes with clipped decorative particles.
- OS-local TOML preferences, concurrent-edit detection, unknown-key preservation. Existing config replacement is session-only on Windows until native atomic replacement is implemented.
- Structured CLI scan output, disposable synthetic fixture generator and safety tests.

Not implemented: the reversible quarantine round trip, directory-handle mutation guards, process attribution, recovery reconciliation, rehearsal, reclaim, regeneration, six later themes, splash choreography, command palette, allocated-byte accounting, renderer performance certification and full accessibility acceptance suite. No simulated lifecycle receipts are presented as actual operations.

## Run

Install stable Rust, a native C compiler (for bundled SQLite), and fetch crates from crates.io:

```sh
cargo build
cargo run --example make_fixture
cargo run -- add <printed-fixture-path>
cargo run -- scan --json
cargo run
```

Use only disposable fixtures while developing. The fixture generator creates a tiny **synthetic** dependency tree; it does not run npm or contact a registry. Its lockfile is for scanner tests, not a claim of reproducible npm installation.

```sh
cargo run -- inspect <project-id-or-unique-name>
cargo run -- sleep <project-id> --dry-run
cargo run -- theme list
cargo run -- theme preview yuki
cargo run -- theme set yuki
cargo run -- ambient --theme sakura
cargo run -- history
```

JSON commands print one JSON value without terminal colour codes. Bare invocation without a terminal prints help. `sleep` without a TTY refuses with exit code 3. `wake` refuses because this preview has no snapshots. Review screens never move files.

## Keys

| Key | Action |
| --- | --- |
| `j` / `k`, arrows | Select project |
| `/` | Filter registered roots |
| Tab / Shift+Tab | Projects, Storage, Activity |
| `r` | Refresh read-only inventory |
| `t` | Preview themes; Enter saves, Esc cancels |
| `a` / `p` | Ambient view / freeze decorative movement |
| `s` / `w` | Inspect unavailable lifecycle review |
| `?` | Help |
| `q` / Ctrl+C | Exit |

In the theme picker: `r` toggles reduced motion, `x` ASCII, `h` high contrast and `a` artwork. Picker keys are consumed so they cannot activate an underlying review. The background scan continues independently.

## State isolation

Set `DORMANT_DATA_DIR` and `DORMANT_CONFIG_DIR` to separate temporary directories when testing. By default, OS application directories contain `dormant.sqlite3` and `appearance.toml`. No credentials or source contents are written to these records. Root paths remain local.

## Verification

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

See [BUILD_STATUS.md](BUILD_STATUS.md) for the actual results from this development environment. A successful formatting check is not a successful build or passing test suite.

## Next milestones

1. **M1:** implement and validate same-volume quarantine and restore with directory-relative handles, restrictive quarantine permissions, explicit review, durable intent and byte-for-byte fixture comparison.
2. **M2:** crash injection at every boundary, reconciliation and recovery conflicts.
3. **M3:** fake then consented public installer rehearsal, independently confirmed reclaim and regeneration; six remaining scenes.
4. **M4:** Linux/macOS/Windows capability testing, committed lockfile, performance measurements and release documentation.

The source deliberately refuses project mutations until these safety requirements are satisfied.
