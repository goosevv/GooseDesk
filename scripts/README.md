# Local checks and packaging

1. Native tests: `cargo test --locked --workspace`.
2. Native lint: `cargo clippy --locked --workspace --all-targets -- -D warnings`.
3. WASM release: `cd crates/ui && trunk build --release --locked`.
4. Loopback smoke: after a native build, run `python3 scripts/smoke.py ./target/debug/goosedesk-server ./crates/ui/dist`.
5. Scoped AI and checkpoint regression: `python3 scripts/smoke-branches.py .`.
6. Optional interactive Chromium regression: install Playwright and its Chromium test dependency outside runtime, then run `node crates/ui/tests/browser-smoke.cjs` with the native binary and WASM built.

To package, build a Windows x64 `goosedesk-server.exe` (on Windows or with a cross toolchain), then run from the repo root:

```sh
./scripts/package-portable.sh 0.1.0 path/to/goosedesk-server.exe
./scripts/installer/build.sh 0.1.0 release/GooseDesk
```

See the [installer recipe](installer/README.md) for NSIS requirements and the Windows install/update/uninstall checklist. The installer and ZIP are distribution artifacts, not source files, and should be attached to a private release.
