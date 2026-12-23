# Omen Engineering Log & Institutional Memory

> **Canonical Reference for Omen (Path of Exile 2 Companion & Overlay — `omen-poe2/omen`)**
> Checked into git so every future engineer and release starts with verified ground truth instead of relying on truncated session context.
> Every class name, ascendancy, item class, gem name, stat hash, and file path below is verified directly against the bundled `pob2-runtime/bundle/src/` Lua data and the Rust/Tauri v2 source tree.

---

## Section 1: System Architecture & Non-Negotiable Invariants

### 1.1 Runtime Stack & Process Topology
- **Desktop Shell:** Native Windows **Rust + Tauri v2** (`src-tauri/src/lib.rs`, `src-tauri/src/main.rs`) with `tauri-plugin-updater` (Ed25519 signed) and `tauri-plugin-process`.
- **Local HTTP & IPC API:** Modular Axum HTTP server on `http://127.0.0.1:8765` split into 8 domain submodules under `src-tauri/src/http_api/` (`mod.rs`, `state_hud.rs`, `gear_skills.rs`, `imports.rs`, `calc.rs`, `trade.rs`, `tools.rs`, `tests.rs`) + `src-tauri/src/starter_catalog.rs` (curated offline 10-class starter catalog), plus zero-CORS in-memory Tauri `local_api` IPC. CORS strictly allowlists `tauri://localhost`, `https://tauri.localhost`, `http://tauri.localhost`, `http://127.0.0.1[:port]`, and `http://localhost[:port]`.
- **Embedded Headless PoB2 Engine:** Dedicated Rust worker thread (`src-tauri/src/pob_engine/worker.rs`) hosting a sandboxed offline LuaJIT VM booting `pob2-runtime/bundle/src/` via 6 acyclic bridge modules under `src-tauri/src/pob_engine/bridge/` (`core.lua`, `sync.lua`, `compare.lua`, `import.lua`, `advisors.lua`, `craft.lua`; max `59/200` locals per chunk via shared `local B = ...` table; `ARC_BRIDGE.*`).
- **Modular Static Frontend (`ui/assets/modules/`):** 17 classic deferred modules (`seed_data`, `art_engine`, `item_parser`, `updaters`, `buy_vs_craft`, `craft_lab`, `tools_waystone`, `tools_economy`, `tools_roi`, `tools_macros`, `stage_switcher`, `onboarding_wizard`, `starter_browser`, plus the 4 core tab modules `tab_overview`, `tab_tree`, `tab_skills`, `tab_gear`) loaded before the lean `ui/assets/app.js` Core Shell (~5,060 lines, down 71% from 17,561 lines) via `window.OmenModules` and 185 live `Object.defineProperties` getter/setter bindings on `omenCtx` (zero ES-module `file://` CORS issues under `tauri://localhost`).
  - Sandbox strips `os.execute`, `io.popen`, `ffi`, and `lcurl` before any PoB2 Lua script executes.
  - State-hash memoized `sync_live_to_pob` (`<1ms` no-op when unchanged); `<15ms` item swap deltas; `<92ms` Craft & Currency Simulator.
- **Single Source of Version Truth (`CARGO_PKG_VERSION`):**
  - Backend `/api/status` emits `concat!(env!("CARGO_PKG_VERSION"), "-omen-pob2")`.
  - Release bumps MUST synchronize `"version"` across `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` (verified automatically by `tools/fast_release.ps1`).
  - Signed auto-updater endpoint: `https://github.com/omen-poe2/omen/releases/latest/download/latest.json` verified against `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`. Private signing keys NEVER enter git (`C:\Users\KyleD\.tauri\omen_poe2_updater.key` locally; `TAURI_SIGNING_PRIVATE_KEY` in GitHub Actions).
- **App Data & Legacy Preservation:** Persists state in `%APPDATA%\Omen\arc_live_state.json` and `%APPDATA%\Omen\config.json` (non-destructively migrated from `%APPDATA%\ARC Overdrive`). Never clobbers user loot filter files or Medal.tv WAV hooks under `Documents\My Games\Path of Exile 2\`.

### 1.2 100% GGG Terms of Service Compliance (Hard Invariant)
- **Allowed inputs ONLY:**
  1. Read-only `Client.txt` tailing (`FILE_SHARE_READ | FILE_SHARE_WRITE`, zero write handles).
  2. Manual `Ctrl+C` / `Ctrl+D` clipboard inspection (zero synthetic keystrokes to read items).
  3. Official GGG PKCE OAuth 2.1 (`src-tauri/src/oauth.rs`) with Windows DPAPI token storage (`zero POESESSID`; hard guard rejects spoofing another app's `client_id` such as `"pob"`).
  4. Foreground-only 1-key chat macros (`src-tauri/src/chat_macros.rs`): strictly require `!IsIconic` + `is_poe2_focused()`, allowlisted commands only, and `>= 600ms` cooldown.
- **Strictly Forbidden:** Zero memory reading, zero DLL injection, zero OCR/screen scraping, zero automated gameplay actions, zero `POESESSID` scraping.

### 1.3 Visual Design, Windowing & Asset Invariants
- **Zero Emojis Anywhere:** Never place Unicode emojis in UI HTML, CSS, JS, Rust toast messages, or CLI scripts. Use custom SVG icons in `ui/assets/icons.js`.
- **Authentic PoE 2 Wraeclast Palette:** Obsidian & Burnished Gold (`#0a0c10`, `#c89e4f` / `#e8c57b`), Mana Sapphire (`#5b9ee6`), Dex Emerald (`#48a870`), Str Crimson (`#c94a4a`), Breach Amethyst (`#9d7ce0`). Never use cyberpunk neon cyan/hot-pink or fabricated telemetry.
- **Strict 4-Tab Layout:** Strictly **4 main tabs** (`Overview`, `Passive Tree`, `Skills & Gems`, `Gear & Trade`) plus the **Tools Slide-Over Drawer** (Utilities + Diagnostics/Updates). Tab 3 remains the readable PoE 2 Glass G-Menu. `Ctrl+D` popup defaults compact (`<= 360px`) with mutually exclusive `[Price Filters]` / `[Craft Odds]` drawers.
- **Frameless Window Drag Region (`data-tauri-drag-region="deep"`):**
  - Main window header in `ui/index.html` uses `<header class="topbar" data-tauri-drag-region="deep">`, with interactive window buttons explicitly opted out via `data-tauri-drag-region="false"`. Never strip `data-tauri-drag-region="deep"` or drag breaks on child title/logo spans.
  - Overlay HUD in `ui/overlay.html` carries `data-tauri-drag-region` on its draggable surfaces and rejects Windows `-32000` minimized sentinel coordinates when saving/restoring window position.
