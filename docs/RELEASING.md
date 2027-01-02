# Releasing DomTracker

Pushing a version tag builds every download and publishes them. Nothing else does, so go through this list first.

## 1. Check the docs
See what changed since the last release:

```bash
git log --oneline "$(git describe --tags --abbrev=0 --match 'v*')"..
```

For each change someone using DomTracker would notice:

- [ ] **`CHANGELOG.md`** says what changed, and what to do if it affects existing songs.
- [ ] **`docs/MANUAL.md`** explains how to use it, not just that it exists. Try the steps and examples in the app or check them against the code.
- [ ] **`README.md`** mentions it, if it's a reason to try DomTracker or changes how to install or start it.

CI checks the parts a computer can: that the pictures in `docs/images` look like the app does now, that the manual lists every effect and every setting on `INST`, `MIXER` and `PROJECT`, that its contents list is complete, and that links lead somewhere. To run it yourself, and redraw any old pictures:

```bash
cargo build --release
python3 tools/check-docs.py target/release/domtracker --update
```

Look at redrawn pictures before committing them. They should still show what the text around them says.

## 2. Set the version
- [ ] If songs can now hold something that the last release would drop or misread, check that `FORMAT_VERSION` in `io.rs` was raised since then.
- [ ] Rename `Unreleased` in `CHANGELOG.md` to the version, and add a line summing it up. That section becomes the release notes.
- [ ] Set the same `version` in `Cargo.toml`, then run `cargo test --workspace`, which also updates `Cargo.lock`.
- [ ] Try the build on a TrimUI Brick. CI can't hear it or press buttons.

## 3. Publish
- [ ] Push to `master` and wait for CI to pass.
- [ ] Tag that commit and push the tag:

```bash
git tag v0.9.0-beta.10
git push origin v0.9.0-beta.10
```

- [ ] When it's done, check that the release has five files: Brick, Windows, macOS, Linux and `SHA256SUMS.txt`.
