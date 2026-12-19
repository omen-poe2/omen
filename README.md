# ARC Overdrive v4.0 ("Wraeclast Forged") — Path of Exile 2 Companion

A fast, lightweight (**6.6 MB** single `.exe`), **100% GGG ToS-safe** native Windows companion & click-through in-game overlay suite for **Path of Exile 2 (1.0)** built with **Rust + Tauri v2**.

## 100% GGG ToS-Safe Architecture
- **Read-only `Client.txt` log tailing** (`FILE_SHARE_READ | FILE_SHARE_WRITE`)
- **Passive `Ctrl+C` / `Ctrl+Alt+C` clipboard parsing** (only reads text starting with `Item Class:`)
- **Strictly 1 Manual Click/Key = 1 Action:** `F5` (`/hideout`) and Trade Whisper Bar buttons (`[Invite]`, `[Trade]`, `[TY]`) obey GGG's 1-action-per-input rule (identical to Exiled Exchange 2 / PoE Lurker).
- **Zero auto-flasking, zero memory reading, zero DLL injection, zero `POESESSID` scraping.**
- **Smart PoE 2-Only Hotkeys:** `F5` and `Ctrl+D` automatically unregister whenever you Alt-Tab out of Path of Exile 2 so they never interfere with your browser.

## Features
- **Wraeclast Forged Passive Skill Tree:** Real PoE 2 constellation orbit rings, carved cluster plates, semantic vector node glyphs, live point tracking, `/` search, step-by-step build roadmap, live **Tree Totals + Hover Step Deltas**, and **59 official 1.0 Amulet Anoint recipes** + pinned **`Falcon Technique`** vials.
- **Path of Building 2 (PoB2) Diff & Export:** Paste any PoB2 share code, `pobb.in` link, or XML to highlight **Gold (matched)** vs **Crimson (refund at The Hooded One)** nodes — plus 1-click **Export to PoB2** of your scanned gear.
- **PoE 2 Equipment Paperdoll & Ornate Item Grader:** Press `F6` + hover equipped slots with `Ctrl+C` to populate the full Paperdoll, inspect **Sheet → Tree-Scaled Sustained Crossbow DPS / Effective APS / Reload**, check Prefix/Suffix `T1`–`T10` mod tiers, and build custom Official Trade 2 searches using verified 1.0 stat IDs.
- **Visual Gem Socket Link Chains:** Connected Red/Green/Blue support sockets with keybind caps (`RMB`, `Q`, `E`, `R`, `ON`), upgrade priority ladder, Clearing vs Bossing playbook, and Zone GPS.
- **Native In-Game Overlay Suite (Smoked-Obsidian & Burnished Brass):**
  - `Ctrl+D` — Instant floating **Price, DPS % & Mod-Tier Popup** right beside your mouse cursor in PoE 2 (`Esc` or click outside to close)
  - **1-Click Trade Whisper Bar** — Automatically appears on `@From` trade whispers with `[Invite]`, `[Trade]`, `[TY]`, `[×]`
  - `F5` — Instant `/hideout` (active only while PoE 2 is focused)
  - `F6` — Toggle Loadout Auto-Scan Mode
  - `F7` — Mark Current Zone Bonus Done
  - `F9` — Cycle HUD Mode (Expanded → Compact → Hidden)
  - `F10` — Cycle & Copy Vendor / Map Regex Presets
  - `F11` — Unlock & Drag Overlay Anywhere (locks back to click-through automatically)

## Quick Start (Zero Install)
1. Unzip and run **`ARC_Overdrive.exe`**.
2. Launch Path of Exile 2 once — `logs\Client.txt` is auto-discovered across Steam, GGG Standalone, and Epic Games (or click **Select Client.txt…** in Campaign / System Tray).
3. Closing the main window (`×`) minimizes cleanly to the Windows System Tray while the HUD, `Ctrl+D` popup, Whisper Bar, and hotkeys stay active.

## Building From Source
Requires only **Rust (`stable-x86_64-pc-windows-msvc`)** and **Visual Studio C++ Build Tools** (zero Node.js required):
```powershell
cd src-tauri
cargo build --release
```
