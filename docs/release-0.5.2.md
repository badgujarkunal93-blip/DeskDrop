# DropDock v0.5.2

## Drag-and-drop fixes

- Dragging a file out of the dock now clears the floating thumbnail and restores the card immediately.
- Dragging another file right away now sends the newly selected file, even when Windows handles the previous mouse release.

## Update on Windows

Quit DropDock first. Run **DropDock-0.5.2-x64.msi** to update an installed copy, or extract **DropDock-0.5.2-x64.zip** and launch `dropdock.exe` for portable use.

## Before you install

Requires Windows 10 or 11 x64 and an OpenGL driver. Live blur depends on Windows 11 support and system settings. The dock has a fixed width and uses the primary display.

These builds are unsigned. Compare the SHA-256 of your download with the attached checksum file using PowerShell.

```powershell
Get-FileHash .\DropDock-0.5.2-x64.msi -Algorithm SHA256
```

[Privacy and storage](https://github.com/badgujarkunal93-blip/DeskDrop/blob/v0.5.2/docs/privacy.md) · [Report a bug](https://github.com/badgujarkunal93-blip/DeskDrop/issues/new?template=bug.yml)
