# Instructions for coding agents

Tonal Freshen builds installers for Windows audio plugins. Read [docs/design.md](docs/design.md) before you change anything, and [spec.md](spec.md) for the whole plan.

- Commit and push every finished change to `main`. It is finished when `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` pass. Look at the CI afterwards.
- Never install anything on the user's computer, change their JAWS settings, or start JAWS without asking. The tests in `tests` only run on GitHub's machines. Building an MSI is harmless.
- Every dialog must work with the keyboard, NVDA and JAWS. `tests/windows.ps1` checks what NVDA speaks. Extend it with every change to a dialog.
- Never close somebody's program, never replace a file in use, and never leave something for the next restart.
- Nothing that belongs to one product goes into this repository. Its scripts and description stay with it.
- Keep the property names, the registry record and the format of `product.toml` compatible. Installed versions rely on them.
- Messages and documentation use short, plain sentences.
