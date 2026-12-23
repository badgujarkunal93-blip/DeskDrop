# DropDock v0.5.1

The first public Windows release of DropDock brings recent screenshots, images, PDFs and Excel workbooks into a floating glass dock.

## Get started

Choose the **MSI** for per-user setup and a Start menu shortcut, or extract the **ZIP** and run `dropdock.exe`. Quit any earlier copy first. Press **Ctrl + Shift + Space** to show the dock. Change the combination under **Settings → Show or hide**.

## What's included

- Rounded glass corners on the dock, previews and settings. The blur follows the panel edges.
- Drag files into compatible apps, pin frequently used items and preview files with a right-click.
- Identical copies share a card. Clipboard image capture is opt-in.
- Drop a file onto Trash to send the original to the Windows Recycle Bin immediately. There is no DropDock confirmation.

## Before you install

Requires Windows 10 or 11 x64 and an OpenGL driver. Live blur depends on Windows 11 support and system settings. The dock has a fixed width and uses the primary display.

These builds are unsigned. Compare the SHA-256 of your download with the attached checksum file using PowerShell.

```powershell
Get-FileHash .\DropDock-0.5.1-x64.msi -Algorithm SHA256
```

[Privacy and storage](https://github.com/badgujarkunal93-blip/DeskDrop/blob/v0.5.1/docs/privacy.md) · [Report a bug](https://github.com/badgujarkunal93-blip/DeskDrop/issues/new?template=bug.yml)
