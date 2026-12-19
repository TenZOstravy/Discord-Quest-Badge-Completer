# Discord Quest Badge Completer

A lightweight Windows desktop app that helps you complete **Discord Quests Badge** and earn the Quest Badge **without downloading or installing the actual games**.

It comes with **100 Discord-verified Windows games preloaded**. Launch any game manually, or use **Run All** to walk through all 100 automatically while showing live progress and an estimated time remaining.

> **Credit / remake notice:** This project is a remake of [markterence/discord-quest-completer](https://github.com/markterence/discord-quest-completer) (MIT License, © 2025 Mark Terence Tiglao). The original concept, dummy runner approach and git-history roots belong to that project — big thanks to the author.

---

## 📥 Download & Install (Windows)

1. Open the [**Releases**](https://github.com/TenZOstravy/discord-quest-badge-completer/releases/latest) page.
2. Download **[`Discord.Quest.Badge.Completer_25.4.18_x64-setup.exe`](https://github.com/TenZOstravy/discord-quest-badge-completer/releases/latest/download/Discord.Quest.Badge.Completer_25.4.18_x64-setup.exe)** (NSIS installer — direct download).
3. Run it and follow the installer.

The installer is self-contained for the app itself: it includes the main application **and** the bundled dummy game runner (`data/src-win.exe`), so it also works on a fresh Windows PC.

### Requirements
- Windows 10 or Windows 11 (x64)
- **WebView2** — already included in Windows 11. If it is missing on an older system, the installer downloads and installs it automatically (internet connection required).
- Internet access is needed on first install if WebView2 has to be downloaded.

> [!NOTE]
> The app is not code-signed. Windows SmartScreen may warn about an unknown publisher — click **More info → Run anyway**.

> [!TIP]
> An **MSI** installer is also attached to each release as an alternative to the NSIS `setup.exe`.

---

## ✨ Features

- **100 verified games preloaded** and ready to use out of the box
- **Run All** — opens every game in the list one by one: starts the dummy game executable, waits **6 seconds** (default, editable), closes it, then continues with the next game. Opens all 100 games in ~10 minutes.
- **Live progress** — the main window shows a progress bar and status, while every dummy game window shows:
  - game name
  - `Opened games: 45 / 100`
  - estimated time remaining (counts down live)
  - wait per game
- **Opens the real app UI** — each generated game executable also opens (or focuses) the full Discord Quest Badge Completer window
- **Neutral gray UI** with a green **Run All** button, and no clutter in the navigation
- **No real game installations** — game files are tiny dummy executables (a few hundred KB)
- Experimental Discord RPC test (use at your own risk — see disclaimer)

> [!IMPORTANT]
> **About the badge:** Discord must detect and register every game, and the badge is **not** awarded immediately. After Run All finishes, it can take Discord **1–2 days** to verify the activity and award the badge. Keep using Discord normally and be patient.

---

## ⚙️ How It Works

1. The app bundles a tiny Rust/Win32 dummy runner: `data/src-win.exe`.
2. When you play a game (or Run All), the app copies that runner to:
   `<app folder>/games/<app_id>/<path>/<game_executable_name>`
   — for example `games/356875221078245376/overwatch.exe`.
3. It launches that executable. Discord detects running games by executable name, so it registers the verified game as being played.
4. During Run All, the dummy process stays alive for the configured wait (6s by default), then the app kills that exact process (by PID) and starts the next game.
5. The generated executable also opens or focuses the main app window, so you always see the Run All progress.

Because only the tiny runner is copied, there is no need to download the real games or have a high-end PC.

---

## 🛠️ Tech Stack

- 🦀 **Rust** — Tauri backend, Run All orchestrator, dummy runner
- 🌐 **Vue 3 + TypeScript + Vite** — frontend UI
- 🎨 **Tailwind CSS** — neutral gray theme
- 🧰 **Tauri 2** — desktop app shell and Windows installers

---

## 🧑‍💻 Development Setup

### Prerequisites
- [Rust](https://rustup.rs/) (stable toolchain)
- [Node.js](https://nodejs.org/) 20+
- [pnpm](https://pnpm.io/)
- Windows build tools (MSVC) and WebView2

### Run in development
```powershell
pnpm install
pnpm run sync:runner
pnpm tauri dev
```

### Build a release
```powershell
pnpm run sync:runner
pnpm tauri build
```

Build outputs:
- `src-tauri\target\release\discord-quest-badge-completer.exe`
- `src-tauri\target\release\bundle\nsis\Discord Quest Badge Completer_25.4.18_x64-setup.exe`
- `src-tauri\target\release\bundle\msi\Discord Quest Badge Completer_25.4.18_x64_en-US.msi`

> The bundled game lists are `src/assets/ready-games.json` (the 100 preloaded games used in the list and Run All) and `src/assets/gamelist.json` (the search/fallback list).

---

## 📁 Project Structure

```text
discord-quest-badge-completer/
├── src/                 # Vue frontend (pages, components, assets)
├── src-tauri/           # Tauri backend (Rust) and installer configuration
│   └── resources/       # Generated src-win.exe runner template
├── src-win/             # Dummy game runner (Rust + Win32 API)
├── scripts/             # Build helper scripts
└── .github/workflows/   # CI workflows
```

---

## 🗑️ Uninstall

Uninstall **Discord Quest Badge Completer** from Windows *Settings → Apps → Installed apps*, or run the uninstaller in the installation folder. If any generated files remain in the install folder, delete that folder.

---

## 📜 Credits & License

This project is free and open source under the **MIT License** — see [LICENSE](LICENSE).

- Original project: [**markterence/discord-quest-completer**](https://github.com/markterence/discord-quest-completer)
  - Copyright © 2025 Mark Terence Tiglao
  - MIT License
- Remake, UI redesign, 100-game Run All, progress/ETA runner window and installer packaging: **TenZOstravy** (2026)

The original MIT copyright notice and permission notice are included in [LICENSE](LICENSE).

---

## ⚠️ Disclaimer

This tool is intended for educational purposes and personal use. Please respect Discord's Terms of Service and game publishers' rights when using this application.

The creators and maintainers of this project are not liable for any damages, account suspensions, or other consequences that may arise from using this software. Use at your own risk. This project is not affiliated with, endorsed by, or connected to Discord in any way.
