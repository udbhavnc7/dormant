# Development verification

Environment: Windows; Rust 1.100.1, Cargo 1.100.1.

- `cargo fmt`: passed after source creation.
- `cargo fetch`: failed because `index.crates.io` could not be resolved.
- `cargo test --offline`: blocked because `crossterm` is not cached.
- Local build, Clippy and Cargo tests remain blocked by DNS and missing cached crates.
- Remote verification: GitHub Actions run 52313756530, commit a590b75bae1d60c36315da9f9db44945f605bb55, completed successfully on Windows, Linux and macOS. Each job ran formatting, Clippy with warnings denied, tests and a release build. Three build artifacts were produced. This verifies the inspection preview only, not the unimplemented lifecycle.
- Fixture generator: compiled successfully with `rustc --edition 2024 examples/make_fixture.rs`; executed successfully into an isolated workspace fixture root. No package installation was performed.
- No project-content sleep/wake cycle has been performed. No permanent deletion exists.
- No CPU/input latency measurements were taken.
- Cargo.lock was generated in CI and included in the build artifacts. Artifact downloads through the available browser interface timed out, so it has not been retrieved or committed into this source package.

Do not label this source as a tested release or completed M1.
