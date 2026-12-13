# Contributing to Reel

Reel is small on purpose. A change should make the player better, not the
system bigger.

## Before you write code

- Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
- Keep the dependency list short. The image target is under 400 MB.
- No content, no source site URLs, no API keys, no personal data in the repo.
- New code is GPL-3.0-or-later. Do not copy code from Mio unless the file stays
  GPL-3.0 and the copy is stated in the pull request and in `NOTICE`.

## Build and test

```sh
cargo test
./build.sh --arch x86_64
tools/vm.sh x86_64
```

Both architectures share the code. If a change touches `compat.rs`, `mpv.rs`,
`settings.rs` or the image scripts, build the arm64 image too:

```sh
./build.sh --arch aarch64
```

## Commit style

Small commits with a reason, for example:

```
player: open the DRM render node read-write

VA-API needs write access. The read-only probe failed on AMD laptops
before the video decoder even started.
```

## Pull requests

Say:

- what changed and why,
- what you tested and on which machine,
- what you could not test,
- if a key, a signature or physical hardware is needed from the maintainer.

Use `cargo fmt` before you push. The CI runs `cargo test` and builds both
images.
