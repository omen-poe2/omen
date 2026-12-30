<p align="center">
  <img src="docs/assets/og-banner.jpg" alt="OMEN — Local PoB2 Companion for Path of Exile 2" width="100%" />
</p>

<h1 align="center">Omen — Path of Exile 2 Companion &amp; Overlay</h1>

<p align="center">
  <strong>Exact in-game Path of Building 2 calculations, live beside your game.</strong><br />
  All 10 Classes &amp; 27 Ascendancies &middot; PoE 2 1.0.1.1 Craft Studio &amp; Empirical Simulator &middot; Vaal Temple Solver &middot; Smart Item Shopper &middot; Fair Compare &middot; Waystone Stash Regex &middot; Signed Auto-Updates
</p>

<p align="center">
  <a href="https://omen-poe2.github.io/omen/"><strong>Live Site &amp; Interactive Workbench &rarr;</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="https://github.com/omen-poe2/omen/releases/latest"><strong>Download Latest Release (v8.9.1) &rarr;</strong></a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0f172a?style=flat-square" alt="Platform" />
  <img src="https://img.shields.io/badge/Version-v8.9.1-c89e4f?style=flat-square" alt="Version" />
  <img src="https://img.shields.io/badge/Path%20of%20Exile%202-1.0.1.1%20Ready-991b1b?style=flat-square" alt="PoE 2 1.0.1.1" />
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
> - **Zero memory reading, zero DLL injection, zero OCR / live screen scraping, zero gameplay automation** — every chat utility is strictly **1 physical keypress = 1 foreground PoE 2 chat command** (`>=600ms` cooldown and strict slash/whisper allowlist).

---

## Repository Layout