- **Offline Skill Atlas, Item Art Map & Allowlisted Art Proxy:**
  - Active/support skill icons load offline from `ui/assets/skill_atlas.png` + `ui/assets/skill_atlas.json` (built from `pob2-runtime/upstream/src/Data/Skills/gem-icons_64_64_BC1.dds.zst` via `tools/build_skill_atlas.mjs`).
  - Gear base types, uniques, runes, currency, and support gem art paths map via compact `ui/assets/item_art_map.json` (built via `tools/build_item_art_map.mjs` with shared `https://cdn.poe2db.tw/image/` prefix).
  - Any runtime image proxy (`/api/art/proxy`) MUST enforce a strict CDN host allowlist (e.g. `cdn.poe2db.tw` / `web.poecdn.com`), HTTPS-only, non-private IP resolution, and bounded response size — never an open SSRF proxy.
- **GitHub Pages Protection (`main:/docs`):** Live site `https://omen-poe2.github.io/omen/` serves from `main:/docs`. NEVER overwrite or break `docs/.nojekyll`, `docs/index.html`, `docs/styles.css`, `docs/app.js`, `docs/galaxy-tree.js`, `docs/assets/*`, or root `LICENSE`.
- **Disk-Space Rule (`--release` Cargo Tests Only):** NEVER run debug `cargo test` (debug artifacts consume many GB of disk). ALWAYS run `cargo test --release --lib -- --test-threads=1`.

---

## Section 2: PoE 2 `1.0` (`Conquerors of Wraeclast`) Ground-Truth Rules & Traps

### 2.1 Exact PoE 2 `1.0` Classes, Ascendancies & Tree XML IDs
Verified verbatim from `pob2-runtime/bundle/src/TreeData/1_0/tree.lua` (**10 base classes, 27 ascendancies**):

| Lua Index | Base Class | `integerId` (`classInternalId`) | Ascendancies (`ascendClassId`: `internalId`) |
|---:|---|---:|---|
| 1 | **Ranger** | `2` | Deadeye (`1`: `Ranger1`), Pathfinder (`2`: `Ranger3`) |
| 2 | **Huntress** | `8` | Amazon (`1`: `Huntress1`), Spirit Walker (`2`: `Huntress2`), Ritualist (`3`: `Huntress3`) |
| 3 | **Warrior** | `6` | Titan (`1`: `Warrior1`), Warbringer (`2`: `Warrior2`), Smith of Kitava (`3`: `Warrior3`) |
| 4 | **Duelist** | `3` | Master at Arms (`1`: `Duelist1`), Knight (`2`: `Duelist2`) |
| 5 | **Mercenary** | `9` | Tactician (`1`: `Mercenary1`), Witchhunter (`2`: `Mercenary2`), Gemling Legionnaire (`3`: `Mercenary3`) |
| 6 | **Druid** | `11` | Oracle (`1`: `Druid1`), Shaman (`2`: `Druid2`) |
| 7 | **Witch** | `1` | Infernalist (`1`: `Witch1`), Blood Mage (`2`: `Witch2`), Lich (`3`: `Witch3`), Abyssal Lich (`4`: `Witch3b`) |
| 8 | **Sorceress** | `7` | Stormweaver (`1`: `Sorceress1`), Chronomancer (`2`: `Sorceress2`), Disciple of Varashta (`3`: `Sorceress3`) |
| 9 | **Shadow** | `4` | Assassin (`1`: `Shadow1`), Infiltrator (`2`: `Shadow2`) |
| 10 | **Monk** | `10` | Martial Artist (`1`: `Monk1`), Invoker (`2`: `Monk2`), Acolyte of Chayula (`3`: `Monk3`) |

**TRAP — `<Spec>` `classId` vs `classInternalId` / `ascendancyInternalId`:**
In `Classes/PassiveSpec.lua`, if `<Spec>` omits `classInternalId`, PoB2 falls back to `legacyClassIdMap["1_0"][classId]`, which silently remaps `classId="2"` from Huntress to Ranger (because `Ranger.integerId == 2`) and remaps `0_1` Blood Mage (`ascendClassId="2"`) onto Lich. Always emit or preserve `classInternalId` (from `integerId`) and `ascendancyInternalId` (e.g., `"Huntress1"`, `"Witch2"`, `"Mercenary3"`).

**TRAP — PoE 2 `1.0` Renamed Bases & Gems (Never Guess 0.1 Names):**
- Legacy `Expert ...` bases do not exist in `1.0`; use exact `Data/Bases/*.lua` names (e.g., `Desolate Crossbow`, `Cumbrous Crossbow`, `Falconer's Jacket`, `Quickslip Shoes`, `Sacred Focus`, `Dueling Wand`, `Voltaic Staff`).
- Key `1.0` gem renames verified in `Data/Gems.lua`: `Galvanic Shards` -> **`Galvanic Rounds`**, `Shockburst Rounds` -> **`Shockburst Shards`**, `Martial Tempo` -> **`Rapid Attacks I/II`**, `Primal Armament` -> **`Elemental Armament I/II`**.

### 2.2 Weapon & Offhand Matrix (`CalcSetup.lua` Auto-Repatch)
Upstream PoB2 shipped a broken `overrideTwoHand` check in `src/Modules/CalcSetup.lua` (`not weaponTypeInfo[type].oneHand`) that falsely treated **Sceptres** as 2H, failed to unequip **Quivers** under 1H swaps, and allowed **Warstaff Quarterstaves** to pair with Foci under `Instruments of Power`.
- **Canonical PoE 2 `1.0` Offhand Rules (`OMEN_V720_OFFHAND_MATRIX`):**
  - **Sceptre** is strictly **1H** (`repType ~= "Sceptre"`), valid in both Weapon 1 and Weapon 2 (e.g., Spear + Sceptre on Amazon, Wand + Sceptre, Sceptre + Shield/Focus).
  - **2H Weapons** (`Crossbow`, `Bow`, `Staff`, `Talisman`, `Trap`, `Two Hand Sword/Axe/Mace`) lock Weapon 2 EXCEPT for:
    - `Bow` + `Quiver` (always allowed), or `Bow` + `Wand` (with `Arcane Archery`).
    - `Talisman` + non-Unique/non-Relic `Sceptre` (with `Lord of the Wilds`).
    - Spell `Staff` (`subType ~= "Warstaff"` — NEVER Quarterstaff!) + `Focus` (with `Instruments of Power`).
    - `Two Hand Sword/Axe/Mace` + non-Quiver Shield/Buckler/Focus/Sceptre/1H (non-Spear)/2H-Axe/Mace/Sword (with `Giant's Blood`).
  - **1H Weapons** allow `Shield`, `Buckler`, `Focus`, `Sceptre`, and valid dual-wield combinations (excluding `Wand`/`Sceptre` dual-wield with melee 1H or offhand `Spear`).
- **Auto-Repatch Invariant (`src-tauri/src/pob_engine/updater.rs`):** `patch_calc_setup_offhand_matrix()` and `ensure_calc_setup_patched_on_disk()` automatically and idempotently reapply `OMEN_V720_OFFHAND_MATRIX` both during PoB2 runtime extraction/updates (`Update PoB2 Data`) and on worker boot with user runtime overrides.

