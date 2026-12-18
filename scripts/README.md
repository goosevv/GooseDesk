# Local checks and packaging

1. Native tests: `cargo test --locked --workspace`.
2. Native lint: `cargo clippy --locked --workspace --all-targets -- -D warnings`.
3. WASM release: `cd crates/ui && trunk build --release --locked`.
4. Loopback smoke: after a native build, run `python3 scripts/smoke.py ./target/debug/goosedesk-server ./crates/ui/dist`.
5. Scoped AI and checkpoint regression: `python3 scripts/smoke-branches.py .`.
6. Optional interactive Chromium regression: install Playwright and its Chromium test dependency outside runtime, then run `node crates/ui/tests/browser-smoke.cjs` with the native binary and WASM built.

To regression-test migration with an old and new native Linux server CLI binary (the same storage library used in the Windows app), use `python3 scripts/smoke-upgrade.py OLD_BINARY NEW_BINARY crates/ui/dist`. It writes only to temporary synthetic fixtures.

For the native Windows release, build the Tauri binary from `apps/desktop/`, then package from the repo root:

```sh
./scripts/package-native.sh X.Y.Z path/to/goosedesk.exe
./scripts/installer/build.sh X.Y.Z release/GooseDesk-native
```

If the executable uses the GNU target, pass the matching x64 `WebView2Loader.dll` as a fourth argument after `crates/ui/dist`. The MSVC target links the loader statically. The runtime itself is not distributed in either bundle. `package-portable.sh` is retained for assembling the legacy browser/console build only.

See the [installer recipe](installer/README.md) for NSIS requirements and the Windows install/update/uninstall checklist. The [main public repository](https://github.com/goosevv/GooseDesk) contains the source and publishes new Windows setup files with their signed update metadata. Do not put personal data or the signing key in either repository.

### Updating existing installations

1. The 0.3.0–0.5.0 desktop clients check the [legacy downloads repository](https://github.com/goosevv/GooseDesk-downloads/releases/latest) and require exact asset URLs on that channel. Do not rename it or replace the release with a link.
2. Build and sign the stable release once. Publish the setup, `update.json`, and detached raw `update.sig` in the [primary repository](https://github.com/goosevv/GooseDesk/releases/latest) first and verify it anonymously.
3. While updates from 0.3.0–0.5.0 are supported, publish the **same three files** as Latest under the same tag in the legacy repository. Do not add a source mirror or an intermediate installer. Clients can skip straight to the current release.
4. Check both channels: `python3 scripts/verify-release-channels.py X.Y.Z --release-dir release`. On Windows, verify an old client offers the current signed installer, downloads only after confirmation, preserves SQLite, and checks the primary feed after upgrading.
