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

See the [installer recipe](installer/README.md) for NSIS requirements and the Windows install/update/uninstall checklist. The separate public downloads channel carries the Windows installer and its signed update metadata only. Keep the source repository, any portable ZIP, local databases, and the signing key private.