### 2.3 Three Identical-Text `#% more Spell Damage` Trade 2 Stat Hashes
In PoE 2 `1.0` (`Data/TradeSiteStats.lua`), **three completely different stat hashes share the exact identical text `"#% more Spell Damage"`** — using the wrong hash on Trade 2 returns **0 search results**:
- **Staff (`weapon.staff`):** `explicit.stat_2886964002` (also `fractured.*`, `crafted.*`, `desecrated.*`)
- **Wand (`weapon.wand`):** `explicit.stat_586295982`
- **Focus (`armour.focus`):** `explicit.stat_3217704906`

`SLOT_SPECIFIC_STAT_HASHES` and `is_invalid_1_0_explicit_mod_for_category()` in `src-tauri/src/pob_engine/trade2.rs` enforce strict category-to-hash binding across price checks, weighted upgrade queries, and Slot Priority Advisor.

### 2.4 Legacy `weightVal = 0` PoE 2 `1.0` Dead Explicit Mods
In PoE 2 `1.0` (`Data/ModItem.lua`), these legacy `0.1–0.4` explicit mods have `weightVal = 0` and CANNOT roll as `explicit.*` on new `1.0` rare drops (though `rune.*` / `enchant.*` variants remain valid):
- **Wand / Staff / Focus (`weapon.wand`, `weapon.staff`, `armour.focus`):**
  - `explicit.stat_2974417149` (`#% increased Spell Damage`)
  - `explicit.stat_3962278098` (`#% increased Fire Damage`)
  - `explicit.stat_3291658075` (`#% increased Cold Damage`)
  - `explicit.stat_2231156303` (`#% increased Lightning Damage`)
  - `explicit.stat_736967255` (`#% increased Chaos Damage`)
- **Ring (`accessory.ring`):**
  - `explicit.stat_3489782002` (`+# to maximum Energy Shield`)

Never emit these dead `explicit.*` IDs in upgrade/shopper queries (`is_invalid_1_0_explicit_mod_for_category` filters them out).

### 2.5 Spirit Reservation (`reservationMultiplier` vs `manaMultiplier`)
- **CRITICAL TRAP:** Support gems in PoE 2 `1.0` (`Data/Skills/*.lua`) have BOTH `manaMultiplier` (affects active Mana cost ONLY) and `reservationMultiplier` (affects Spirit reservation ONLY, e.g., `110` = `1.10x`, `120` = `1.20x`).
- **Rule:** Strict Spirit reservation math (`bridge.lua` lines ~374–520 & ~7335) MUST read ONLY `reservationMultiplier` and `spiritReservationFlat` — **NEVER fall back to `manaMultiplier`!** Falling back to `manaMultiplier` wildly inflates Spirit usage on persistent buffs/minions and triggers bogus Spirit blockers.
- Skeletal Minion Spirit costs scale down with gem level (`live_sync.rs:spirit_cost_for_skill_id_at_level`), verified against `Data/Skills/act_int.lua`.

### 2.6 Banned `"Shields"` Loot Filter Class
- PoE 2 `1.0` does **NOT** have a generic `"Shields"` loot filter class — using `Class == "Shields"` causes PoE 2 to reject the entire `.filter` file on load!
- Valid PoE 2 `1.0` offhand shield classes in `src-tauri/src/poe_files.rs` (`ALL_GEAR_CLASSES`): `"Bucklers"`, `"Crest Shields"`, `"Targes"`, `"Tower Shields"`, plus `"Foci"`, `"Quivers"`, `"Talismans"`, `"Traps"`, `"Spears"`, `"Quarterstaves"`, `"Flails"`, `"Crossbows"`, etc.

### 2.7 Minion Spectres, Weapon-Set Skills & PoB2 XML Fidelity
- **Spectres & Companions (`b.spectreList` / `b.beastList`):**
  - Imported `<Gem nameSpec="Spectre: Vaal Guard" count="7" skillMinion="VaalGuard" skillMinionSkill="2"/>` requires repopulating `b.spectreList` (for `SummonSpectrePlayer` / `Spectre:*`) and `b.beastList` (for `SummonBeastPlayer` / `Companion:*` / `Tame Beast`) inside `bridge.lua` (~line 2370) AND preserving `count`, `skillMinion`, `skillMinionSkill`, plus `<Build><Spectre id="..."/>` auto-injection so PoB2 computes real multi-spectre DPS (`xN`) instead of 0 or 1x.
- **`<Skill set1="true" set2="true" set3="true">` Requirement:**
  - In PoB2 `1.0`, `<Skill>` XML nodes without `set1="true"` / `set2="true"` are treated as disabled in Weapon Set I & II, yielding `0 DPS` even with valid gems and gear.
  - `<Spec>` attribute travel nodes require `<Overrides><AttributeOverride strNodes="..." dexNodes="..." intNodes="..."/></Overrides>` so the character receives real Str/Dex/Int on travel nodes.
- **Headless Worker Hazard (`ImportTab.lua:383` sticky `main.promptMsg`):**
  - Upstream PoB2 `Classes/ImportTab.lua:383` (`self.exportItemSetId = value.key` inside `RefreshBuildPlannerSets`) throws `attempt to index local 'value' (a nil value)` whenever `build.itemsTab.itemSetOrderList` is empty during `arc_new_build()`.
  - In `v7.4.0`, this error sets `main.promptMsg` permanently in the headless LuaJIT worker, causing subsequent `arc_new_build()` / `sync_character` / `import_character_json` calls to fail until restart. Always ensure `<ItemSet id="1" title="Default" weaponSet="1">` is present and guard `RefreshBuildPlannerSets` / clear stale `main.promptMsg` in the bridge/worker.
- **GGG Character JSON `nil == nil` Overwrite Trap (`ImportTab.lua:1702`):**
  - Upstream PoB2 `ImportTab:ImportItem` checks `if item.uniqueID == itemData.id then repIndex = index`. When a GGG JSON payload omits `id`, Lua evaluates `nil == nil` as `true`, overwriting every previous equipped item in place so only the final slot survives! `bridge.lua:import_character_json` MUST synthesize unique `omen_eq_<idx>` / `omen_jw_<idx>` IDs whenever `it.id` is absent.
- **Lua Empty Table `{}` -> JSON `[]` Deserialization Trap (`worker.rs`):**
  - Never deserialize complex Rust structs (`PobCharacterSheet` with `BTreeMap` fields) by round-tripping through `call_bridge::<_, serde_json::Value>` + `serde_json::from_value`: `mlua`'s `Value` serializer encodes empty Lua tables `{}` as JSON arrays `[]`, silently failing `BTreeMap` deserialization! Always deserialize directly via `call_bridge_noarg::<PobCharacterSheet>(&pob, "get_character_sheet")`.
- **Stale WebView `sync-ui-state` Level/Name Clobber Race (`http_api.rs:2561` & `app.js:18167`):**
  - Every character mutation in `POST /api/sync-ui-state` (`charName`, `level`, `allocatedCount`, `ascAllocatedCount`, `allocatedNodeIds`, `pobImportNodes`) MUST stay strictly inside the `baseStateRev >= cur_rev` guard; AND `app.js`'s `/api/state` poll MUST sync `state.level` bidirectionally (`if (newL > 0 && newL !== state.level) state.level = newL`), never one-way (`newL > state.level`), or switching to a lower-level build causes the WebView to echo its stale higher level right back onto the server with the updated `stateRev`.
