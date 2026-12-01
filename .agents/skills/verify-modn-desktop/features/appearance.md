# Appearance

The desktop offers one app-wide appearance: System, Light or Dark.
The Theme control shows the three choices above the game themes, so they work
on Home with no game open. The choice belongs to the app and is stored in
`appearance.json` in the manager profile.

## What the journey proves

- A1: a fresh profile stores no appearance and the title bar follows the
  Windows app theme.
- A2: **Dark** stores `dark` and the native title bar turns dark.
- A3: a restart reads the stored choice and opens with the dark title bar
  before any click.
- A4: **Light** stores `light` and the title bar turns light.
- A5: **System** stores `system`, and the title bar matches the Windows app
  theme again.

## Method

The native title bar is checked with `DwmGetWindowAttribute` attribute 20, or
19 on builds before Windows 10 2004. The stored choice is read from
`state/appearance.json`. UI Automation activates the appearance buttons by
accessible name.

The page colours come from `[data-theme]` in the webview. The JavaScript tests
prove the boot script, the module and the Theme control; this journey does not
read computed styles.

## Not proven

- No Windows 10 hardware is tested.
- The journey does not sample page pixels.