- **`/docs`** — Live GitHub Pages landing site & interactive PoE 2 Workbench (deployed from `main:/docs` at [omen-poe2.github.io/omen](https://omen-poe2.github.io/omen/)), plus [GGG OAuth 2.1 registration](docs/GGG_OAUTH_REGISTRATION.md), engineering invariants, and release guides.
- **`/src-tauri`** — Native Windows **Rust + Tauri v2** desktop application, Win32 click-through overlay & hotkey bridge, embedded LuaJIT PoB2 worker, multi-core Rust **Craft Studio** Monte Carlo simulator & recombinator, **Vaal Temple Solver**, and Ed25519-signed auto-updater.
- **`/ui`** — Authentic PoE 2 Wraeclast Companion UI across **5 focused tabs** (`Overview`, `Passive Tree`, `Skills & Gems`, `Gear & Trade`, `Craft Studio`) + **Tools Drawer** (`Utilities`, `Vaal Temple`, `Diagnostics & Updates`), plus opt-in HUD Overlay, `Ctrl+D` Cursor Popup, and Whisper Bar.
- **`/pob2-runtime`** — Offline Path of Building 2 `v0.28.0` runtime bundle (`5,459`-node `1.0.1` tree), Trade 2 schemas (`9,615` stats, `4,445` items), and empirical PoE 2 `1.0.1.1` crafting spawn weights (`1,136` weighted mods + `106` tag overrides).

---

## Live App Screenshots (v8.7.0)

<table>
  <tr>
    <td width="50%">
      <img src="docs/assets/screen-craft-studio.jpg" alt="Omen Craft Studio (Tab 5) with PoE 2 1.0.1.1 Empirical Weights & Goal Calculator" width="100%" /><br />
      <sub><strong>Omen Craft Studio (Tab 5)</strong> — PoE 2 1.0.1.1 empirical weights (1,136 mods + 106 tag overrides), 9-category emulator, 34 Omens &amp; Kalguuran Sagas, Goal Calculator, multi-core Rust Simulator &amp; Recombinator</sub>
    </td>
    <td width="50%">
      <img src="docs/assets/screen-overview.jpg" alt="Omen Live Overview Command Center" width="100%" /><br />
      <sub><strong>Live Overview Command Center</strong> — real-time Clear DPS, eHP, Boss Mana &amp; Spirit checks, Target Build Gap tracker, Next 3 Moves &amp; Waystone readiness</sub>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/assets/screen-passive-tree.jpg" alt="Omen Passive Tree, Heatmap & Target Build Diff" width="100%" /><br />
      <sub><strong>Passive Tree, Heatmap &amp; Target Diff</strong> — 5,459-node PoE 2 1.0.1 atlas across all 10 classes &amp; 27 ascendancies, Weapon Set I/II/III paths, 3-tier LOD offline art &amp; Liquid Emotion anoints</sub>
    </td>
    <td width="50%">
      <img src="docs/assets/screen-shopper.jpg" alt="Omen Build Diagnosis & Smart Item Shopper (Trade 2)" width="100%" /><br />
      <sub><strong>Build Diagnosis &amp; Smart Item Shopper</strong> — automatic PoB2 bottleneck fixes, plain-English Trade 2 prompts, Instant Buyout &amp; Equippable Now defaults &amp; &lt;200ms upgrade simulation</sub>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/assets/screen-skills.jpg" alt="Omen Skills, Links & Target Gem Diff" width="100%" /><br />
      <sub><strong>Skills, Links &amp; Target Gem Diff</strong> — PoE 2 Glass G-Menu with 761 skills, 842 supports, exact 1.0.1 Spirit headroom, 20%Q priority queue &amp; Swap In / Swap Out gem diffs</sub>
    </td>
    <td width="50%">
      <img src="docs/assets/screen-gear.jpg" alt="Omen Gear Paperdoll & PoB2 Craft Lab" width="100%" /><br />
      <sub><strong>Gear Paperdoll &amp; Craft Lab</strong> — F6 10-slot sync, full Shield &amp; Quarterstaff parity, Buy vs. Craft Advisor, Whittling Brick Warnings &amp; 1-click Craft Studio handoff</sub>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/assets/screen-temple.jpg" alt="Omen Vaal Temple Solver" width="100%" /><br />
      <sub><strong>Vaal Temple Solver ("No Thinking Required")</strong> — 9&times;9 room/medallion planner with Snake Chain, Easy Vaal Infusers &amp; Boss Rush strategies, step-by-step console orders &amp; Snap &amp; Go screenshot paste</sub>
    </td>
    <td width="50%">
      <img src="docs/assets/screen-waystones.jpg" alt="Omen Auto-PoB2 Waystone Regex & Chat Macros" width="100%" /><br />
      <sub><strong>Batch Waystone Scanner &amp; Chat Macros</strong> — 60-map Auto-PoB2 danger profiling, strict 50/250-char stash negation regex &amp; foreground-only QoL chat macros</sub>
    </td>
  </tr>
</table>

---

## What Makes Omen Different

Most overlays either show generic trade prices divorced from your character or force you to alt-tab into four browser tabs. **Omen runs literal Path of Building 2 inside Rust** so every item drop, Trade 2 search, crafting simulation, gem link, and waystone mod is evaluated directly against *your actual build*.

| Pillar | What Omen Delivers in v8.7.0 |
| :--- | :--- |
| **1. Tab 5: Omen Craft Studio &amp; Empirical PoE 2 `1.0.1.1` Engine** | Full local crafting workbench across **1,558 item bases** backed by empirical `poe2db-empirical-v2` spawn weights (**1,136 weighted mods + 106 tag overrides**). Emulates **9 PoE 2 `1.0.1.1` crafting categories** (Currencies, 82 Essences, Desecration 1-of-3 / 1-of-6 Unveils + Abyssal Echoes reroll, Socketables, Temple, Arcane Fluxes, Marking, Generate, Misc) and **34 Omens &amp; Kalguuran Sagas**, paired with a **Goal Calculator** (`AND`/`OR`/`COUNT`/`NOT` + Auto-Target from your PoB2 build + 50/63/75/90/99% confidence table), **multi-core Rust Monte Carlo Simulator** (up to 50k trials, step funnel, shopping list &amp; 1-click Rule 10 Markdown), **Recombinator** with Low-Weight T1 Base-Trap warnings, and persistent **Craft Stash** + `CoE 2` export. |
| **2. Exact In-Game PoB2 `v0.28.0` Calcs, 10-Class Catalog &amp; Guide Packs** | Runs real `PathOfBuilding-PoE2` (`CalcOffence`, `CalcDefence`, `ModParser`, `TradeQueryGenerator`) across **all 10 PoE 2 `1.0.1` classes &amp; 27 ascendancies** (including full Shield `Tower`/`Crest`/`Targe`/`Buckler` &amp; `Quarterstaff` support) with an offline **Starter Catalog**, bundled multi-stage **`*.guide.json` Guide Packs**, and a **30s Onboarding Wizard**. Maps the **5,459-node** PoE 2 `1.0.1` tree with **Weapon Set I/II/III** paths, 3-tier LOD rendering, offline art (**3,138 items, 842 supports, 761 skills**), Ascendancy Trial-altar respec guidance, and full **Skill &amp; Support Gem Diff**. |
| **3. Build Diagnosis, Exact-Stat Trade 2 Price Check &amp; Smart Shopper (`Ctrl+D`)** | Press `Ctrl+D` for **Exact-Stat Trade 2 Price Check** (`9,615` live stats, inline bounds &amp; **Quick-List `~b/o`** copy), click 1-click **Build Diagnosis** bottleneck fixes (`Fix Boots`, `Fix Ring 1`, `Fix Spirit`), or search Trade 2 in **plain English** with **Instant Buyout Only**, **Safe Attrs**, and **Equippable Now** defaults. Runs **Fair Compare** (`<200ms`, exact PoE 2 `1.0.1` offhand matrix, `BLOCKED` guards) and hands any candidate straight into **Craft Lab** or **Craft Studio** in 1 click. |
| **4. Vaal Temple Solver ("No Thinking Required")** | Dedicated 9&times;9 **Vaal Temple Planner** in the Tools Drawer supporting **Farm Currency &amp; Drops (Snake Chain)**, **Easy Vaal Infusers**, **Boss Rush &amp; Atlas**, and **Custom `TS1` Layouts** — outputs exact numbered console placement &amp; medallion steps, Xipocado's Console choices, After-Run sync, and local manual screenshot paste (`Snap &amp; Go`) with zero background screen capture. |
| **5. Batch Waystone Scanner, Opt-In HUD &amp; Dual-Source Live Economy** | Auto-PoB2 Waystone &amp; Precursor Tablet danger profiling (`Safe`, `Caution`, `Dangerous`, `Brick`) for up to **60 maps** at once, compiling bricked-only **`!"a|b"` negation regex** within PoE 2's **50-char** (or 250-char) stash cap pinned to `F10`. Keeps the Win32 click-through HUD **off by default** (`F9`), tracks live **`poe2scout` + `poe.ninja`** rates (incl. `Expedition` Fluxes, `Verisium`, `Ritual`, `Idols`, `Forgemarks`, `Abyss`, `Delirium`), and logs `Client.txt` **Div/hr Map-Run ROI**. |
| **6. 4-Layer Build Intake &amp; Official GGG OAuth 2.1 PKCE** | Read-only `Client.txt` tailing, **8-site PoB2 share URL/code** import, OneDrive-aware local PoB2 `.xml` auto-watching, **`F6` 10-slot gear sweep**, foreground-only PoE 2 chat macros (`F5 /hideout` on by default), and **Official GGG OAuth 2.1 PKCE (`S256`)** ready for GGG client registration. |

---

## Keyboard Shortcuts

All PoE 2–specific shortcuts (`Ctrl+D`, `F5`, and optional chat macros) are dynamically registered **only while Path of Exile 2 is the active foreground window** — Omen never hijacks `F5` or `Ctrl+D` in your browser or editor.

| Shortcut | Scope | Action |
| :--- | :--- | :--- |
| **`1` – `5`** | Omen Window | Switch between **Overview (`1`)**, **Passive Tree (`2`)**, **Skills &amp; Gems (`3`)**, **Gear &amp; Trade (`4`)**, and **Craft Studio (`5`)** |
| **`,`** | Omen Window | Open / close the **Tools Drawer** (`Utilities`, `Vaal Temple`, `Diagnostics & Updates`) |
| **`Ctrl+D`** | PoE 2 Foreground | Open compact (`388px` default) **Fair Compare, Buy vs. Craft, Exact-Stat Trade 2 &amp; Waystone Danger** popup with `[Price Filters] / [Craft Odds] / [History]` drawers and 1-click **Craft Studio** handoff |
| **`F5`** | PoE 2 Foreground | Send `/hideout` (enabled by default; customizable in Tools &rarr; Chat Macros) |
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
1. Download **`Omen_8.9.1_x64-setup.exe`** (current-user NSIS installer, no admin UAC required) or **`Omen_8.9.1_x64_en-US.msi`**.
2. Run the installer (Microsoft Edge WebView2 is preinstalled on Windows 11 and auto-bootstrapped on Windows 10 if needed).
3. Launch **Omen** from the Start Menu. Future releases notify you in-app and install in 1 click via Ed25519-signed updates.

### Option B — Portable ZIP *(Zero-Install)*
1. Download **`Omen_PoE2_v8.9.1_Portable_Windows_x64.zip`**.
2. Extract to any folder outside `Program Files` (e.g. `C:\Games\Omen\`).
3. Double-click **`Omen_PoE2.exe`** — the bundled offline `pob2-runtime` engine, Trade 2 schemas, and PoE 2 `1.0.1.1` empirical craft weights are included alongside the executable.

> **Verify Downloads:** Every release ships with `SHA256SUMS.txt`. Verify any download in PowerShell with:
> ```powershell
> Get-FileHash .\Omen_8.9.1_x64-setup.exe -Algorithm SHA256
> ```

---

## Auto-Updates &amp; PoB2 Runtime Updates

- **Ed25519-Signed App Auto-Updates:** Omen checks `https://github.com/omen-poe2/omen/releases/latest/download/latest.json` via `tauri-plugin-updater`, verifies the minisign cryptographic signature against the embedded public key, shows a prominent top **Update Ready** banner with a live MB/% download progress bar, and installs in 1 click via **Update &amp; Restart**. See [docs/RELEASE_AND_UPDATER_GUIDE.md](docs/RELEASE_AND_UPDATER_GUIDE.md).
- **1-Click In-App PoB2 Runtime &amp; Trade 2 Catalog Updater:** Check upstream `PathOfBuildingCommunity/PathOfBuilding-PoE2` commits on demand, refresh official `pathofexile.com/api/trade2/data/{stats,items}` catalogs in ~2 seconds, refresh empirical `craft_weights.json`, or hot-update the offline PoB2 Lua engine with pre-flight LuaJIT boot verification and 1-click rollback.
- **Official GGG OAuth 2.1 Setup:** See [docs/GGG_OAUTH_REGISTRATION.md](docs/GGG_OAUTH_REGISTRATION.md) for our public PKCE client architecture, scope list (`account:profile account:characters`), and GGG API registration guide.

---

## Building from Source

### Prerequisites
- **Windows 10 / 11 (x64)**
- **Rust (`stable-x86_64-pc-windows-msvc`)** via [rustup.rs](https://rustup.rs/)
- **Visual Studio C++ Build Tools** (*Desktop development with C++* workload)
- *(Optional)* **Python 3.10+** — only needed if regenerating `pob2-runtime/bundle` from upstream via `tools/sync_pob2_runtime.py`
- *(Optional)* **Node.js 20+** — only needed if building NSIS/MSI installers via `npx @tauri-apps/cli@2 build`

### Run Unit Tests, QA Safety Gate &amp; Build Release Binary
```powershell
# Run the unified pre-release QA safety gate (syntax, omenCtx, LuaJIT slots, PoE 2 data audit, frontend & temple tests, release Cargo tests)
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

- `docs/assets/omen-mark.svg` — Primary antique-brass Meridian Ring vector mark &amp; favicon
- `docs/assets/omen-app-icon.svg` — 256px Windows 11 desktop / taskbar squircle icon
- `docs/assets/omen-tray-mono.svg` — 16px monochrome system tray icon

## Credits &amp; Acknowledgments

- **[PathOfBuildingCommunity/PathOfBuilding-PoE2](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2)** — Embedded PoE 2 calculation engine, modifier parser, passive tree data, and community mechanics research.
- **[poe2scout](https://poe2scout.com/)** &amp; **[poe.ninja](https://poe.ninja/)** — Live Path of Exile 2 economy valuation and 7-day price history data.

---

<sub>This product isn't affiliated with or endorsed by Grinding Gear Games in any way. Omen is an independent open-source Path of Exile 2 companion released under the [MIT License](LICENSE).</sub>
