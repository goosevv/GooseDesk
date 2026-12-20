# Windows update channel v2

The previous Windows updater accepts metadata signed by its built-in Ed25519 key and reads GitHub's Latest. That channel stays on the existing signed 0.6.14 release while the original signer is unavailable. The 0.6.15 manual builds and macOS/Linux releases are not Windows-v2 updates.

Windows 0.6.16 introduces the new public key through a user-authorized manual installation. It checks only stable published releases named `windows-v2-X.Y.Z` in the official repository. These releases must **not** be marked Latest. The client chooses the highest eligible version, checks its detached signature and the exact installer size/hash, and asks the user to install. Never add a signature bypass or accept an unknown signing key from a release.

## Release Windows

1. Build the exact reviewed revision through Windows native installation smoke. Retain the tested NSIS installer and its build proof.
2. Sign on the maintainer's Windows signing profile, not GitHub Actions. Use `scripts/sign-windows-release.py sign` with the build proof, exact reviewed source SHA, and the published public key embedded in the shipping updater. Run the signer's `--help` for paths and flags. Keep the encrypted key and DPAPI wrapper outside the repository; never upload them or print their contents. A DPAPI copy alone does not provide cross-device recovery.
3. Upload the exact EXE, update.json and update.sig to a non-Latest `windows-v2-X.Y.Z` release tied to the reviewed source. Verify the three assets after publication, verify the detached signature against the installed client's public pin, then confirm both legacy Latest endpoints are unchanged.
4. Exercise each version in an isolated Windows profile. A browser or unit test alone does not prove that the old app exits, the installer updates, and the new app reopens with its data.

Windows ships each checked version. macOS and Linux ship every fifth version (next after 0.6.15: 0.6.20). The Windows cadence never skips validation.
