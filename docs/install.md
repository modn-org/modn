# Install

## Windows installer

Download `Modn_<version>_x64-setup.exe` from the [latest GitHub release](https://github.com/modn-org/modn/releases/latest) to install Modn Desktop per-user alongside `modn.exe` as a sidecar. The installer creates a Start Menu shortcut, ensures WebView2 Runtime is present, runs `modn.exe bucket update` after installing, and unregisters Modn's `nxm://` handler on uninstall.

By default the NSIS installer places the executables under `%LOCALAPPDATA%\Modn`, which shares its directory tree with the default Windows manager state folder (`%LOCALAPPDATA%\modn`). Use Windows Settings or `uninstall.exe` rather than deleting `%LOCALAPPDATA%\modn` manually (the uninstaller removes only its own installed files and preserves `state.sqlite`, `buckets/`, and `logs/`), and do not mix the NSIS installer with `install.ps1` side by side because both register the `Modn` Start Menu shortcut.

## PowerShell script (CLI + Desktop)

Run this command in PowerShell without administrator rights:

```powershell
irm https://github.com/modn-org/modn/releases/latest/download/install.ps1 | iex
```

The script verifies SHA-256 checksums and installs `modn.exe` and `modn-desktop.exe`, creates a Start Menu shortcut (`Modn.lnk`), adds the bin folder to your user `PATH`, and runs `modn bucket update`. Pass `-CliOnly` to install only `modn.exe`, or `-NoShortcut` to skip the Start Menu shortcut.

## Portable ZIP

Download `modn-windows-x64.zip` from the latest release for a self-contained folder containing `modn.exe`, `modn-desktop.exe`, `LICENSE`, and `THIRD_PARTY_NOTICES.md`. Neither executable embeds game modules or bucket manifests (`modn bucket update` fetches the signed `main` bucket). Both executables link the C runtime statically and require no Visual C++ Redistributable (Modn Desktop uses the Windows WebView2 Runtime).

## Verify downloads

Check any release download in PowerShell against its `.sha256` sidecar before running it:

```powershell
(Get-FileHash .\modn.exe -Algorithm SHA256).Hash
Get-Content .\modn.exe.sha256
(Get-FileHash .\modn-desktop.exe -Algorithm SHA256).Hash
Get-Content .\modn-desktop.exe.sha256
```
