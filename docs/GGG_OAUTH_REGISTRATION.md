# GGG Official OAuth 2.1 Registration Guide — Omen (Path of Exile 2 Companion & Overlay)

**Omen** (`omen-poe2` v8.7.0+) implements Grinding Gear Games' official **OAuth 2.1 Public Client** flow (`Authorization Code + PKCE S256`, RFC 7636) to let players import their own Path of Exile 2 character gear, skill gems, and passive tree on demand from `https://api.pathofexile.com/character/poe2`.

> **GGG Terms of Service & Developer Policy Compliance**
> - Omen **never** hardcodes or spoofs another application's `client_id` (explicitly blocks `"pob"` in `src-tauri/src/oauth.rs`).
> - Omen performs **zero** game memory reading, **zero** DLL injection, **zero** background screen scraping/OCR, **zero** `POESESSID` cookie usage, and **zero** gameplay automation.
> - All character sync paths are strictly read-only and user-initiated (`Client.txt`, manual `Ctrl+C` clipboard items, local Path of Building 2 `.xml` exports, and official documented GGG APIs).
> - Required disclaimer displayed across the app, README, and landing page: *"This product isn't affiliated with or endorsed by Grinding Gear Games in any way."*

---

## How GGG API Registration Works

Grinding Gear Games does not offer a self-service portal for creating new OAuth applications. Registration is handled manually by the GGG API team via **`oauth@grindinggear.com`** (separate from `support@grindinggear.com`).

### Key GGG Developer Documentation Rules Verified
1. **Check Registration Status First:** Check `https://www.pathofexile.com/developer/docs/index` before sending — GGG periodically pauses or throttles new OAuth application reviews around major league/patch launches and filters out vague or generic submissions. Keep the request concise, technically accurate, and backed by the public source code in `https://github.com/omen-poe2/omen`.
2. **Client Type — Public Client (Native Desktop):**
   - Matches Path of Building 2's own desktop architecture (no backend server, no embedded `client_secret`, zero third-party token relay).
   - **Grant Type:** Authorization Code with mandatory **PKCE (`S256`)** only.
   - **Redirect URI:** Local loopback URI (`http://127.0.0.1:49085/oauth/callback`; optional fallback ports `49086`, `49087` if GGG allows multiple loopback URIs, otherwise fixed to `49085`).
   - **Scopes Allowed:** User-delegated `account:*` scopes only (`service:*` scopes are restricted to Confidential Clients). Omen requests only the minimum read-only scopes needed: **`account:profile account:characters`**.
   - **Token Lifetimes (Public Clients):** Access tokens expire after **10 hours**; refresh tokens expire after **7 days** (Omen handles automatic refresh via `POST https://www.pathofexile.com/oauth/token` with `grant_type=refresh_token`).
   - **Rate Limits & Consent Notice:** Public clients share GGG's public-client rate-limit pool and show GGG's standard unverifiable-public-client notice on the consent screen.
3. **Mandatory Headers & Disclaimer:**
   - **User-Agent:** `OAuth <client_id>/<version> (contact: <email-or-url>)` — Omen reads `OMEN_GGG_OAUTH_CONTACT` at compile time or runtime (defaulting to `https://github.com/omen-poe2/omen`).
   - **Rate-Limit Compliance:** Omen parses `Retry-After`, `X-Rate-Limit-Policy`, `X-Rate-Limit-{Account,Ip,Client}`, and `*-State` headers, honors cooldown windows, and never background-polls the API.
   - **Non-Affiliation Disclaimer:** *"This product isn't affiliated with or endorsed by Grinding Gear Games in any way."*

---

## Registration Parameters Summary

| Field | Value |
| --- | --- |
| **Application Name** | Omen (Path of Exile 2 Companion & Overlay) |
| **Package / Client Slug** | `omen-poe2` |
| **Current Release** | `8.7.0` (MIT Open Source — Windows x64, Rust + Tauri v2) |
| **Homepage / Source URL** | `https://github.com/omen-poe2/omen` &middot; `https://omen-poe2.github.io/omen/` |
| **Client Type** | Public Client (Native Windows Desktop Application) |
| **OAuth Flow** | Authorization Code Grant with PKCE (`code_challenge_method=S256`, RFC 7636) |
| **Client Secret** | None (Public PKCE client — no embedded secret) |
| **Requested Scopes** | `account:profile account:characters` (read-only) |
| **Primary Redirect URI** | `http://127.0.0.1:49085/oauth/callback` |
| **Optional Fallback Loopback Ports** | `http://127.0.0.1:49086/oauth/callback`, `http://127.0.0.1:49087/oauth/callback` |
| **PoE 2 API Endpoints Used** | `GET https://api.pathofexile.com/character/poe2`, `GET https://api.pathofexile.com/character/poe2/<name>` |
| **Token Storage (At Rest)** | Windows DPAPI (`CryptProtectData`, `CRYPTPROTECT_UI_FORBIDDEN` + app entropy) in `%APPDATA%\Omen\oauth_token.bin`; never leaves the user's machine |
| **User-Agent Header** | `OAuth <client_id>/8.7.0 (contact: <YOUR_CONTACT_EMAIL>)` |
| **Rate-Limit Handling** | Strictly user-triggered on-demand sync (zero background polling); honors `Retry-After` and `X-Rate-Limit-*` / `*-State` headers |
| **Monetization** | None — 100% free, MIT open source, zero telemetry, zero ads |

