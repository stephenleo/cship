## What and why

<!-- What does this change do, and why? -->

Closes #

## Checklist

See [CONTRIBUTING.md](https://github.com/stephenleo/cship/blob/main/CONTRIBUTING.md) for details.

- [ ] `cargo fmt --check` passes
- [ ] `cargo clippy -- -D warnings` passes
- [ ] `cargo test` passes
- [ ] `cargo build --release` passes
- [ ] Config schema is up to date: `cargo run --release -- config-schema | diff - docs/public/config-schema.json` (if config structs changed, regenerate the file)
- [ ] Plugin manifests still pass the CI checks (only if `plugin/`, `plugin-desktop/` or `.claude-plugin/` changed)
- [ ] New module: I ran `cship explain` and a real render, and added a screenshot or the output below
- [ ] Docs updated (`docs/configuration.md`, `docs/faq.md`, `docs/showcase.md` as needed), and `CONTRIBUTING.md` kept in sync with `docs/contributing.md`
- [ ] `CHANGELOG.md` has an entry under `## [Unreleased]`
