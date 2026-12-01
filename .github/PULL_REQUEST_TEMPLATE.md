## Summary

<!-- Explain what this PR changes and why. Link any related issue (`Fixes #123`). -->

## Testing

- [ ] `cargo clippy --workspace --exclude sayzap-engine --exclude sayzap-whisper-sys --all-targets`
- [ ] `cargo test --workspace --exclude sayzap-engine --exclude sayzap-whisper-sys`
- [ ] Engine tests (`cargo test -p sayzap-engine --features metal` or `--features vulkan,dynamic-backends`), if engine/whisper code changed
- [ ] `python3 scripts/release/rust-licenses.py`, if dependencies changed
- [ ] Visual review of headless UI renders (light & dark), if UI changed

## Screenshots (if UI or docs changed)

<!-- Paste before/after screenshots here when changing UI layouts or visuals. -->
