<p align="center">
  <img src="docs/dropdock.svg" width="100%" alt="DropDock for Windows. Press Ctrl + Shift + Space and drag a recent file into another app." />
</p>



https://github.com/user-attachments/assets/e842917e-b5cc-44f8-ad27-752bbca0ca97



<p align="center">
  <a href="https://github.com/badgujarkunal93-blip/DeskDrop/releases/download/v0.5.2/DropDock-0.5.2-x64.msi"><img src="https://img.shields.io/badge/Install_for_Windows-x64-85ead1?style=for-the-badge&amp;labelColor=203330" alt="Install for Windows x64"/></a>
  <a href="https://github.com/badgujarkunal93-blip/DeskDrop/releases/download/v0.5.2/DropDock-0.5.2-x64.zip"><img src="https://img.shields.io/badge/Portable-ZIP-e0e9eb?style=for-the-badge&amp;labelColor=253137" alt="Portable ZIP"/></a>
</p>

<p align="center">
  <a href="https://github.com/badgujarkunal93-blip/DeskDrop/releases/latest">Release notes &amp; checksums</a> ·
  <a href="docs/privacy.md">Privacy</a> ·
  <a href="CONTRIBUTING.md">Build from source</a> ·
  <a href="https://github.com/badgujarkunal93-blip/DeskDrop/actions/workflows/windows.yml">Windows CI</a>
</p>

## DropDock

Take a screenshot, switch to your chat and press <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Space</kbd>. Drag the screenshot straight into your message. Click outside and the dock slips away.

DropDock brings your latest **screenshots, images, PDFs and Excel workbooks** to the bottom of your Windows desktop. It watches Screenshots and Downloads, checks Windows Recent Items and groups identical copies into a single card. The files stay where you saved them.

### Get started

1. Install the [Windows x64 MSI](https://github.com/badgujarkunal93-blip/DeskDrop/releases/download/v0.5.2/DropDock-0.5.2-x64.msi), or extract the [portable ZIP](https://github.com/badgujarkunal93-blip/DeskDrop/releases/download/v0.5.2/DropDock-0.5.2-x64.zip) and run `dropdock.exe`.
2. Launch DropDock. Press <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>Space</kbd> to toggle the dock while it's running.
3. Open **Settings → Show or hide** to record another shortcut. Use Ctrl or Alt with a letter, digit, Space or F1–F11. Add Shift if you like. Escape cancels and Reset restores the default.

Windows 10 or 11 x64 with an OpenGL driver is required. Windows 11 supports live backdrop blur on compatible systems. The dock uses a tinted surface when blur is unavailable. The current builds are unsigned. Compare the SHA-256 hash of your download with the [published checksums](https://github.com/badgujarkunal93-blip/DeskDrop/releases/download/v0.5.2/DropDock-0.5.2-x64.sha256).

### A few gestures go a long way

| Gesture | What happens |
| --- | --- |
| Click a card | Open the file in its associated application. |
| Right-click a card | Preview, copy, reveal the folder, pin or recycle. |
| Drag out | Copy into Explorer or another compatible drop target. |
| Drop onto the dock | Add a reference to a supported file. |
| Drop onto Trash | Send the original file to the Windows Recycle Bin. |
| Click Trash | Open the Recycle Bin to find or restore a file. |

> [!IMPORTANT]
> Trash acts immediately. DropDock doesn't ask for confirmation. If Windows warns that the file would be permanently deleted, cancel to keep it.

### What stays on your computer

Clipboard capture starts **off**. If you turn it on, DropDock saves new clipboard images locally and tracks copied file references. It ignores clipboard text. No account, telemetry or upload service is built in. Windows thumbnail providers and synced folders may use cloud services.

[Read about duplicate matching, stored data and cleanup →](docs/privacy.md)

### Under the hood

Rust handles file events and Windows Shell integration. Slint renders the dock. SQLite stores the local library, pins and fingerprints. Windows Composition clips the backdrop to the rounded dock and popup shapes.

```powershell
git clone https://github.com/badgujarkunal93-blip/DeskDrop.git
cd DeskDrop
cargo run --locked
```

See [Contributing](CONTRIBUTING.md) for prerequisites, tests and installer builds. Found a reproducible problem? [File a bug](https://github.com/badgujarkunal93-blip/DeskDrop/issues/new?template=bug.yml) with your Windows build and display scaling.

### License

Original code and artwork are [MIT licensed](LICENSE). Dependencies retain their own licenses. DropDock uses the [Slint royalty-free desktop license](https://github.com/slint-ui/slint/blob/v1.19.1/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md) and displays the AboutSlint widget under **Settings → About**.
