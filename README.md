<p align="center">
  <img src="docs/assets/og-banner.jpg" alt="OMEN — Local PoB2 Companion for Path of Exile 2" width="100%" />
</p>

<h1 align="center">Omen — Path of Exile 2 Companion &amp; Overlay</h1>

<p align="center">
  <strong>Exact in-game Path of Building 2 calculations, live beside your game.</strong><br />
  All 10 Classes &amp; 27 Ascendancies &middot; Multi-Stage Target Builds &middot; Smart Item Shopper &middot; Fair Compare &middot; Weighted Craft Lab &middot; Waystone Stash Regex &middot; Signed Auto-Updates
</p>

<p align="center">
  <a href="https://omen-poe2.github.io/omen/"><strong>Live Site &amp; Interactive Workbench &rarr;</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="https://github.com/omen-poe2/omen/releases/latest"><strong>Download Latest Release (v8.6.0) &rarr;</strong></a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0f172a?style=flat-square" alt="Platform" />
  <img src="https://img.shields.io/badge/Version-v8.6.0-c89e4f?style=flat-square" alt="Version" />
  <img src="https://img.shields.io/badge/Path%20of%20Exile%202-1.0%20Ready-991b1b?style=flat-square" alt="PoE 2 1.0" />
  <img src="https://img.shields.io/badge/Built%20With-Rust%20%2B%20Tauri%20v2%20%2B%20Embedded%20PoB2-1e293b?style=flat-square" alt="Stack" />
  <img src="https://img.shields.io/badge/GGG%20ToS-100%25%20Compliant-15803d?style=flat-square" alt="GGG ToS Compliant" />
</p>

---

> ### 100% GGG Terms of Service Compliance Guarantee
>
> Omen is engineered from the ground up to stay strictly within Grinding Gear Games' Terms of Service and API guidelines:
> - **Read-only `Client.txt` tailing** (`FILE_SHARE_READ | FILE_SHARE_WRITE`) — tracks zones, level-ups, deaths, and trade whispers passively.
> - **Manual clipboard inspection only** (`Ctrl+C` / `Ctrl+Alt+C` / `Ctrl+D`) — inspects only explicit `Item Class:` text copied by the player.
> - **Official GGG OAuth 2.1 PKCE (`S256`)** — tokens encrypted at rest with Windows DPAPI (`CryptProtectData`); **zero `POESESSID` cookies** and **never spoofs another app's `client_id`**.
> - **Public, rate-limit-compliant APIs only** — strictly honors GGG `X-Rate-Limit-*` and `Retry-After` headers; on-demand queries only (no unattended background trade sniping).
> - **Pre-boot sandboxed offline LuaJIT VM** — `os.execute`, `io.popen`, `ffi`, `package.loadlib`, `package.cpath`, and `lcurl` are stripped before any Path of Building 2 Lua file loads.
> - **Zero memory reading, zero DLL injection, zero OCR / screen scraping, zero gameplay automation** — every chat utility is strictly **1 physical keypress = 1 foreground PoE 2 chat command** (`>=600ms` cooldown and strict slash/whisper allowlist).

---

## Repository Layout

