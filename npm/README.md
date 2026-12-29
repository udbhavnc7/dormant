# DORMANT

Let a project rest. Keep the work that matters.

This is the npm distribution of [udbhavnc7/dormant](https://github.com/udbhavnc7/dormant), a native Rust terminal app for managing npm project dependencies. This version is a **beta**.

Once this package has been published, install globally and launch:

```sh
npm install -g dormanq
dormanq
```

`dormant` is also available as a command alias. You can try it without a global install using `npx dormanq`.

Or install in a project with `npm install dormanq`, then run `npx dormant`. No Rust installation is required. The package bundles the verified native Windows x64 and Linux x64 executables; it has no JavaScript dependencies, no postinstall hook and no extra download at launch. Installation also works with npm's `--ignore-scripts` option.

Press **Enter** to open actions. Type `practice` to find **Try a practice project**, or press **n** to paste your own npm project folder. Use arrows and Enter to choose an action; Esc cancels a review.

Choose **Free space step by step** for a guided explanation of all three reviews. The menu follows your project state, and completion screens explain what changed. Choose **Replay welcome** to see the animated splash, or open **Settings / themes** for motion and appearance controls.

- **Put dependencies to sleep** moves `node_modules` into private storage. This frees **0 B**.
- **Restore dependencies** brings them back. Run your app normally to verify it starts.
- **Check reinstall works** verifies an exact npm reinstall (needs Node/npm and network).
- **Free disk space** deletes the saved snapshot after a successful check and separate typed confirmation. Later restoration requires npm and network, and can fail if matching dependencies become unavailable.

Windows requires a fixed local NTFS drive; Linux requires local ext4/tmpfs. State and project must be on the same volume. Only single-package npm projects are supported. macOS and ARM builds are not part of this npm package. Existing portable macOS builds support inspection/themes only. The synthetic practice project supports sleep/restore; it deliberately cannot be reinstalled from npm.

All data stays in DORMANT's normal user data directory, separately from the npm installation. `npm uninstall -g dormanq` removes the launcher and bundled binaries; it does not delete registered projects or saved snapshots. Restore sleeping projects through DORMANT before manually removing its separate data directory.

See the [source and complete documentation](https://github.com/udbhavnc7/dormant), [downloads](https://github.com/udbhavnc7/dormant/releases), and [issue tracker](https://github.com/udbhavnc7/dormant/issues).
