# Omen (`omen-poe2`) — 5-Minute Release, Auto-Updater & Public Launch Playbook

This maintainer playbook walks you from your local `omen-poe2` v7.0.0 workspace to a **public GitHub release** with automated Windows NSIS/MSI installers, a self-contained Portable ZIP, `SHA256SUMS.txt` integrity verification, **Ed25519-signed 1-click self-updates (`tauri-plugin-updater`)**, and expedited **official GGG OAuth 2.1 approval**.

---

## Step 1 — Public GitHub Repository (`poggywoggy123/omen`) & Push Code

1. Verify `.gitignore` keeps large build caches and upstream clones out of Git (already configured):
   - Ignored: `src-tauri/target/`, `dist/`, `pob2-runtime/upstream/`, `*.log`, `*.bak*`
   - Committed (recommended for fast, reproducible CI builds): `pob2-runtime/bundle/`, `pob2-runtime/craft_weights.json`, `pob2-runtime/trade2_stats.json`, `pob2-runtime/trade2_items.json` *(if omitted, `.github/workflows/release.yml` automatically runs `tools/sync_pob2_runtime.py` as a fallback).*

2. Create the public repository on GitHub (via **GitHub CLI** or at `https://github.com/new` with repo name **`omen-poe2`**, **Public**, no pre-generated README/license):

   ```powershell
   # From repository root (C:\Users\KyleD\.gemini\antigravity\scratch\arc-overdrive-app)
   git status
   git add .
   git commit -m "Release Omen v7.0.0 — Path of Exile 2 Companion & Overlay"

   # Option A: Using GitHub CLI (recommended)
   gh repo create omen-poe2 --public --source=. --remote=origin --push

   # Option B: Manual remote
   git branch -M main
   git remote add origin https://github.com/poggywoggy123/omen.git
   git push -u origin main
   ```

3. *(Optional)* Add GitHub repository topics under **About -> Settings** for discoverability:
   `path-of-exile-2`, `poe2`, `path-of-building`, `poe2-overlay`, `poe2-price-check`, `tauri`, `rust`

---

## Step 2 — Generate Ed25519 Signing Keys & Add GitHub Secrets

Tauri v2 verifies every auto-update cryptographically using an **Ed25519** keypair (`minisign` format) so users can never be served a tampered update binary.

1. Generate your signing keypair **outside** the repository (never commit the private key!):

   ```powershell
   # Fast (no Rust CLI compile needed if Node.js is installed):
   npx --yes @tauri-apps/cli@2 signer generate -w "$HOME\.tauri\omen-poe2.key"

   # Or via Cargo Tauri CLI:
   cargo tauri signer generate -w "$HOME\.tauri\omen-poe2.key"
   ```

   Enter a strong password when prompted (or leave blank if you prefer a passwordless key). Two files are created:
   - `$HOME\.tauri\omen-poe2.key` — **PRIVATE KEY** (keep secret, back up in a password manager!)
   - `$HOME\.tauri\omen-poe2.key.pub` — **PUBLIC KEY** (safe to embed in `src-tauri/tauri.conf.json`)

   > **Important:** Back up `omen-poe2.key` and its password safely. If you lose the private key, existing installed copies of Omen will reject future signed updates because signatures will no longer match the embedded public key.

2. Add the repository secrets in GitHub:
   Open **`https://github.com/poggywoggy123/omen/settings/secrets/actions`** -> **New repository secret**:

   | Secret Name | Value | Required? |
   | :--- | :--- | :--- |
   | **`TAURI_SIGNING_PRIVATE_KEY`** | Full contents of `$HOME\.tauri\omen-poe2.key` *(copy the raw text, not the file path)* | Required for signed `latest.json` auto-updates |
   | **`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`** | Password you chose during `signer generate` *(leave unset if passwordless)* | Required only if key has a password |
   | **`OMEN_GGG_OAUTH_CLIENT_ID`** | Official `client_id` issued by Grinding Gear Games *(see Step 5)* | Optional — add once GGG approves registration |

   To print the exact secret and public key values cleanly in PowerShell:

   ```powershell
   Get-Content "$HOME\.tauri\omen-poe2.key" -Raw
   Get-Content "$HOME\.tauri\omen-poe2.key.pub" -Raw
   ```

---

## Step 3 — Enable `tauri-plugin-updater` in `Cargo.toml` & `tauri.conf.json`

> Note: `.github/workflows/release.yml` automatically detects whether `TAURI_SIGNING_PRIVATE_KEY` and `plugins.updater` are configured. You can ship an initial unsigned release immediately, or enable 1-click self-updates right now with the exact snippets below.

### 3A. Add the plugin to `src-tauri/Cargo.toml`

Add `tauri-plugin-updater` under `[dependencies]` (and optionally `tauri-plugin-process` if you want 1-click relaunch after update):

```toml
[dependencies]
tauri-plugin-updater = "2"
tauri-plugin-process = "2"
```

### 3B. Register the plugin in `src-tauri/src/lib.rs`

Chain `.plugin(...)` onto `tauri::Builder::default()`:

```rust
tauri::Builder::default()
    .plugin(tauri_plugin_updater::Builder::new().build())
    .plugin(tauri_plugin_process::init())
```

### 3C. Configure `src-tauri/tauri.conf.json`

Replace `<USER>` with your GitHub username and `<PASTE_CONTENTS_OF_omen-poe2.key.pub>` with the raw string from `$HOME\.tauri\omen-poe2.key.pub` (must be the raw key string, **not** a file path):

