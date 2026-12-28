# DORMANT

**Let a project rest. Keep the work that matters.**

DORMANT is a native Rust terminal application for managing the generated dependencies of single-package npm projects. Sleep moves reviewed `node_modules` into private quarantine and frees **zero bytes**. Wake restores it directly. Reclaim is a separate irreversible action, permitted only after an exact restoration rehearsal.

## Use DORMANT

Download a platform build from the repository's GitHub Actions artifacts, extract it, and run `dormant` (`.\dormant.exe` in PowerShell). No Rust toolchain is needed for a prebuilt executable.

```sh
dormant
dormant add ./travel-demo
dormant scan --json
dormant inspect travel-demo
dormant sleep travel-demo --dry-run
dormant sleep travel-demo
dormant wake travel-demo
dormant rehearse travel-demo
dormant reclaim travel-demo --dry-run
dormant reclaim travel-demo
dormant history travel-demo
dormant recover
```

Mutations require an interactive review. Reclaim requires typing the full project ID. There is no `--yes`, automatic cleanup, background daemon or cross-volume copy/delete fallback. Restoration never overwrites an occupied destination or changes a manifest or Git branch.

## Platform support

| Platform | Support |
| --- | --- |
| Linux, local ext4/tmpfs, same-volume private state | Guarded sleep/wake, recovery, rehearsal, reclaim and regeneration |
| Windows and macOS | Registration, inspection, Git audit, themes and terminal UI; mutations visibly unavailable |
| Other filesystems, workspaces, local dependencies, private registries | Inspection or explicit refusal |

Linux mutation support requires `/proc`, pinned directory handles and collision-safe `renameat2`. Native Windows/macOS mutation guards are not implemented. WSL projects need a supported Linux filesystem; a Windows-mounted project directory is not equivalent.

## Terminal controls

| Key | Action |
| --- | --- |
| `n` | Register an explicit project root |
| `j` / `k`, arrows | Select project |
| `/` | Filter projects |
| `s` / `w` | Review sleep / wake |
| `e` / `d` | Review rehearsal / reclaim |
| `g` | Read-only Git details |
| Ctrl+P | Searchable command palette, including recovery and settings |
| `t` | Live theme picker; Enter saves, Esc cancels |
| `a` / `p` | Ambient art / freeze decorative motion |
| Tab / Shift+Tab | Projects, storage, activity |
| `q` / Ctrl+C | Exit or request safe cancellation |

The eight bundled scenes are Sakura, Momiji, Yuki, Bamboo, Moonlight, Shrine, Mountains and Lanterns. The picker supports reduced/off motion, ASCII, high contrast, hidden art, splash replay and full-screen previews. Changing appearance does not restart a running job.

```sh
dormant theme list
dormant theme preview yuki
dormant theme set yuki
dormant ambient --theme sakura
dormant --no-splash --reduced-motion
```

## Safety and recovery

Only the exact top-level dependency directory is eligible. Source, Git metadata, manifests, lockfiles, secrets and other paths remain protected. Tracked candidate content, unsafe links, hard links, nested mounts/repositories, known writers, changing trees and unresolved identities block operations. Unknown process activity is a warning, never proof of inactivity.

Rehearsal uses a clean environment and a fresh private staging directory. It runs `npm ci --ignore-scripts --no-audit --no-fund`, accepts only supported public-registry sources, and compares paths, content, executable bits and verified internal bin links. Receipts bind the snapshot, manifests, toolchain and platform. A fresh receipt is required before reclaim. Future regeneration can still fail if packages or matching tools become unavailable.

For an interrupted operation, run `dormant recover`, inspect the evidence, then `dormant recover <project>`. Reconciliation records verified observed state. If both original and private paths exist, or neither exists without a completed purge receipt, DORMANT preserves evidence and stops. Partial purges require manual inspection; there is no force-delete recovery shortcut.

SQLite holds durable intents and outcomes outside moved contents. State and appearance use OS-local application directories. `DORMANT_DATA_DIR` and `DORMANT_CONFIG_DIR` provide isolated test roots. Paths remain local.

## Build and development

Cargo is Rust's build tool; the application and installed command are named **dormant**.

```sh
cargo install --locked --path .
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

A native C compiler is required for bundled SQLite. The application lockfile is committed. Disposable fixtures and explicit public-registry integration tests are provided:

```sh
cargo run --example make_fixture
cargo run --example npm_roundtrip -- --allow-network
```

The second command installs `is-number@7.0.0` only in disposable test directories, verifies both round trips, and checks that lifecycle scripts never ran. Never substitute real user projects for fault-injection fixtures.

See [BUILD_STATUS.md](BUILD_STATUS.md) for observed validation and remaining release limits. Licensed under Apache-2.0.
