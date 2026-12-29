# DORMANT

**Let a project rest. Keep the work that matters.**

DORMANT helps you put an unused npm project aside and bring it back when you need it. Open it, choose a project, and follow the actions on screen. Your source code stays in place.

**Want disk space back?** Choose **Free space step by step**. DORMANT first saves your dependencies, checks that npm can reproduce them, then asks you to review deleting the saved copy. Only that final step frees space. Restoring after deletion needs matching Node/npm and internet, and packages can become unavailable.

**Just learning?** Choose **Try a practice project**. It creates tiny offline files for a sleep-and-restore round trip. No real project is needed.

DORMANT currently supports single-package npm projects on Windows NTFS and Linux ext4/tmpfs. The native application does not need Rust installed.

## Use DORMANT

### npm distribution: dormanq (publication pending)

The npm installer is prepared under **dormanq**; the unrelated `dormant` npm name is already owned by another project. The package bundles the checksum-verified native Windows x64 and Linux x64 executables, with no Rust build, install hook or extra GitHub download when launched. Both `dormanq` and `dormant` command aliases are provided. Node.js 18 or newer is required.

The registry publish still requires npm account authorization. **Do not use these registry commands until publication is confirmed:**

```sh
npm install -g dormanq
dormanq
# Alternatively: npm install dormanq, then npx dormanq
```

See [npm/README.md](npm/README.md) for the package's supported platforms and behavior. `.github/workflows/npm.yml` assembles the checked tarball and tests global and local npm installation on Windows and Linux with install scripts disabled. Once those tests pass, it attaches the npm tarball and checksum to the existing beta release. Registry publishing is a separate explicit workflow option and requires npm authorization.

| Download | Platform capability |
| --- | --- |
| [Windows x86_64 ZIP](https://github.com/udbhavnc7/dormant/releases/download/v0.2.0-beta.3/dormant-v0.2.0-beta.3-windows-x86_64.zip) | Native lifecycle operations on fixed local NTFS |
| [Linux x86_64 archive](https://github.com/udbhavnc7/dormant/releases/download/v0.2.0-beta.3/dormant-v0.2.0-beta.3-linux-x86_64.tar.gz) | Native lifecycle operations on local ext4/tmpfs |
| [macOS Apple Silicon archive](https://github.com/udbhavnc7/dormant/releases/download/v0.2.0-beta.1/dormant-v0.2.0-beta.1-macos-arm64.tar.gz) | Inspection, Git audit and visual themes |
| [SHA256SUMS](https://github.com/udbhavnc7/dormant/releases/download/v0.2.0-beta.3/SHA256SUMS) | Archive checksums |

Download a native archive from [Releases](https://github.com/udbhavnc7/dormant/releases). Release assets contain the executable, this README and Apache license. No Rust installation or GitHub login is needed for public release downloads. Development builds are also available in Actions.

### Easy start on Windows

1. Download the Windows ZIP and **Extract All** in File Explorer.
2. Double-click **START-DORMANT.cmd**. No terminal commands or Rust installation needed.
3. In DORMANT, press **Enter** for actions. Choose **Try a practice project** to learn without using your own code, or press **n** and paste your npm project folder.
4. Choose **Put dependencies to sleep**, read the review, then confirm. Choose **Restore dependencies** to bring them back.

Optional: double-click **INSTALL-DORMANT.cmd** to install for your Windows user, add a Start menu shortcut, and add `dormant` to your user PATH. Open a new terminal afterward. Installation does not need administrator access or download anything. If local PowerShell policy blocks the optional installer, use the portable launcher.

The Windows and Linux downloads are v0.2.0-beta.3. macOS remains on the previous inspection-only beta.

After installing, open a new CMD window:

```cmd
dormant
dormant demo
dormant add "C:\dev\my-project"
```

**How to know it works:** after Sleep, `node_modules` disappears from the project folder; after Restore, it returns. Run your project's usual app command to check it starts. The Activity page records outcomes. The offline practice project supports this round trip; with Node installed, run `node index.js` in its folder to see `DORMANT practice works`. It intentionally cannot pass an npm reinstall check.

**How to free disk space:** choose **Free space step by step** and follow the three reviews. Sleep alone frees **0 B**. You can also choose **Check reinstall works** on a sleeping project (requires Node/npm and network), then separately choose **Free disk space (delete snapshot)**. Review the consequences and type the project ID to confirm deletion. Later restoration needs npm and network and can fail if matching packages become unavailable.

Use a fixed local NTFS drive for Windows lifecycle operations. If the project is on another drive, set `DORMANT_DATA_DIR` to a dedicated private directory on that drive, outside the project, before registering it. Stop your project's development server before sleeping it. A Unicode terminal at least 100 columns wide gives the best layout; `t` opens appearance settings and ASCII mode.

### Linux / macOS

Choose the archive matching your architecture, extract it, and run `./dormant`. For example on Linux x86_64:

```sh
tar -xzf dormant-v0.2.0-beta.3-linux-x86_64.tar.gz
cd dormant-v0.2.0-beta.3-linux-x86_64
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

## A calmer terminal workflow

Press **Enter** to see actions relevant to the selected project. Type to filter, use the arrows to choose, and press Enter to open its review. Reviews explain what will happen before asking you to confirm. **Esc** goes back.

The dashboard explains the project's current state and next step. Completion screens say what changed and how to verify it. **Activity** shows recorded outcomes; **Show technical details** is available when you need the underlying evidence.

The animated welcome uses your selected theme. Choose **Replay welcome** from the actions menu to see it again. Press any key to skip it; reduced/off motion settings skip the automatic splash. Appearance settings offer eight scenes, ASCII, high contrast and motion controls.

## Terminal controls

| Key | Action |
| --- | --- |
| Enter | Open actions; arrows choose, Enter selects |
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