- **Multi-Line Trade-Copy `Requirements:` Block Trap (`Item.lua:853`):**
  - PoE 2 `Item.lua:853` only parses single-line `Requires: Level N, X Str, Y Dex`. Trade-site/PoE-1 multi-line `Requirements:\nLevel: N\nStr: X\nDex: Y` fails to set `item.requirements.level` (bypassing `hasLevelBlocker`) and leaks `Str: X` / `Dex: Y` as false unparsed mod warnings. `bridge.lua:normalize_requirements_block()` normalizes multi-line blocks into native PoE 2 `Requires:` lines before `new("Item"):Item(rawText)`.

### 2.8 `ConfigTab` `customModsList` & Stacked Additive Quest Custom Mods
- PoB2 `1.0` stores custom modifier text in `activeCfgSet.customModsList` (array of `{ title, enabled, text }`), NOT just legacy `input.customMods`.
- Clearing legacy `inp["customMods"] = nil` and writing merged lines into `activeCfgSet.customModsList` (`bridge.lua` ~lines 1636–1685) prevents stale imported mods from sticking across re-syncs.
- **Stacked Additive Quest Bonuses:** Permanent campaign rewards in PoE 2 stack identically named lines (e.g., Act 1 Freythorn `+30 to Spirit` AND Act 3 Ignagduk `+30 to Spirit`; multiple `+10% to Lightning Resistance` quests). `append_custom_text` MUST NOT deduplicate user/quest lines within `cfg.customMods` (`skipIfSeen = false`) — only deduplicate overlapping lines coming from `importedCustomMods` (`skipIfSeen = true`)!

### 2.9 Trade 2 Market Price-Check Precision & Price-Fixer Defense
- **Pure + Hybrid Mod Summation:** Weapons with both Pure (`145% increased Physical Damage`) and Hybrid (`68% increased Physical Damage` + `+112 Accuracy`) map BOTH lines to `explicit.stat_1509134228`. Never discard the second line via `seen_ids.insert()` — SUM values sharing the same `stat_id` (`145 + 68 = 213%`) before computing the Trade 2 `min` bound!
- **Discrete Integer Min-Roll Breakpoints:** Never blindly multiply discrete high-value tier mods by `0.85` (`floor(v * 0.85)`):
  - `+5 to Level of all Projectile Skills` -> `floor(5 * 0.85) = 4` (ruins price check by an order of magnitude!). Must keep `min = 5`.
  - `+1 to Level of all Spell Skills` -> `floor(1 * 0.85) = 0` (useless filter!). Must keep `min = 1`.
  - `35% increased Movement Speed` -> `floor(35 * 0.85) = 29` (drops from 35% tier into 25-30% trash!). Must preserve exact `35` tier breakpoint.
