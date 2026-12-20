# Phase 9 task list

Moving people from 2.x to 3.0 (`docs/plan.md`, "Phase 9"). A box is ticked once its check was done.

- [x] **2.1.0 exporter**, in the Ciel-Desktop repository and not committed: it writes what only 2.x can read to `migration/migration.json`, as `docs/migration.md` describes (`desktop/src/migration.ts`, the `ciel-migration:save` call, `app/src/migration/exportForCiel3.ts`). The version is 2.1.0, build 7. *Check:* the desktop test (plain names only, JSON only) passes. The page's test and both type checks need that copy's packages installed, so they were not run.
- [x] **3.0 importer**: settings, Replay and Local Music come in on start, nothing already there is replaced, and a toast says what came over (`ciel-core/src/migration.rs`, `main.rs`). *Check:* tests map the settings and carry an export in once. They caught a session repeated inside one export being added twice.
- [x] **"Bring over Ciel 2" dialog**: shown once to someone who used 2.x but has no export, and opens the 2.1.0 release (`ui/dialogs.slint`). *Check:* builds; not seen on screen.
- [x] **Ciel Connect in 2.x's file**: `ciel-connect.json`, with `phones: {sealed, data}`, so 2.x's pairings carry over (`screens/connect/devices.rs`). *Check:* builds; not tried with a phone paired in 2.x.
- [x] **Windows installer** written by hand (`installer/ciel.nsi`). It uses 2.x's uninstall entry (`37b642f4-…`), folder, `Ciel.exe` name, shortcuts and `ciel://` links, so Windows lists one Ciel. It takes the updater's `/S` and `--force-run`. 2.x's Electron files are removed by name; the profile and Music folder are left alone. `cargo xtask package` builds it with the NSIS electron-builder caches and puts it, with both models, in `target/dist`. *Check:* see "Not checked".

## The releases (the owner's to do)

1. Publish **2.1.0** from the Ciel-Desktop repository (commit the exporter first).
2. Publish **3.0.0-beta** to `diimhaze/Ciel-Desktop` as a pre-release: set the version in `Cargo.toml`, run `cargo xtask package`, and attach everything in `target/dist`. That is the installer and both `.onnx` files, which every release needs.
3. Wait at least four weeks.
4. Publish **3.0.0** the same way, as a full release, so 2.x's updater offers it.

## Not checked

- Installing over a real 2.0.5. It wasn't run here, because 2.0.5 is really installed on this machine. Try it on a spare Windows account or a virtual machine: one Ciel in the list, shortcuts and taskbar pin still working, `ciel://` links opening 3.0, and Uninstall leaving the profile.
- Shortcuts made by a fresh install carry no app ID, since the cached NSIS has no WinShell plugin. Toasts may not show until that is added (marked `shortcut:` in `ciel.nsi`).
- A 2.1.0 build and a real export carried into 3.0.
- The new dialog and toast on screen.
