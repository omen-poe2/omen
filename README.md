<p align="center">
  <img src="docs/assets/og-banner.jpg" alt="OMEN — Local PoB2 Companion for Path of Exile 2" width="100%" />
</p>

<h1 align="center">OMEN</h1>

<p align="center">
  <strong>Headless PoB2 math, built into your overlay.</strong><br />
  Local Path of Building 2 calculations &middot; F6 10-Slot Sync &middot; Ctrl+D Trade 2 Evaluator &middot; Weighted Craft Odds &middot; Waystone Stash Regex
</p>

<p align="center">
  <a href="https://poggywoggy123.github.io/omen/"><strong>Live Site &amp; Interactive Workbench &rarr;</strong></a>
</p>

---

## Repository Layout

- **`/docs`** — Live GitHub Pages landing site & interactive PoE 2 Workbench (deployed from `main:/docs`).
- **`/` (root)** — Reserved for the OMEN Electron desktop application & headless PoB2 LuaJIT worker.

## Core Capabilities

- **Headless PoB2 Worker** — Evaluates multiplicative DPS, Boss Mana sustain / OOM timestamps, Spirit reservation headroom, and eHP locally.
- **F6 Guided 10-Slot Equipment Sweep** — Walks through equipped slots via clipboard `Ctrl+C` capture to sync your live character snapshot in seconds.
- **Ctrl+D Trade 2 Instant-Buyout Evaluator** — Evaluates live instant-buyout Trade 2 listings directly against your character's PoB2 loadout.
- **Weighted Craft Odds** — Calculates item-level affix weights for `Exalted Orb`, `Omen of Dextral Exaltation` (Suffix lock), and `Omen of Sinistral Exaltation` (Prefix lock).
- **Waystone Danger Matrix & 50-Char Stash Regex** — Compiles PoE 2 stash search expressions within the client's 50-character search limit.
- **Win32 Click-Through Overlay** — `<1%` idle CPU, read-only clipboard & Trade 2 API, zero DLL injection, GGG ToS compliant.

## Brand Assets (`/docs/assets`)

- `docs/assets/omen-mark.svg` — Primary antique-brass Meridian Ring vector mark & favicon
- `docs/assets/omen-app-icon.svg` — 256px Windows 11 desktop / taskbar squircle icon
- `docs/assets/omen-tray-mono.svg` — 16px monochrome system tray icon

---

<sub>OMEN is an independent open-source Path of Exile 2 companion and is not affiliated with Grinding Gear Games. Released under the MIT License.</sub>
