# Notes for agents and contributors

The interactive music director: it decides which part plays next and how to get there. One crate, `wayfinder`, published as `wayfinder-music`.

Read [README.md](README.md) first: it says what exists today and what is planned. Do not use or document a planned API.

## Rules

- **No unsafe code.** Every crate forbids it.
- **The audio callback never allocates, frees, locks, waits or makes a system call.** Build what it needs beforehand and hand it over.
- **Every request gets an answer:** queued, taken back or refused, with the reason.
- **A started transition always completes.**
- **No device and no decoding here.** The player does both.
- **A change comes with the test that fails without it.**

## Before you push

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
cargo test --workspace --no-fail-fast
```

These are the commands of [the CI workflow](.github/workflows/ci.yml). It also runs the tests with `--release` and checks the licences.

There is no lockfile here, so do not add `--locked`.
