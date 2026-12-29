# DORMANT: easier to start, easier to understand

Windows: download the Windows ZIP below, choose **Extract All**, then double-click **START-DORMANT.cmd**. No Rust or terminal commands needed. Optional **INSTALL-DORMANT.cmd** adds a Start menu shortcut and the `dormant` command for your Windows user. No administrator access is needed. If PowerShell policy blocks the optional installer, use the portable launcher.

Press **Enter** for actions, use the arrow keys to choose, and press Enter again. Choose **Try a practice project** to learn on disposable offline data. Or press **n** and paste your npm project folder; quoted Windows paths are accepted.

- **Put dependencies to sleep** puts `node_modules` in private storage. It frees **zero bytes**.
- **Restore dependencies** brings them back. Run your normal app command to verify it works.
- **Check reinstall works** downloads and compares an exact reinstall. Requires Node/npm and network.
- **Free disk space** separately deletes the saved snapshot after a successful check and typed confirmation. Future restoration needs npm and network; matching packages may become unavailable.

The practice project's synthetic dependency supports sleep/restore only. With Node installed, `node index.js` in its folder prints `DORMANT practice works`. It intentionally cannot pass a reinstall check.

Windows lifecycle operations require fixed local NTFS; Linux requires local ext4/tmpfs. State and project must share a volume. Source, Git metadata, manifests and secrets remain protected. Only single-package npm projects are supported. Windows binaries are unsigned; archive checksums are listed in SHA256SUMS.

This beta provides Windows and Linux packages. macOS users can use the previous beta for inspection/themes; native APFS lifecycle operations remain unavailable. Interrupted reclaim can require manual inspection when recovery evidence differs; DORMANT preserves evidence and refuses to proceed.
