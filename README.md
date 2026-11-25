# ImageSelector

**English** | [中文](./README.zh-CN.md)

A fast photo **culling** tool: open a folder, quickly keep / reject / star images, then export the keepers. Built for daily use when Lightroom is too heavy.

## Features

- Open any local folder (no import / catalog)
- Contact-sheet style browser + large preview
- Keyboard-first desktop workflow
- Keep / reject / 1–5 stars, undo, filter
- Export selected files into a `selected` folder next to the source
- Portable Windows build (unzip and run)

Not in scope: RAW developing, retouching, cloud sync, or catalog management.

## Requirements (development)

- Windows 10/11 x64
- [Node.js](https://nodejs.org/) (includes npm)
- [Rust](https://rustup.rs/) (MSVC toolchain)
- WebView2 runtime (usually preinstalled on Windows)

## Development

```powershell
cd app
npm install
npm run tauri dev
```

This starts the Vite dev server and opens the desktop window.

## Build portable package

```powershell
# from repository root
build-portable.bat
```

Outputs:

- `dist/ImageSelector-portable/ImageSelector.exe` — unzip-and-run
- `dist/ImageSelector-portable-win64.zip` — same, packed

Installer builds are also produced under `app/src-tauri/target/release/bundle/` when needed.

## Keyboard shortcuts (desktop)

| Key | Action |
|-----|--------|
| `←` `→` `↑` `↓` | Previous / next photo |
| `S` | Keep |
| `X` | Reject |
| `R` | Reset to pending |
| `U` | Undo |
| `Space` | Toggle zoom (fit ↔ 200%) |
| `F` | Fit to window |
| `1`–`5` | Star rating |
| `0` | Clear stars |
| `Enter` | Export keepers |
| `Esc` | Close dialog |

## Project layout

```text
app/                 Tauri 2 + Vue 3 desktop app
  src/               Vue UI
  src-tauri/         Rust backend (scan / export)
prototype/           Early HTML prototype
build-portable.bat   Windows portable packaging
```

## License

[MIT](./LICENSE) © 2026 Sepa2112