- **`/docs`** — Live GitHub Pages landing site & interactive PoE 2 Workbench (deployed from `main:/docs` at [omen-poe2.github.io/omen](https://omen-poe2.github.io/omen/)), plus OAuth & release guides.
- **`/src-tauri`** — Native Windows **Rust + Tauri v2** desktop application, Win32 click-through overlay & hotkey bridge, embedded LuaJIT PoB2 worker, and Ed25519-signed auto-updater.
- **`/ui`** — Authentic PoE 2 Wraeclast Companion UI (Overview, 5,009-node Astrolabe Passive Tree, Glass G-Menu Skills, Paperdoll Gear & Craft Lab, Tools Drawer, HUD Overlay, Cursor Popup, and Whisper Bar).
- **`/pob2-runtime`** — Offline Path of Building 2 runtime bundle, Trade 2 schemas, and crafting affix weights.

---

## Live App Screenshots

<table>
  <tr>
    <td width="50%">
      <img src="docs/assets/screen-passive-tree.jpg" alt="Omen Passive Tree, Heatmap & Target Build Diff" width="100%" /><br />
      <sub><strong>Passive Tree, Heatmap &amp; Target Diff</strong> — 5,009-node PoE 2 1.0 atlas, Weapon Set I/II/III paths, 3-tier LOD offline art atlas, live DPS/eHP heatmap &amp; 1.0 Liquid Emotion anoints</sub>
    </td>
    <td width="50%">
      <img src="docs/assets/screen-shopper.jpg" alt="Omen Smart Item Shopper (Trade 2)" width="100%" /><br />
      <sub><strong>Smart Item Shopper</strong> — plain-English Trade 2 prompts, Instant Buyout &amp; Equippable Now defaults, &lt;200ms PoB2 upgrade simulation &amp; Craft Lab handoff</sub>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/assets/screen-overview.jpg" alt="Omen Live Overview Command Center" width="100%" /><br />
      <sub><strong>Live Overview Command Center</strong> — real-time Clear DPS, eHP, Boss Mana OOM timer, Next 3 Moves &amp; Waystone readiness</sub>
    </td>
    <td width="50%">
      <img src="docs/assets/screen-skills.jpg" alt="Omen Skills, Links & Target Gem Diff" width="100%" /><br />
      <sub><strong>Skills, Links &amp; Target Gem Diff</strong> — PoE 2 Glass G-Menu with 321 skills, 657 supports, Spirit headroom locks &amp; Swap In / Swap Out gem diffs</sub>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/assets/screen-gear.jpg" alt="Omen Gear Paperdoll & PoB2 Craft Lab" width="100%" /><br />
      <sub><strong>Gear Paperdoll &amp; Craft Lab</strong> — F6 10-slot sync, live ModItem.lua affix filtering, Whittling Brick Warnings &amp; EV Craft Strategy Leaderboard</sub>
    </td>
    <td width="50%">
      <img src="docs/assets/screen-waystones.jpg" alt="Omen Auto-PoB2 Waystone Regex & Chat Macros" width="100%" /><br />
      <sub><strong>Waystone Regex &amp; Chat Macros</strong> — Auto-PoB2 danger profiling, strict 50/250-char stash negation regex &amp; foreground-only QoL chat macros</sub>
    </td>
  </tr>
</table>

---

## What Makes Omen Different

Most overlays either show generic trade prices divorced from your character or force you to alt-tab into three browser tabs. **Omen runs literal Path of Building 2 inside Rust** so every item drop, Trade 2 search, craft step, gem link, and waystone mod is evaluated against *your actual build*.

| Pillar | What Omen Delivers in v8.5 |
| :--- | :--- |
| **1. Exact In-Game PoB2 Calcs, 14-Build Starter Catalog &amp; Multi-Stage Builds** | Runs real `PathOfBuilding-PoE2` (`CalcOffence`, `CalcDefence`, `ModParser`, `TradeQueryGenerator`) across **all 10 PoE 2 1.0 classes &amp; 27 ascendancies** with a built-in **14-build 10-Class Starter Catalog** and **30s Onboarding Wizard**. Maps the 5,009-node tree with **Weapon Set I/II/III** paths, 3-tier LOD rendering, offline 1.0 art atlas, **multi-stage `Spec / SkillSet / ItemSet` switching**, **per-slot Target Gear Blueprints**, auto **Target Anoints &amp; Tree Jewels**, **Attribute-Travel Swap diffing**, and full **Skill &amp; Support Gem Diff** (`Drop` / `Swap Out` / `Swap In` + accurate 1.0 Spirit reservation math). |
| **2. Exact-Stat Trade 2 Price Check, Smart Shopper &amp; Fair Compare (`Ctrl+D`)** | Press `Ctrl+D` for **Exact-Stat Trade 2 Price Check** (with inline bounds &amp; **Quick-List `~b/o`** copy) or search Trade 2 in **plain English** (`"belt with lightning and chaos res under 15ex"`) with **Instant Buyout Only** &amp; **Equippable Now** defaults. Runs **Fair Compare** (exact PoE 2 1.0 offhand matrix, **`BLOCKED` verdicts** for Level/Attr/Spirit/Main-Skill blockers, Resist-cap break &amp; Boots MS guards, Flasks/Charms/Jewels/Limit-1 Uniques) in **`<200ms`**, and sends any candidate straight into **Craft Lab** in 1 click. |
| **3. PoE 2 1.0 Craft Lab &amp; Buy vs. Craft Advisor** | Live `ModItem.lua` (`weightVal > 0`) affix filtering, **dynamic Ring affix limits**, **Buy vs. Craft Advisor** (comparing expected craft hit cost against live market comps), **Whittling Brick Warnings**, item-level unlock breakpoints, and exact PoB2-scored EV leaderboards across **Exalted Orbs**, **Omens** (Dextral/Sinistral, Homogenising, Greater 2-draw, Whittling), **1-of-3 &amp; 1-of-6 Desecrated Unveils**, **Essences**, and **Bloodvials / Liquid Emotions / Vaal** outcomes. |
| **4. Batch Waystone Scanner &amp; 50-Char Stash Regex** | Reads your live PoB2 defenses and damage profile to flag Waystone &amp; Precursor Tablet modifiers (`Safe`, `Caution`, `Dangerous`, `Brick`) inside `Ctrl+D` or via the **Batch Waystone &amp; Tablet Scanner** (up to **60 maps** at once), compiling bricked-only copy-ready PoE 2 stash search strings using strict **`!"a|b"` negation syntax** within PoE 2's **50-character** (default) or **250-character** (extended) cap without mid-token truncation. |
| **5. Opt-In Click-Through HUD, Live Economy &amp; Map-Run ROI** | Organized into **4 focused tabs + Tools Drawer**, keeping the Win32 click-through HUD **off by default** (`HUD: Off / On` topbar toggle &amp; `F9`) and exiting cleanly on window close. Dual-source live pricing (**`poe2scout`** + **`poe.ninja`**) with 7-day sparklines plus `Client.txt` map-run profit &amp; **Div/hr ROI** ledger. |
| **6. Portable Guide Packs, Chat Macros &amp; 4-Layer Intake** | Data-only multi-class **`*.guide.json`** packs, 8 foreground-only PoE 2 chat macros (`F5 /hideout` on by default), read-only `Client.txt` tailing, **8-site PoB2 share URL/code** import, OneDrive-aware local PoB2 `.xml` auto-watching, **`F6` 10-slot gear sweep**, and **Official GGG OAuth 2.1 PKCE**. |

---

## Keyboard Shortcuts

All PoE 2–specific shortcuts (`Ctrl+D`, `F5`, and optional chat macros) are dynamically registered **only while Path of Exile 2 is the active foreground window** — Omen never hijacks `F5` or `Ctrl+D` in your browser or editor.

| Shortcut | Scope | Action |
| :--- | :--- | :--- |
| **`Ctrl+D`** | PoE 2 Foreground | Open compact (`388px` default) **Fair Compare, Buy vs. Craft, Exact-Stat Trade 2 & Waystone Danger** popup with mutually exclusive `[Price Filters] / [Craft Odds] / [History]` drawers |
| **`F5`** | PoE 2 Foreground | Send `/hideout` (enabled by default; customizable in Tools -> Chat Macros) |
| **`F6`** | Global | Toggle **Guided Gear Sweep / Scan Mode** to capture equipped slots via `Ctrl+C` |
| **`F7`** | Global | Mark current campaign / leveling guide zone complete |
| **`F9`** | Global | Cycle click-through **In-Game HUD Overlay** mode (Compact / Expanded / Hidden) |
| **`F10`** | Global | Cycle active **Vendor / Stash Regex** preset directly to clipboard |
| **`F11`** | Global | Toggle **HUD Overlay Move / Lock** positioning mode |
| **`F2` / `F3` / `F4`** | PoE 2 Foreground *(opt-in)* | Safe 1-key chat macros: `/remaining`, `/deaths`, `/kick {char}` (toggle on in Tools) |
| **`Alt+1` / `Alt+2`** | PoE 2 Foreground *(opt-in)* | Safe 1-key whisper replies to `@{last_whisper}` ("1 min — in map/boss", "Thanks, GL!") + 2 custom slots |
| **`Ctrl+C` / `Ctrl+Alt+C`** | Passive | Standard PoE 2 item copy — Omen passively updates gear snapshots or dump-tab ROI staging |

---

## Installation (Windows 10 / 11 x64)

Download the latest release from **[GitHub Releases](https://github.com/omen-poe2/omen/releases/latest)**:

### Option A — Windows Installer *(Recommended — Includes 1-Click Auto-Updates)*
1. Download **`Omen_8.6.0_x64-setup.exe`** (current-user NSIS installer, no admin UAC required) or **`Omen_8.6.0_x64_en-US.msi`**.
2. Run the installer (Microsoft Edge WebView2 is preinstalled on Windows 11 and auto-bootstrapped on Windows 10 if needed).
3. Launch **Omen** from the Start Menu. Future releases notify you in-app and install in 1 click via Ed25519-signed updates.

### Option B — Portable ZIP *(Zero-Install)*
1. Download **`Omen_PoE2_v8.6.0_Portable_Windows_x64.zip`**.
2. Extract to any folder outside `Program Files` (e.g. `C:\Games\Omen\`).
3. Double-click **`Omen_PoE2.exe`** — the bundled offline `pob2-runtime` engine, Trade 2 schemas, and craft weights are included alongside the executable.

> **Verify Downloads:** Every release ships with `SHA256SUMS.txt`. Verify any download in PowerShell with:
> ```powershell
> Get-FileHash .\Omen_8.6.0_x64-setup.exe -Algorithm SHA256
> ```

---

## Auto-Updates & PoB2 Runtime Updates

- **Ed25519-Signed App Auto-Updates:** Omen checks `https://github.com/omen-poe2/omen/releases/latest/download/latest.json` via `tauri-plugin-updater`, verifies the minisign cryptographic signature against the embedded public key, shows a prominent top **Update Ready** banner with a live MB/% download progress bar, and installs in 1 click via **Update & Restart**. See [docs/RELEASE_AND_UPDATER_GUIDE.md](docs/RELEASE_AND_UPDATER_GUIDE.md).
- **1-Click In-App PoB2 Runtime & Trade 2 Catalog Updater:** Check upstream `PathOfBuildingCommunity/PathOfBuilding-PoE2` commits on demand, refresh official `pathofexile.com/api/trade2/data/{stats,items}` catalogs in ~2 seconds, or hot-update the offline PoB2 Lua engine with pre-flight LuaJIT boot verification and 1-click rollback.
- **Official GGG OAuth 2.1 Setup:** Maintainers registering an official `client_id` can follow [docs/GGG_OAUTH_REGISTRATION.md](docs/GGG_OAUTH_REGISTRATION.md).

---

## Building from Source

### Prerequisites
- **Windows 10 / 11 (x64)**
- **Rust (`stable-x86_64-pc-windows-msvc`)** via [rustup.rs](https://rustup.rs/)
- **Visual Studio C++ Build Tools** (*Desktop development with C++* workload)
- *(Optional)* **Python 3.10+** — only needed if regenerating `pob2-runtime/bundle` from upstream via `tools/sync_pob2_runtime.py`
- *(Optional)* **Node.js 20+** — only needed if building NSIS/MSI installers via `npx @tauri-apps/cli@2 build`

### Run Unit Tests, QA Safety Gate & Build Release Binary
```powershell
# Run the unified pre-release QA safety gate (syntax, omenCtx, LuaJIT slots, PoE 2 data audit, frontend tests, release Cargo tests)
.\tools\verify_all.ps1

# Full E2E + dual-viewport visual QA against a running local Omen instance (http://127.0.0.1:8765)
.\tools\verify_all.ps1 -Full

# Or run Rust release tests & build directly
cd src-tauri
cargo test --release --lib -- --test-threads=1
cargo build --release
```

The compiled executable is output to `src-tauri\target\release\omen-poe2.exe`.

---

## Brand Assets (`/docs/assets`)

- `docs/assets/omen-mark.svg` — Primary antique-brass Meridian Ring vector mark & favicon
- `docs/assets/omen-app-icon.svg` — 256px Windows 11 desktop / taskbar squircle icon
- `docs/assets/omen-tray-mono.svg` — 16px monochrome system tray icon

## Credits & Acknowledgments

- **[PathOfBuildingCommunity/PathOfBuilding-PoE2](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2)** — Embedded PoE 2 calculation engine, modifier parser, passive tree data, and community mechanics research.
- **[poe2scout](https://poe2scout.com/)** & **[poe.ninja](https://poe.ninja/)** — Live Path of Exile 2 economy valuation and 7-day price history data.

---

<sub>Omen is an independent open-source Path of Exile 2 companion and is not affiliated with Grinding Gear Games. Released under the [MIT License](LICENSE).</sub>
