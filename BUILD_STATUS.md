# Verification status

Final application revision 24f9af93c439f95c1c99e66b2f611cd7708088c3 passed GitHub Actions run 52361792163 on Windows, Linux and macOS: formatting, Clippy with warnings denied, regression tests and locked release builds.

Linux additionally passed the real public npm restoration fixture, read-only fixture review rendering, and the 60-second real-terminal PTY performance/teardown check.

Measured on Linux-7.0.0-1024-azure-x86_64-with-glibc2.43, a 120x36 truecolor PTY:

| Measurement | Observed |
| --- | --- |
| Idle measurement | 60 seconds |
| CPU, percent of one core | 0.45% |
| Input-to-picker p95 | 2.091 ms |
| Original terminal mode restored | Yes |
| Exit code | 0 |

These are measurements from the CI reference machine, not guarantees for every terminal or computer. Build artifacts include performance.json and a real renderer-generated fixture review.svg. The SVG is a review screen, not a simulated success receipt.

An earlier local Windows smoke test also confirmed valid JSON scanning, preserved fixture fingerprints, atomic replacement of saved themes and exit code 3 for non-interactive sleep attempts.

Known capability limits: native Windows/macOS mutations are unavailable; those platforms support inspection and the terminal UI. Linux mutations require local ext4/tmpfs and the necessary filesystem capabilities. Additional ecosystems, allocated-byte accounting, automatic cleanup, storage budgets and migration are not implemented. Partial purge conflicts deliberately require manual inspection.

Workflow infrastructure emitted Node.js action-runtime deprecation notices; application formatting, Clippy, tests and release checks passed.
