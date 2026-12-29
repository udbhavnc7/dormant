# DORMANT

**Let a project rest. Keep the work that matters.**

DORMANT is a native Rust terminal application for managing the generated dependencies of single-package npm projects. Sleep moves reviewed `node_modules` into private quarantine and frees **zero bytes**. Wake restores it directly. Reclaim is a separate irreversible action, permitted only after an exact restoration rehearsal.

## Use DORMANT

| Download | Platform capability |
| --- | --- |
| [Windows x86_64 ZIP](https://github.com/udbhavnc7/dormant/releases/download/v0.2.0-beta.1/dormant-v0.2.0-beta.1-windows-x86_64.zip) | Native lifecycle operations on fixed local NTFS |
| [Linux x86_64 archive](https://github.com/udbhavnc7/dormant/releases/download/v0.2.0-beta.1/dormant-v0.2.0-beta.1-linux-x86_64.tar.gz) | Native lifecycle operations on local ext4/tmpfs |
| [macOS Apple Silicon archive](https://github.com/udbhavnc7/dormant/releases/download/v0.2.0-beta.1/dormant-v0.2.0-beta.1-macos-arm64.tar.gz) | Inspection, Git audit and visual themes |
| [SHA256SUMS](https://github.com/udbhavnc7/dormant/releases/download/v0.2.0-beta.1/SHA256SUMS) | Archive checksums |

Download a native archive from [Releases](https://github.com/udbhavnc7/dormant/releases). Release assets contain the executable, this README and Apache license. No Rust installation or GitHub login is needed for public release downloads. Development builds are also available in Actions.

### Windows (PowerShell)

Download `dormant-v0.2.0-beta.1-windows-x86_64.zip`, extract it, open PowerShell in the extracted folder, then run:

```powershell
.\dormant.exe
.\dormant.exe add "C:\dev\my-project"
.\dormant.exe scan --json
.\dormant.exe sleep my-project
.\dormant.exe wake my-project
```

Run from the extracted folder, or put its full directory on your **user PATH** to use `dormant` from any terminal. A 120 × 36 terminal with a Unicode font works well. Do not run as Administrator. Windows builds are currently unsigned; check the archive against the published `SHA256SUMS` using `Get-FileHash .\dormant-v0.2.0-beta.1-windows-x86_64.zip -Algorithm SHA256`.

### Linux / macOS

Choose the archive matching your architecture, extract it, and run `./dormant`. For example on Linux x86_64:

```sh
tar -xzf dormant-v0.2.0-beta.1-linux-x86_64.tar.gz
cd dormant-v0.2.0-beta.1-linux-x86_64
./dormant
# Optional: install into your own executable directory
mkdir -p "$HOME/.local/bin"
install -m 755 dormant "$HOME/.local/bin/dormant"
```

For macOS Apple Silicon, use the `macos-arm64` archive. macOS currently provides inspection, Git audit and all visual themes; native APFS mutation guards are not implemented. If the OS blocks an unsigned download, review the source and checksum and use your OS's normal approval flow; no security-setting bypass is part of installation.

If your project is on a different drive from DORMANT state, set `DORMANT_DATA_DIR` to a private directory on that drive, outside all registered projects, before registration. Cross-volume copying is intentionally refused.

Node.js and npm are needed **only** for restoration rehearsal and regeneration, not for launching DORMANT, scanning, sleeping or directly waking a snapshot. Windows restoration uses a standard Node distribution with `node_modules/npm/bin/npm-cli.js` beside `node.exe` and never invokes a command shell. Reclamation is refused unless rehearsal reproduces the exact saved tree.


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
| Windows, fixed local NTFS, same-volume private state | Native guarded sleep/wake, recovery, rehearsal, reclaim and regeneration |
| macOS | Registration, inspection, Git audit, themes and terminal UI; mutations visibly unavailable |
| Other filesystems, workspaces, local dependencies, private registries | Inspection or explicit refusal |

Linux mutation support requires `/proc`, pinned directory handles and collision-safe `renameat2`. Windows uses pinned ancestor handles, NTFS file identities, no-follow reparse checks, exclusive writer sharing and handle-based non-replacing rename/deletion. State uses an explicit Windows DACL allowing the current user and, where retained by the OS, privileged SYSTEM/Administrators (ordinary other users are refused). Junctions, cloud placeholders, alternate streams, hard links, removable/network drives and other filesystems are refused. Windows lacks an unprivileged directory fsync equivalent: journal reconciliation is required after an interrupted operation, and sudden power-loss durability is not guaranteed. Existing registrations made by v0.1.0 on Windows use a different identity format; inspect any existing state, then register in a fresh state root rather than editing the database. Native macOS mutation guards are not implemented. WSL projects need a supported Linux filesystem; a Windows-mounted project directory is not equivalent.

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
