# How DropDock handles your files

One card represents identical files, even if Explorer creates a copy with a different name. PNGs are compared by dimensions and decoded RGBA pixels. Other formats use exact file contents. Pins take priority, then ordinary files over managed captures. Only the file represented by the card is recycled. Another existing copy can appear afterward. Original files are never removed by grouping. Changes split the cards when the library next processes the files.

The local SQLite cache stores BLAKE3 fingerprints keyed by path, size and modification time. Offline cloud files, empty files, inaccessible files and files above 128 MiB use path matching only. PNGs exceeding decoding limits fall back to byte comparison. The first scan may take longer while building this cache.

## Privacy and retention

No account, telemetry or upload service. DropDock listens for mouse-button releases while visible to detect outside clicks. It does not record pointer activity. Windows Shell thumbnail providers and redirected folders can involve cloud services. The first launch creates missing Screenshots and Downloads folders and reads up to 40 matching entries per folder and up to 100 Windows Recent Items entries. Local Recent Items shortcuts are read without launching them. Apps that do not report recent files to Windows may be absent. Watches are nonrecursive. New events update the library, which keeps 250 unpinned paths plus pins. Ordering uses the later of file modification and Windows Recent Items activity. Card ages show file modification time. Pinning stores a reference, not a backup.

The clipboard option defaults to off. When enabled, known clipboard images reuse a matching library item. Other new CF_DIB images are saved as PNG files under `%LOCALAPPDATA%\DropDock\Captures` and CF_HDROP lists add file references. Clipboard text is ignored. All bitmap sources qualify, including sensitive images. Disabling capture stops new saves. Captures remain on disk until you remove them.

Your shortcut is stored in `shortcut.txt`. Settings opens `%LOCALAPPDATA%\DropDock`. SQLite stores plaintext file paths, category, pin, size and timestamp. Quit before removing the database to reset history. Uninstall leaves data and captures intact.
