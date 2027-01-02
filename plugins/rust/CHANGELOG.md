# Changelog

All notable changes to the Rust plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

## [0.1.11] - 2027-01-02

### Changed

- Rebuilt for Papote 0.3.0.

## [0.1.8] - 2026-12-31

### Fixed

- On Linux and macOS, `rust.build` and `rust.test` link again, and rust-analyzer runs a trusted project's build scripts and proc macros: rustc said "linker `cc` not found" (rust-analyzer: "Failed to run build scripts of some packages"), because the programs the plugin runs get a `PATH` of its granted programs' folders only. cargo is now given the system's C compiler by its path, `--config target.'cfg(all())'.linker='/usr/bin/cc'`, and gcc the folder of its own `ld` and `as`, `--config env.COMPILER_PATH='/usr/bin'`: on every `rust.build` and `rust.test` run, and as rust-analyzer's `cargo.extraArgs` while the project is trusted. Nothing else of `/usr/bin` reaches the `PATH`. A linker the project or you set for a target still wins; one set for a `cfg(…)` makes cargo refuse both. Untrusted, rust-analyzer's configuration, variables and `PATH` are unchanged. Windows is unchanged. A build script that compiles C (the `cc` crate) still finds no `cc` on the `PATH`. No new permission.

## [0.1.7] - 2026-12-31

### Fixed

- rust-analyzer starts again on a project whose build scripts are not trusted (the default): every rust-analyzer tool answered "an environment value was refused (RUSTC_WRAPPER …)" since Papote started refusing compiler-wrapper variables. cargo and rust-analyzer still run with no compiler wrapper (Papote now lets a plugin set those two variables empty, and to nothing else), and the toolchain the project names is pinned in rust-analyzer's own settings rather than as a `RUSTUP_TOOLCHAIN` variable, which Papote refuses: the cargo and rustc rust-analyzer runs use it, and rust-analyzer itself is the one of your default toolchain.
- On such a project, `definition`, `hover`, `references`, `symbols` and `diagnostics` give real answers again: rust-analyzer had stayed on an empty project, waiting for a reload it never ran with its automatic reloads off. Each time it asks for one (or, on its first load, says anything else but ok), the plugin checks the project's toolchain and cargo files again, then lets that one reload through, and checks them again once it ended, judged from what rust-analyzer said after it got the reload. A reload let through that starts no load within 10 seconds fails the project's load with rust-analyzer's own words, rather than answer from an empty project. The automatic reloads lent for it are taken back before the plugin's call ends, and a rust-analyzer that does not give them back within 2 seconds is stopped. A file changed to run a program stops rust-analyzer with the same refusal as at a start, at the latest before it loads the project again, and a changed toolchain restarts it on the new one. A question asked while the project loads says so (`busy`, "loading the project") rather than answer nothing.
- In the Files editor, while such a project loads, go to definition, hover, references, completion and the other questions about the project get nothing yet instead of rust-analyzer's empty answer; formatting, the outline, folding and diagnostics still work, and unsaved text still reaches rust-analyzer. A project that failed to load gets nothing too, and completion no longer asks again for ever.
- A toolchain without the `rust-src` component no longer makes every tool refuse a project that is not trusted: rust-analyzer loads it without the standard library, the project's own code answers, and `rust.status` passes on its warning, which names `rustup component add rust-src`.

## [0.1.6] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.5] - 2026-12-29

### Changed

- When rust-analyzer is not installed, the Diagnostics panel says what to do under its title, and no longer that it was not found a second time: "Install it with rustup: `rustup component add rust-analyzer`. Then press Detect again under What it may touch in Settings › Plugins › Rust, then press Retry." A tool's answer, which stands alone, says first that it was not found.
- A program the plugin may not run is no longer said "not installed": with `cargo` or `rust-analyzer` not granted or blocked on the plugin's page, the Diagnostics panel says rust-analyzer did not start and to press **Grant again** beside it (**Unblock** first if it is blocked), under What it may touch.
- The setting **Run cargo check on save** names the setting it depends on, *Run this project's build scripts and proc macros*, instead of "the setting above".
- Rebuilt for Papote 0.2.0.

### Fixed

- The Rust diagnostics panel says in how many files its problems are at every width, not only at the Dashboard's Full width.

## [0.1.0] - 2026-12-18

### Added

- A Dashboard panel, **Rust diagnostics** (`rust.diagnostics`, lent to the Dashboard plugin's `dashboard.panel`, 2 columns, its height fitted): rust-analyzer's state (running, indexing or checking, not running, not installed, did not start, with why), its error and warning counts for the files it has looked at, and its first five problems, errors first, each with its path and line, opening the file at that line in Files. Not running, it has a Start button; not installed or not started, Try again and a link to the plugin's settings.
- The handlers `diagnosticsPanel` and `startServer`, and the view event `diagnostics.changed` (with the panel's answer), sent when rust-analyzer publishes diagnostics or its state changes, at most once a second while the state stays the same. The panel reads what the plugin saw rust-analyzer write (a watch on its pipes): showing it never starts rust-analyzer, never asks it anything, and never keeps it from its idle stop. No new permission.

## [0.0.16] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.0.15] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.16.

## [0.0.14] - 2026-12-17

### Changed

- Rebuilt for Papote 0.1.15.

## [0.0.13] - 2026-12-16

### Changed

- Rebuilt for Papote 0.1.14.

## [0.0.12] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.
- Its backend builds with Rust 1.90.

## [0.0.11] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

## [0.0.10] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.0.9] - 2026-12-10

### Changed

- Rebuilt for Papote 0.1.10.

## [0.0.8] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.0.7] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.0.6] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7, which fixes plugin tabs that could not load their data since 0.1.6 ("unknown argument _meta").

## [0.0.5] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.0.4] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.5.

## [0.0.3] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

Versions before 0.0.3 predate this file.