```json
{
  "bundle": {
    "active": true,
    "createUpdaterArtifacts": true,
    "targets": ["nsis", "msi"],
    "icon": [
      "icons/32x32.png",
      "icons/128x128.png",
      "icons/icon.ico"
    ],
    "resources": [
      "resources/*",
      "resources/guides/*"
    ],
    "windows": {
      "webviewInstallMode": {
        "type": "downloadBootstrapper"
      },
      "nsis": {
        "installMode": "currentUser"
      }
    }
  },
  "plugins": {
    "updater": {
      "endpoints": [
        "https://github.com/poggywoggy123/omen/releases/latest/download/latest.json"
      ],
      "pubkey": "<PASTE_CONTENTS_OF_omen-poe2.key.pub>",
      "windows": {
        "installMode": "passive"
      }
    }
  }
}
```

> **Tip for NSIS/MSI offline PoB2 runtime:** The Portable ZIP already bundles `pob2-runtime/` next to `Omen_PoE2.exe`. If you also want the NSIS/MSI installer to ship the offline PoB2 runtime pre-installed inside the installation directory (rather than downloading via the in-app PoB2 Updater on first launch), you can map `../pob2-runtime/bundle/**/*`, `../pob2-runtime/craft_weights.json`, and `../pob2-runtime/trade2_*.json` under `bundle.resources` in `src-tauri/tauri.conf.json` (which Omen automatically discovers at `exe_dir/pob2-runtime/bundle` or `exe_dir/resources/pob2-runtime/bundle`).

Commit and push these updater changes to `main` before tagging your signed release:

```powershell
git add src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/tauri.conf.json src-tauri/src/lib.rs
git commit -m "Enable signed Tauri v2 auto-updater (Ed25519)"
git push origin main
```

---

## Step 4 — Tag & Ship a Release (`v7.0.0`)

1. Confirm the version number matches in **both** files:
   - `src-tauri/Cargo.toml` -> `version = "7.0.0"`
   - `src-tauri/tauri.conf.json` -> `"version": "7.0.0"`

2. Create and push the Git tag:

   ```powershell
   git tag v7.0.0
   git push origin v7.0.0
   ```

   *(Prefer a draft dry-run first? Open GitHub -> **Actions** -> **Release Omen (Windows Installer + Portable ZIP)** -> **Run workflow**, leave **Publish GitHub Release as a draft** checked, and click **Run workflow**.)*

3. **What `.github/workflows/release.yml` builds & publishes automatically (~6–10 minutes on `windows-latest`):**
   - Verifies `pob2-runtime/bundle` and Trade 2 schemas (or runs `tools/sync_pob2_runtime.py` if absent).
   - Compiles the Rust + Tauri v2 Windows x64 binary (baking in `OMEN_GGG_OAUTH_CLIENT_ID` if set in secrets).
   - Builds and uploads to **GitHub Releases (`v7.0.0`)**:
     - **`Omen_7.0.0_x64-setup.exe`** — NSIS Windows Installer (current-user install, no admin UAC required)
     - **`Omen_7.0.0_x64_en-US.msi`** — Windows MSI Installer
     - **`Omen_PoE2_v7.0.0_Portable_Windows_x64.zip`** — Clean zero-install Portable ZIP containing `Omen_PoE2.exe`, `pob2-runtime/bundle`, `pob2-runtime/craft_weights.json`, `pob2-runtime/trade2_*.json`, and `README.md`
     - **`SHA256SUMS.txt`** — Lowercase SHA-256 checksums for every installer and the Portable ZIP
     - **`latest.json` + `.sig` files** *(auto-generated whenever `TAURI_SIGNING_PRIVATE_KEY` and `plugins.updater` are configured)*

4. **Quick Post-Release Smoke Check (60 seconds):**
   - Open `https://github.com/poggywoggy123/omen/releases/latest` and confirm all assets appear.
   - If signed updates are enabled, open `https://github.com/poggywoggy123/omen/releases/latest/download/latest.json` in a browser and confirm it returns HTTP `200` with valid JSON (`version`, `platforms.windows-x86_64.signature`, and `url`).
   - Download `Omen_PoE2_v7.0.0_Portable_Windows_x64.zip`, verify its hash against `SHA256SUMS.txt` (`Get-FileHash ... -Algorithm SHA256`), extract to a clean temp folder, and launch `Omen_PoE2.exe`.

---

## Step 5 — Submit Your Public Repo URL to GGG for Official OAuth Approval

Publishing the public GitHub repository **first** significantly speeds up Grinding Gear Games' OAuth review because their API team can immediately inspect Omen's read-only PKCE implementation, verify zero `POESESSID` usage, and confirm 100% ToS compliance directly in source code.

1. Open [docs/GGG_OAUTH_REGISTRATION.md](GGG_OAUTH_REGISTRATION.md).
2. Copy the ready-to-send email template and fill in:
   - `<YOUR_NAME>`
   - `<YOUR_POE_ACCOUNT#1234>`
   - `<YOUR_CONTACT_EMAIL>`
   - Homepage / Repository -> `https://github.com/poggywoggy123/omen` (`https://poggywoggy123.github.io/omen/`)
3. Email **`oauth@grindinggear.com`**.
4. Once GGG approves your application and issues your official `client_id`:
   - Add **`OMEN_GGG_OAUTH_CLIENT_ID`** to **GitHub -> Settings -> Secrets and variables -> Actions**.
   - Bump the version in `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` (for example, `7.0.1`), commit, and push the new tag (`git tag v7.0.1 && git push origin v7.0.1`).
   - Every user on `v7.0.0` receives a signed 1-click update, and new installs get **zero-config Official GGG OAuth 2.1 character sync** automatically!
