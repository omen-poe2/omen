# ARC Overdrive — Path of Exile 2 Companion (Rust + Tauri v2)

A fast, lightweight, **100% GGG ToS-safe** native Windows companion & click-through in-game HUD overlay for **Path of Exile 2 (1.0)** built with **Rust + Tauri v2**.

## 100% GGG ToS-Safe Architecture
- **Read-only `Client.txt` log tailing** (`FILE_SHARE_READ | FILE_SHARE_WRITE`)
- **Passive `Ctrl+C` / `Ctrl+Alt+C` clipboard parsing** (only reads text starting with `Item Class:`)
- **Foreground window title check only** (to auto-hide the HUD when PoE 2 isn't focused)
- **Zero memory reading, zero DLL injection, zero automated inputs, zero `POESESSID` scraping**

## Features
- **Interactive PoE 2 1.0 Passive Skill Tree** with live point counter, search (`/`), step-by-step build roadmap, live **Tree Stats & Hover Step Deltas**, and official **1.0 Amulet Anoint recipes** on every Notable.
- **Path of Building 2 (PoB2) Integration:** Paste any PoB2 share code, `pobb.in` link, or XML to highlight **Gold (matched)** vs **Pulsing Red (refund at The Hooded One)** nodes — plus 1-click **Export to PoB2** of your scanned 10-slot gear.
- **10-Slot Loadout Scanner & Tree-Scaled Crossbow DPS Calculator:** Press `F6`, hover equipped gear + `Ctrl+C`, and see Sheet DPS, Tree-Scaled Sustained DPS, Effective APS, Reload Time, and Boss Readiness.
- **Affix Tier Grader + Build-Weighted Trade 2 Builder:** Hover Magic/Rare items with `Ctrl+Alt+C` to inspect Prefixes/Suffixes, `T1`/`T2` mod badges, open crafting slots, and launch custom Official Trade 2 searches with verified 1.0 stat IDs.
- **Live Client.txt Automations:** Automatic level/point tracking, achievement & quest book auto-checking, 25+ live Boss Dialogue encounter tips, Tile-hash true instance timers, Co-Op party tracking, and live `@From` trade whispers.
- **Transparent Click-Through In-Game HUD & System Tray:**
  - `F6` — Toggle Loadout Scan Mode
  - `F7` — Mark Current Zone Bonus Done
  - `F9` — Cycle Overlay Mode (Expanded → Compact → Hidden)
  - `F10` — Cycle & Copy Vendor / Map Regex Presets
  - `F11` — Unlock & Drag Overlay Anywhere (locks back to click-through automatically!)

## First-Time Setup (For Sharing With Friends)
1. Run **`ARC Overdrive_3.0.0_x64-setup.exe`** (installer) or standalone **`arc-overdrive.exe`**.
2. Launch Path of Exile 2 once — ARC Overdrive automatically discovers your `logs\Client.txt` across Steam, GGG Standalone, and Epic Games (or click **Select Client.txt…** in the Tools tab / System Tray).
3. Close the main window anytime to minimize cleanly to the Windows System Tray while the overlay & hotkeys stay active.

## Building From Source
Requires only **Rust (`stable-x86_64-pc-windows-msvc`)** and **Visual Studio C++ Build Tools** (zero Node.js required):
```powershell
cd src-tauri
cargo build --release
# Or build NSIS + MSI Windows installers:
cargo tauri build
```