---

## Pre-Submission Checklist

Before emailing `oauth@grindinggear.com`:

- [ ] Check `https://www.pathofexile.com/developer/docs/index` to confirm GGG is currently processing new applications.
- [ ] Replace `<YOUR_NAME>`, `<YOUR_POE_ACCOUNT#1234>`, and `<YOUR_CONTACT_EMAIL>` in the draft below (use the PoE account with its 4-digit discriminator that should own the OAuth client).
- [ ] Confirm `https://github.com/omen-poe2/omen` and `https://omen-poe2.github.io/omen/` are live and reflect the current release (`v8.7.0`).
- [ ] Double-check that only `account:profile` and `account:characters` are requested (no `account:stashes`, `account:trade`, or `service:*` scopes).

---

## Ready-to-Send Email Draft

**To:** `oauth@grindinggear.com`  
**Subject:** OAuth 2.1 Public Client Registration — Omen (Path of Exile 2 Desktop Companion)

```text
Hi GGG API team,

I'm requesting a Public OAuth 2.1 client_id for Omen, a free, MIT-licensed Windows desktop companion for Path of Exile 2 that embeds Path of Building 2 locally for character calculations.

- Account Name: <YOUR_POE_ACCOUNT#1234>
- Contact Email: <YOUR_CONTACT_EMAIL>
- Application Name: Omen (Path of Exile 2 Companion)
- Homepage / Source: https://github.com/omen-poe2/omen (Landing page: https://omen-poe2.github.io/omen/)
- Client Type: Public Client (native Windows desktop app, Rust + Tauri v2, no backend server)
- Grant Type: Authorization Code with PKCE (S256)
- Scopes: account:profile account:characters
- Redirect URI: http://127.0.0.1:49085/oauth/callback
  (If multiple loopback URIs are supported, optional fallbacks:
   http://127.0.0.1:49086/oauth/callback and http://127.0.0.1:49087/oauth/callback;
   otherwise single fixed port 49085 is fine.)

Usage and compliance details:
- Scope justification:
  - account:profile — reads the authenticated account username/sub returned on token exchange to display which PoE account is connected in Omen's Sync Center.
  - account:characters — strictly user-triggered character import: when a user clicks "Connect Path of Exile" and selects one of their own PoE 2 characters, Omen fetches their roster and selected character JSON via:
      GET https://api.pathofexile.com/character/poe2
      GET https://api.pathofexile.com/character/poe2/<name>
    and passes it into the local embedded PoB2 calculation engine. There is no automated or background polling.
- User-Agent format:
    OAuth <client_id>/8.7.0 (contact: <YOUR_CONTACT_EMAIL>)
  (All public Trade 2 catalog/search requests also send an identifiable User-Agent with our repository contact URL.)
- Rate limits: Omen parses Retry-After and X-Rate-Limit-* / *-State headers and respects backoff windows (implemented in src-tauri/src/oauth.rs).
- Token security: Access (10h) and refresh (7d) tokens are encrypted locally at rest with Windows DPAPI (CryptProtectData) and are never sent to any external server.
- No commercial revenue, no ads, no telemetry, no POESESSID usage, no client_id spoofing, no memory reading, and no gameplay automation. The required non-affiliation disclaimer is displayed on our GitHub README, website, and inside the app.

Please let me know if you need any changes to the redirect URI or implementation before approval.

Thanks,
<YOUR_NAME>
```

---

## Post-Approval Setup in Omen

Once GGG approves the application and issues your official `client_id`:

1. **Test Immediately Locally (Zero Rebuild Needed):**
   - Open **Omen** &rarr; **Import / Sync** &rarr; **Official GGG OAuth**, enter your issued `client_id`, and save (stored in `%APPDATA%\Omen\arc_companion_config.json`).
   - Click **Connect Path of Exile** &rarr; authorize in browser &rarr; callback returns to `http://127.0.0.1:49085/oauth/callback` &rarr; encrypted token saves to `%APPDATA%\Omen\oauth_token.bin` &rarr; test live PoE 2 character import!
2. **Bake Into Signed Releases for All Users:**
   - Set **`OMEN_GGG_OAUTH_CLIENT_ID=<issued-client-id>`** and **`OMEN_GGG_OAUTH_CONTACT=<contact-email>`** in your local release environment (and GitHub Actions Secrets) before running `tools/fast_release.ps1` so every user gets zero-config 1-click Official GGG OAuth character sync automatically.
3. **Revoking / Signing Out:**
   - Click **Disconnect / Sign Out** inside Omen to zero-overwrite and remove `%APPDATA%\Omen\oauth_token.bin`, or revoke access anytime at `https://www.pathofexile.com/my-account/applications`.
