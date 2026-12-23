# Contributing to DropDock

Install stable x64 Rust MSVC (1.95 or later), Visual Studio C++ Build Tools with a Windows SDK and PowerShell 7. From the repository root run

```powershell
cargo run --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo run --locked -- --smoke
cargo run --locked -- --smoke --controls --check-binding
cargo test --release --locked -- --ignored --nocapture --test-threads=1
./packaging/build.ps1
```

Smoke mode needs an interactive desktop. It verifies HWND creation and rendered alpha, then exits. The debug build renders the app icon and locally installed Windows wallpaper thumbnails to `target/dock.png`. The controls check exercises settings, preview actions and navigation. The optional debug checks `--smoke --test-trash` and `--smoke --test-trash --return` create and recycle disposable copies of the app icon. Adding `--external` to the second check exercises a drop without an internal source. Use `--smoke --hover` to test the open lid and floating thumbnail without recycling anything. Benchmarks time page selection over 250 rows and a single-file in-memory SQLite update/list cycle. They do not measure idle RAM or capture latency. The MSI includes a per-user setup wizard, license, Start menu shortcut, optional launch on completion and removal through Windows Settings. Regenerate the icon and setup graphics with `./packaging/artwork.ps1`. Packaging downloads checksum-pinned WiX and writes MSI, ZIP and SHA-256 checksums under `target/dist`.

## Architecture and contributions

`src/glass.rs` clips the Windows Composition blur. `src/presentation.rs` handles focus and animation. `src/drop_target.rs` handles native OLE file drops. `src/native.rs` owns Win32 callbacks, clipboard access and Shell operations. `src/watch.rs` batches notify events on the SQLite worker. `src/library.rs` owns persistence. `src/shell.rs` handles GDI and window regions. `src/main.rs` connects the UI to workers and discards stale thumbnail results. `ui/dock.slint` defines the window.

For pull requests include a regression test, the commands above and relevant display scaling. Use throwaway files for manual tests. Check Explorer drag in/out, capture on/off, rename and restore from Trash, restart with pins and upgrade/uninstall on a disposable Windows profile. Avoid posting screenshots with personal files.

Known limitations include fixed width, no automatic expiration of clipboard captures, no live watch for arbitrary dropped paths outside the two folders and content matching limited to eligible local files. Native drag targets, redirected folders, DPI transitions and installer upgrades need broader testing.