- **Default-Checked High-Value Amulet Mods:** Amulet `Allocates <Notable>` enchants (`enchant.stat_2954116742|<hash>`) and `% increased Rarity of Items found` (`explicit.stat_3917489142`) + `+Spirit` must default-checked on Amulet price checks.
- **`securable` vs `available` & Uncorrupted Defense:**
  - Always default `query.status.option` to **`"securable"`** (Instant Buyout / Merchant's Tab only), NEVER `"available"`, to defeat AFK price-fixers.
  - When price-checking an uncorrupted item (`!parsed.corrupted`), set `misc_filters.filters.corrupted.option = "false"` so bricked corrupted listings do not artificially depress market comps; never force `corrupted: "false"` when the item itself IS corrupted.

### 2.10 Fair Compare Parity & Verdict Guardrails
- **Amulet Anoint & Caster/Weapon Quality Parity:** When comparing an unanointed candidate Amulet against an Anointed equipped Amulet, Fair Compare MUST copy the equipped Amulet's `Allocates ...` enchant (and simulate fair Quality/Catalysts where legal, while NEVER adding sockets or quality to `Mirrored` or `Corrupted` items).
- **Hard Verdict Guards (`bridge.lua:grade_delta`):**
  - `Unidentified` items MUST return **`UNIDENTIFIED`** (never simulate 0-mod base item as `DOWNGRADE`).
  - Level / Attribute / Spirit / Main-Skill / Limit-1 Unique / Unreserved-Life-0 blockers MUST return **`BLOCKED`**.
  - Boots losing substantial Movement Speed (`0% MS` vs `35% MS`) MUST NOT return `UPGRADE` regardless of Life/EHP gains.
  - Severe Worst-Max-Hit traps (`-30%` to `-40%` Worst Max Hit for modest `+4%` DPS) MUST NOT return `UPGRADE`.
  - Breaking an elemental resistance cap (`75% -> 40%`) MUST NOT return `UPGRADE`.
  - Items with unparsed build-defining Unique/Mutated mods (`unparsedModCount >= 1`) MUST NOT stamp blind red `DOWNGRADE`.

### 2.11 Campaign Quest Spirit & CustomMod Deduplication Invariant
- **Root Cause (`130` vs `100` Spirit on live Atlas Lv 69 `Cnvert`):** When a character exported from Omen (carrying `<CustomModifierBlock title="Omen Quests & Custom">` with legacy synthesized quest lines like `+30 to Spirit`, `+10% to Cold/Fire/Lightning Resistance`, `+20 to maximum Life`) is round-tripped through PoB2 Desktop (which allocates the native PoE 2 `1.0` `isQuestReward=true` tree nodes `46213` +30 Sp, `14354` +30 Sp, `55625` +40 Sp, `34570`, `17386`, `49123`, `49308`), importing that XML back into Omen fed BOTH `questRewardNodeIds` (100 Spirit) AND `pobImport.customMods` (+30 Spirit) into PoB2 -> `130` Spirit (`40` free instead of `10`), plus bogus `+10%` Ele Res and `+20` max Life. Meanwhile `estimate_available_spirit()` ignored `pobImport.questRewardNodes` and only read `checked_bonuses`.
- **Hard Invariant (`live_sync.rs` + `bridge/import.lua` + `bridge/core.lua`):**
  1. Whenever `questRewardNodeIds` is non-empty, subtract the exact multiset of stat lines already granted by those native PoE 2 `1.0` quest reward nodes (`quest_reward_node_stat_lines()` in `live_sync.rs` AND `node.sd` in `bridge/import.lua:import_pob_xml`) from imported `customMods` before feeding PoB2 — preserving all genuine non-quest custom mods (`Enemies are Intimidated`, etc.) while guaranteeing campaign Spirit/Res/Life are NEVER double-counted.
  2. When `questRewardNodeIds` is empty, merge `collect_quest_custom_mods(live)` and `pobImport.customMods` via multiset `max` on additive quest lines (preserving legitimately stacked `2x +30 to Spirit` without double-counting).
  3. `estimate_available_spirit()` MUST read authoritative `pobImport.questRewardNodes` (`46213`=+30, `14354`=+30, `55625`=+40, `7753`=+10) whenever present, falling back to `checked_bonuses` only when `questRewardNodes` is empty — NEVER summing both.
  4. `bridge/core.lua:apply_combat_config` MUST set `activeCfgSet.customModsList = {}` when `mergedCustomText == ""` so Omen never writes empty `"Omen Quests & Custom"` blocks into exported XML.
  5. **PoE 2 `1.0` Gem Data Invariants:** `Cannibalism I` = `+15 Spirit`, `Cannibalism II` = `+30 Spirit`, `Clarity II` = `+20 Spirit` (so 100-Spirit sustain is `Herald (30) + Wind Dancer (30) + Clarity II (20) + Cannibalism I (15) = 95/100 Sp`). `Gem Studded` (node `30996`) Red bonus is **Crit-Damage Immunity** (`Hits against you have no Critical Damage Bonus`), Green is `-40% Move Penalty`, Blue is `-30% Skill Cost`, and `CalcSetup.lua:2827-2831` checks `== max` so an exact `10R = 10G = 10B` Triple-Tie activates ALL THREE plus all three `Gem Enthusiast` bonuses (`+5% Life / +5% MS / +5% Mana`).

### 2.13 Compare Engine, Fair Compare & Trade 2 Reconstruction Invariants (`v8.3.0`)
- **Lua `0` is Truthy:** Never test `if bossBaseDps then` — ALWAYS check `bossBaseDps and bossBaseDps > 0.1` and clear `bossBaseEval`/`bossCalcBase` when `bossEval.dps <= 0.1` (otherwise a `0` Boss DPS dilutes Clear DPS by 35% or invents `+35%` phantom Boss DPS).
- **PoB2 `"CALCULATOR"` Mode Skips Cost Warnings:** `Calcs.lua` only populates `ManaCostWarning`/`LifeCostWarning` in `"MAIN"` mode; `compare.lua:collect_swap_warnings` MUST explicitly check `ManaCost > ManaCostPayablePool`, `LifeCost >= LifeUnreserved`, and Lich `EternalLife` (`EnergyShield > 0`), baseline-diffed against `effBaseOut`.
- **Per-Entry `requirementsTable` Attribute Blockers:** `CalcPerform.lua` overwrites `output.ReqStr/Dex/Int` with the single highest entry; Gemling `Adaptive Capability` (`gemHighestAttr`) and `Jarngreipr` (`strSatisfiesMelee`) require scanning `swapEnv.requirementsTable` vs `effBaseEnv.requirementsTable` per entry.
- **`ModRunes.lua` `levelReq = 0` & Socket-Bound Traps:** `Greater Rune of Alacrity/Leadership/Tithing/Nobility`, unlimited `Idol`s, unlimited `SoulCore`s, and `isSocketBound = true` `Aldur` runes all ship with `levelReq = 0`. Always resolve tier via `effective_rune_level_req` (Greater=30, Perfect=50, unlimited Idol=30), exclude `isSocketBound` + crafting currency (`Masterwork Rune`, `Aldur's Legacy`), and allow `(maxNat > 0 or targetSockets > 0)` for `Darkness Enthroned` (`socketedAugmentTypeOverride`).
- **Quality & Catalyst Caps in PoE 2 `1.0`:** `Item.lua:2735` applies `self.quality` ONLY to `base.weapon`/`base.armour` (NOT Wands/Spell Staves/Sceptres unless a `per N% Quality` mod exists); Catalysts apply ONLY to `Ring`/`Amulet`/`canHaveCatalyst` (NO Belts), with `50%` cap on `Breach Ring` and `20%` cap on standard jewellery (apples-to-apples `min(eqCatQ, maxCatQ)`).
- **PoB2-Native Trade 2 Reconstruction (`trade2_live.rs` & `trade.rs`):** `reconstruct_poe2_item_text_from_trade_json` outputs separator-free PoB2 text (`Implicits: N`, NO `"--------"`). Always emit `Rune: <baseType>` lines from `socketedItems` (skipping Jewels) so `Item.lua` sets `canRebuildRunes = true` (preventing double-scaled augment effects!), use a specialized-tag multiset instead of a global `seen_explicit` set so pure+hybrid identical lines survive, and keep a PoB2-native branch in `extract_raw_item_mod_lines` that strips `{...}` tags and skips `{rune}` lines.
- **Multi-Slot Self-Compare (`alreadyEquippedSlot`) & Unidentified Guards:** `is_same_equipped_item` MUST verify `quality`, `itemSocketCount`, `jewelSocketCount`, `corrupted`/`sanctified`/`doubleCorrupted`/`mirrored`, `catalyst`/`catalystQuality`, `spiritValue`, and `charmLimit` so upgraded copies aren't mislabeled `EQUIPPED`. When `alreadyEquippedSlot ~= nil` and `not reqSlot`, pin `bestEval` to `alreadyEquippedSlot` so hovering strong `Ring 1` never opens as `UPGRADE -> Ring 2`. Reject `Unidentified` items in `compare_item`, `compare_items_batch`, `analyze_craft`, `tab_gear.js`, AND `craft_lab.js`.
- **Upcoming-Level Batch Scoring (`compare_items_batch`):** In `compute_mode_gain_pct`, only apply the `-100` `BLOCKED` penalty for non-level blockers (attr/spirit/mana/main-skill/limit) so upcoming-level Shopper candidates (`levels_away > 0` within `max_req_level`) keep their real DPS/eHP gain while `is_market_fit_ok` enforces `allow_upcoming_level`.
- **Worker Cache & `state_hud.rs` Invariants:** Never cache under an empty `current_state_hash == ""` (or error result), always use `.get_lru()`, clear `latest_sheet` unconditionally on imports, fail closed on `sync_live_to_pob(&rt_bg, false)?`, and keep `lastEvaluatedItem` outside `allow_gear_overwrite` while guarding `!(existing_mirrored && stale_rev)`.

---

## Section 3: Chronological Release & Regression History (`v7.0.0` -> `v8.3.0`)

| Release | Key Changes & Bugs Fixed | Primary Files | Regression Guard / Test |
|---|---|---|---|
| **v7.0.0** | Native Rust + Tauri v2 architecture, embedded headless LuaJIT PoB2 engine, Ed25519 signed auto-updater (`omen-poe2/omen`), Craft & Currency Simulator, Waystone Danger + Stash Regex, Map-Run ROI Ledger, Guide Packs, foreground Chat Macros. | `src-tauri/src/*`, `ui/assets/app.js` | `cargo test --release --lib` |
| **v7.0.1 – v7.0.3** | Signed auto-updater live verification; fixed imported gear & runes on Paperdoll; stripped hidden campaign quest nodes from passive atlas & Target Diff; rebuilt Overview command center; fast local signed release pipeline (`tools/fast_release.ps1`). | `src-tauri/src/http_api.rs`, `tools/fast_release.ps1` | `fast_release.ps1` 3-way SHA-256 verify |
| **v7.0.4 – v7.0.6** | Universal multi-class Guide Pack Passive Tree Diff (Gold/Red/Green/Pink); fixed ascendancy passive separation & character-import wiping custom guides; HUD defaults OFF with topbar toggle & clean exit on `X`; 5,009-node shortest-path auto-fill & disconnect auto-prune; class-neutral Freeform onboarding & caster tags. | `src-tauri/src/http_api.rs`, `src-tauri/src/guide_pack.rs`, `ui/assets/app.js` | Unit tests in `guide_pack.rs`, `http_api.rs` |
| **v7.0.7 – v7.0.9** | Auto-convert `0.4`/`0.5` PoB2 imports to `1.0`; Weapon Set I/II & Str/Dex/Int attribute overrides; atomic node replacement stopping stale ghost nodes; cross-slot `#% more Spell Damage` hash separation (`stat_2886964002` Staff / `stat_586295982` Wand / `stat_3217704906` Focus) & `weightVal=0` legacy mod guards; pass-through Jewel Sockets in 5-hop tree optimizer. | `src-tauri/src/pob_engine/trade2.rs`, `src-tauri/src/pob_engine/bridge.lua` | `trade2.rs` 1.0 hash & weight=0 unit tests |
| **v7.1.0 – v7.1.3** | Conversational Smart Item Shopper (`securable` + Equippable Now defaults); prominent Update Ready banner & download progress; import fidelity replacing stale scanned gear & preserving campaign quest reward nodes + stale snapshot level warnings; universal Target Build & Guide Pack Skill/Support Gem Diff. | `src-tauri/src/pob_engine/trade2.rs`, `src-tauri/src/http_api.rs`, `ui/assets/app.js` | Shopper parser & skill diff unit tests |
| **v7.2.0 – v7.2.1** | Complete PoE 2 `1.0` multi-class de-hardcoding across all 10 classes / 27 ascendancies; `OMEN_V720_OFFHAND_MATRIX` (`Sceptre` 1H, `Bow`+`Quiver`, `Warstaff` vs `Staff`, Keystones); fixed inverted `grade_delta` trade-off guard, `BLOCKED` verdicts, strict `reservationMultiplier`-only Spirit checks, Flask/Charm active-buff compare, Mirrored Fair Compare guard, Ctrl+Alt+C range parser; idempotent `CalcSetup.lua` auto-repatch in `updater.rs`. | `src-tauri/src/pob_engine/bridge.lua`, `src-tauri/src/pob_engine/updater.rs`, `src-tauri/src/pob_engine/live_sync.rs` | `v721_calc_setup_offhand_matrix_auto_patch_and_idempotency` |
| **v7.3.0** | Full PoB2 import intelligence: minion/skill `count` (`7x Vaal Guard`, `12x Raging Spirits`), `b.spectreList`/`b.beastList` bindings + `skillMinionSkill`, imported `<Config>` + `customModsList` preservation, multi-stage Spec/SkillSet/ItemSet switching, per-slot Target Gear Blueprints, auto Target Anoints & Jewels, Str/Dex/Int Attribute-Travel Swap diffing, Build Notes drawer. | `src-tauri/src/pob.rs`, `src-tauri/src/pob_engine/bridge.lua`, `src-tauri/src/http_api.rs` | `pob.rs` Spectre/count/config unit tests |
| **v7.4.0** | Official rose-pink Keystone Omen icon across taskbar/tray/installer/header; clear 2-step `Update My Character` vs `Set as Target Build` UX; live Ex/Div priced Runes/Anoints/Uniques advisors; Unique-name & Jewel/Flask/Charm/Spirit Trade 2 Shopper up to 500 Div; League Switcher (SC/HC/SSF/Standard); 50-char Waystone/Vendor regexes; Craft Lab EV/Ex + Emotions/Bloodvials. | `src-tauri/src/*`, `ui/assets/*` | Full release test suite |
| **v8.0.0** *(verified: 33/33 corpus + 108/108 release tests)* | Custom frameless Obsidian & Gold titlebar (`decorations: false`, `data-tauri-drag-region="deep"`); real PoE 2 `1.0` gear/support art (`item_art_map.json`, 2,655 items + 629 supports) & 760 offline active skill gem icons (`skill_atlas.png`) + SSRF-allowlisted cached `/api/art/proxy`; 3-tier Passive Tree zoom-out LOD & single pulsing Guided Next-Node + fly-to camera; restrained 6-primitive astrolabe backdrop & un-vibed compact `388px` `Ctrl+D` popup + `352px` HUD overlay; exact-stat Trade 2 Price Check (`securable`, pure+hybrid summation, discrete integer min-roll breakpoints, seller-deduplicated IQR Fast/Fair/High band + confidence + 1-click Quick-List `~b/o` tags + 40-entry Price History); Fair Compare & Verdict guards (Boots MS, Worst-Max-Hit collapse, `UNIDENTIFIED`, Amulet Anoint + Catalyst + Caster Quality + re-socketable Rune parity, Weapon Set II probing, Unparsed-Mod guard, `Requirements:` multi-line normalizer); fixed `ImportTab.lua:383` empty `itemSetOrderList`, `ImportTab.lua:1702` GGG JSON `nil == nil` overwrite, `worker.rs` Lua `{}`->`[]` deserialization, `app.js`/`http_api.rs` stale-level clobber race, and `app.js` RAF loop guard. | `src-tauri/src/*`, `ui/*`, `tools/verify_corpus.mjs`, `tools/corpus/*`, `docs/ENGINEERING_LOG.md` | `node tools/verify_corpus.mjs --include-mutating` (**33/33 PASS** across 8 classes / 13 ascendancies) + `cargo test --release --lib` (**108/108 PASS**) |
| **v8.1.0** *(verified: 40/40 corpus across all 10 classes + 114/114 release tests)* | **Pillar 1 (Monolith Modularization):** Split `bridge.lua` (12.2kL -> 6 acyclic chunks in `bridge/*.lua`, max 59/200 locals), `http_api.rs` (12.8kL -> 8 modules in `http_api/*.rs`), and `app.js` (extracted 13 deferred modules in `ui/assets/modules/*.js` wired via 82 live `omenCtx` getters/setters). **Pillar 2 (30-Second Onboarding, 10-Class Starter Browser & Multi-Stage Switching):** Class-neutral 3-step First-Run Onboarding Wizard (`onboarding_wizard.js`, re-openable via Sync Center -> Quick Setup), offline 14-build PoE 2 `1.0` Starter Catalog (`src-tauri/resources/starter_builds_1_0.json`, `starter_catalog.rs`, `GET /api/starter-builds`, `POST /api/starter-builds/apply`) covering **all 10 classes** including real multi-stage 3-spec **Duelist Knight** (`Temporal Blade` + `Vaal Tower Shield`) & **Shadow Assassin** (`Midnight Dirk` + `Ridged Buckler`) builds with 1-click `Set as Target Build` vs `Load as My Character`, plus synchronized `Leveling / Maps / Endgame` Stage Switcher (`stage_switcher.js`, `rewrite_pob_code_active_sets` in `pob.rs`) across Overview, Passive Tree, Skills & Gear for both Target Build and My Character. **Pillar 3 (Smart Buy vs. Craft Advisor & Batch Waystone Scanner):** Deterministic 5-branch `Buy vs. Craft` verdict card (`compute_buy_vs_craft_verdict`, `POST /api/calc/buy-vs-craft`, `buy_vs_craft.js`) uniting Craft EV Simulator + Trade 2 market comps in both `Ctrl+D` popup and Gear Tab Craft Lab (strictly manual click for live Trade 2, 100% GGG ToS compliant); Batch Waystone & Precursor Tablet Scanner (`POST /api/waystone/batch`, `waystone.rs`, `tools_waystone.js`) scoring up to 60 maps/tablets with `SAFE / RISKY / BRICK` filter pills, per-item Craft/Regal advice, and 1-click `<=50 char` bricked-only stash regex + F10 pin. | `src-tauri/src/pob_engine/bridge/*`, `src-tauri/src/http_api/*`, `src-tauri/src/starter_catalog.rs`, `src-tauri/src/waystone.rs`, `src-tauri/src/pob.rs`, `ui/assets/modules/*`, `ui/popup.html` | `node tools/verify_corpus.mjs --include-mutating` (**40/40 PASS** across all 10/10 classes / 15 builds + Suite B/C/D) + `cargo test --release --lib` (**114/114 PASS**) |
| **v8.1.1 – v8.1.5** | Permanent `Import / Sync ▾` topbar label + direct `Import Build` Overview CTA; fixed Guide Diff boot/re-import profile sync, Weapon Set count math, and unwrapped Passive Tree `Next Point` fly pill; added PoE 2 `1.0` `modLib.parseMod` shims (Merging Skills projectile doubling, Bombard/Rain/Twin bows, Spell Mana Cost Efficiency, Surpassing Pierce, Mark Limit, Trap Cooldown Uses, Chaos per Rage, Culling vs Uniques) & silenced non-sim meta/trigger lines; added 2-column Gem Priority Queue, Live Spirit Action Callout, Gemling `10R=10G=10B` support tracker, and deduplicated campaign Spirit quest nodes against legacy customMods. | `src-tauri/src/pob_engine/bridge/*`, `src-tauri/src/pob_engine/live_sync.rs`, `ui/assets/*`, `ui/popup.html` | `campaign_spirit_dedup_exact_100_and_gem_metadata_exposed` + live PoB2 mod audit |
| **v8.2.0** *(verified: 40/40 corpus across all 10 classes + 117/117 release tests + 6-view visual QA)* | **4 Core Tab Modular Split:** Extracted `Overview` (`tab_overview.js`, 1,084L), `Passive Tree` (`tab_tree.js`, 5,020L), `Skills & Gems` (`tab_skills.js`, 3,074L), and `Gear & Trade` (`tab_gear.js`, 3,904L) out of `ui/assets/app.js` (shrinking `app.js` **71%**, from 17,561L -> 5,062L, 17 deferred modules total, 185 live `omenCtx` getters/setters, 0 missing keys/setters). **DPS Checker & Fair Compare Accuracy Fixes:** (1) Fixed phantom `Weapon 1 Swap` hijacking single-weapon compares by skipping implicit weapon-granted socket groups (`sg.source/sourceItem/sourceNode`) and mirrored Swap slots in `has_active_weapon_set` / `find_skill_for_weapon_set`; (2) fixed **Apples-to-Apples Fair Compare** in `bridge/compare.lua` — never slots `limit > 0` multi-Divine pinnacle boss runes (`Thane Myrk's`, `Saqawal's`, `Farrul's`, etc.), higher-tier runes, or unowned Soul Cores unless already on the equipped item, locks superior pre-socketed candidate runes (`Perfect` / `limit > 0` / Soul Cores) so they are never destructively downgraded, floors Soul Core `fairMaxRuneLvl`, and suppresses bogus `"Re-socket"` labels when runes are unchanged; (3) added class-agnostic `auto_detect_boss_skill_index` across `import_pob_xml`, `import_poe2_character`, and `sync_character` so secondary Boss skills (`Shockburst Shards`, `Hammer of the Gods`, `Snipe`, `Comet`, `Flameblast`, etc.) populate Boss DPS automatically; (4) exposed real PoB2 `weaponDps`/`attackRate` on `equippedSlots` for Paperdoll display and resolved `fairCompareBySlot` + exact compact rune names + Boss DPS deltas in both `Ctrl+D` popup and Gear Inspector. | `ui/assets/modules/tab_{overview,tree,skills,gear}.js`, `ui/assets/app.js`, `ui/index.html`, `ui/popup.html`, `src-tauri/src/pob_engine/bridge/{core,import,sync,compare}.lua`, `src-tauri/src/pob_engine/types.rs` | `v820_dps_checker_swap_fair_runes_and_boss_autodetect` + `cargo test --release --lib` (**117/117 PASS**) + `node tools/verify_corpus.mjs --include-mutating` (**40/40 PASS**) + 6-view headless Chrome visual QA (**0** console/page/image errors) |
| **v8.3.0** *(verified: 40/40 corpus across all 10 classes + 120/120 release tests + 6-view visual QA)* | **End-to-End Forensic Compare Stack Bug-Hunt Pass (60+ verified fixes across Lua, Rust, Gear Inspector & `Ctrl+D` Popup):** (1) **Lua Compare & Verdict Math (`bridge/{core,compare,advisors,craft}.lua`):** fixed Lua `0`-truthy `bossBaseDps` Clear DPS dilution; fixed `resolve_show_avg_combined_dps` DoT dead-zone, Impale heuristic & Minion `showAverage`; fixed 4 `modLib.parseMod` shims (Twin Bow, Culling vs Uniques, Surpassing Pierce 2x double-count, CrossbowBoltCount); added `elemental armament` + `concentrated area` to Boss detection; guarded Spirit `-100%` divide-by-zero; fixed Utility Weapon Set II hijack, Set III probing, Warstaff+Focus block, and `CharmLimit` probing; added uncastable Mana/Life/EternalLife cost blockers, per-entry `requirementsTable` (Gemling/Jarngreipr), general `Limited to: N` + `limit=1` Pinnacle Rune overcap checks, partial MoM cap, unconditional Flask/Charm notes, inactive Unique `{variant}` & `bonded` filtering, `Requirements:` multi-line normalizer, and `crossWeaponSet` baseline ordering; pinned multi-slot `alreadyEquippedSlot` (with state-field equality so upgraded copies aren't mislabeled) and Fair slot re-ranking; hardened Fair Compare (`Darkness Enthroned`, `levelReq=0` Greater/Perfect/Idol tier caps, `isSocketBound`/`Aldur`/Masterwork exclusion, `hasUninferredRuneLines` + `regressedBlock` downgrade guards, multiset `Re-socket` diff, 2H vs 1H+Offhand socket parity, deterministic Ring/Amulet Catalysts with Breach Ring 50% / normal 20% caps & no Belts, no-op Caster Quality drop, and `compare_items_batch` full parity); rejected `Unidentified` items in `analyze_craft`. (2) **Rust Compare API, Worker Cache & Trade 2 (`worker.rs`, `calc.rs`, `state_hud.rs`, `trade.rs`, `trade2.rs`, `trade2_live.rs`, `types.rs`):** guarded all 7 worker caches against empty `state_hash`, switched all 6 lookups to `.get_lru()`, cleared `latest_sheet` cleanly on imports; removed stale `cached_sheet()` shortcuts and `let _ = sync_live_to_pob(...)` error swallowing; exposed top-level `error` on `/api/calc/compare`; fixed `state_hud.rs` `lastEvaluatedItem` race guard; fixed P0 PoB2-native Trade 2 mod extraction + dual-res matching + `Rune:` header emission + pure+hybrid duplicate explicit preservation; fixed Quarterstaff/Buckler `sub_type` lookup, `1h`/`2h mace` + `quarterstaves` shopper prompts, `corrupted=false` parity, `has_mana_blocker` fit check, and Boss/BLOCKED Shopper verdicts. (3) **Frontend Gear Inspector, Craft Lab, Parser & `Ctrl+D` Popup (`tab_gear.js`, `craft_lab.js`, `item_parser.js`, `tab_skills.js`, `app.js`, `app.css`, `popup.html`):** enforced Raw-`BLOCKED` Equip guards even under Fair View; added `UNIDENTIFIED` short-circuit cards in both Compare & Craft Lab (0 Equip buttons); full `alreadyEquippedSlot` burnished-gold `EQUIPPED` state & `shouldAutoEnableFairView` parity across Tab 4 & Popup; fixed Craft Lab spinner deadlock (`craftLabCache.loading = false` on `resetCache`), `errorKey` scoping, and slot handoff; fixed `Ctrl+D` Retry Undo, post-equip slot switching, Craft Base `Fetch Market Comp`, Raw context in Fair banner, odd KPI alignment, ellipsis tooltips, ARIA drawer tablist; canonicalized `Arm 1`/`Leg 1` keys in `equipToSlot`; widened Paperdoll Weapon 1 (`395 DPS · 1.71 APS` zero truncation); fixed 8 `item_parser.js` parsing traps (`N(base)`, dual-res, `(augmented)` phantom socket, Spirit double-count, `Chance to Block:`, Normal/Magic base, reminder text, PoE 2 `1.0` Arms/Legs/Coins/Bucklers). | `src-tauri/src/pob_engine/bridge/{core,compare,advisors,craft}.lua`, `src-tauri/src/pob_engine/{worker,types,trade2,trade2_live}.rs`, `src-tauri/src/http_api/{calc,trade,state_hud,tests}.rs`, `ui/assets/modules/{tab_gear,craft_lab,item_parser,tab_skills,updaters}.js`, `ui/assets/{app.js,app.css}`, `ui/popup.html` | `v830_compare_forensic_regression_guards` + `v830_reconstruct_emits_runes_and_preserves_duplicate_explicits` + `v830_trade_mod_extract_shopper_prompts_and_fit_guards` + `cargo test --release --lib` (**120/120 PASS**) + `node tools/verify_corpus.mjs --include-mutating` (**40/40 PASS**) + 6-view Chrome visual QA incl. populated `Ctrl+D` Popup (**0** console/page/image errors) |

---

## Section 4: Reusable Developer & QA Playbook

### 4.1 Asset & Atlas Regeneration
```powershell
# Rebuild offline PoE 2 1.0 skill/gem icon sprite sheet (ui/assets/skill_atlas.png + skill_atlas.json)
node tools\build_skill_atlas.mjs

# Rebuild compact PoE 2 1.0 base/unique/support art map (ui/assets/item_art_map.json)
node tools\build_item_art_map.mjs
```

### 4.2 Syntax & Rust Release Test Gates (NEVER Run Debug `cargo test`!)
```powershell
# 1. JavaScript syntax checks (app.js + all 17 ui/assets/modules/*.js + harness)
node --check ui\assets\app.js
Get-ChildItem ui\assets\modules\*.js | ForEach-Object { node --check $_.FullName }
node --check tools\verify_corpus.mjs

# 2. Rust unit & integration tests strictly in --release mode (preserves disk space!)
Set-Location src-tauri
cargo test --release --lib -- --test-threads=1
```

### 4.3 Multi-Class PoE 2 `1.0` Corpus Verification Harness
Ensure Omen is running locally (`http://127.0.0.1:8765`, `pobReady: true`):
```powershell
# Safe non-destructive verification (target inspection + live compare + offline price-check queries)
node tools\verify_corpus.mjs

# Full release-gate verification (all 15 builds across ALL 10 PoE 2 1.0 classes w/ real DPS & Minions + GGG Character JSON
# + calibrated Lv 78 Suite B baseline for all 12 adversarial compare traps + all 8 Suite C price-check cases
# + all 5 Suite D v8.1.0 starter/multi-stage/batch-waystone/buy-vs-craft checks = 40 cases total;
# automatically snapshots and restores live user state cleanly in `finally`!)
node tools\verify_corpus.mjs --include-mutating

# Run an individual suite or emit machine-readable JSON
node tools\verify_corpus.mjs --suite price-check --verbose
node tools\verify_corpus.mjs --suite compare --include-mutating --json
```
Exit code is `0` ONLY when **0 cases fail**; exits non-zero on ANY failure so it gates every release cleanly.

### 4.4 Headless Visual UI Verification (Before Shipping Visual Changes)
- Capture real rendered screenshots of the live local UI (`http://127.0.0.1:8765` or Tauri WebView) across all 4 tabs (`Overview`, `Passive Tree`, `Skills & Gems`, `Gear & Trade`), the Tools Slide-Over Drawer, and `Ctrl+D` popup at both `1440x900` and half-screen `820x900` Windows Snap widths.
- Confirm: zero horizontal overflow, zero broken images, zero console errors, zero emojis, crisp Obsidian & Burnished Gold typography, and working `data-tauri-drag-region="deep"` titlebar drag.

### 4.5 ~60-Second Ed25519-Signed Fast Release Pipeline
1. Bump `"version"` in **both** `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`.
2. Run all Section 4.2 & 4.3 checks (`node --check`, `cargo test --release --lib -- --test-threads=1`, `node tools\verify_corpus.mjs --include-mutating`).
3. Execute the local signed fast-ship script:
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File tools\fast_release.ps1 -Notes "Concise release summary"
   ```
   This compiles incrementally, builds and Ed25519-signs `Omen_<ver>_x64-setup.exe` + `.sig`, deploys to local portable targets with **3-way SHA-256 verification**, generates `latest.json` + `SHA256SUMS.txt` + Portable ZIP, updates `docs/index.html` + `docs/app.js` + `README.md`, pushes `main` + tag `v<ver>`, and publishes to `omen-poe2/omen` GitHub Releases via `gh`.
4. Note: In PowerShell 5.1, invoke `npx` via `cmd /c "npx ..."` to avoid `npx.ps1` execution policy blocks.
