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

1. The 0.3.0–0.5.0 desktop clients check the [legacy downloads repository](https://github.com/goosevv/GooseDesk-downloads/releases/latest) and validate exact asset URLs there. Do not rename it or replace the release with a link.
2. Build 0.5.1 from the matching source version. Upload the exact same setup, raw `update.json`, and detached raw `update.sig` to the primary and legacy `v0.5.1` releases. Publish and anonymously verify the completed primary release before exposing the completed legacy release as Latest.
3. Verify an old client sees the signed 0.5.1 offer, downloads only on confirmation, and retains its SQLite data after installation. The 0.5.1 client should report the current version using the primary feed. Use controlled metadata in tests to verify future offers and that mismatched tag, URL, hash or key are rejected.
4. Leave the legacy 0.5.1 release public and Latest for old installations. Publish later releases in the primary repository only.
