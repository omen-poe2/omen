# GGG Official OAuth 2.1 Registration Guide — Omen (Path of Exile 2 Companion & Overlay)

**Omen** (`omen-poe2` v7.0.0) supports official Grinding Gear Games (GGG) OAuth 2.1 authentication (`PKCE S256` public desktop client) to import Path of Exile 2 character gear, gems, and passive trees directly from `https://api.pathofexile.com/character/poe2`.

> **GGG Terms of Service Compliance Guarantee**
> - Omen **never** hardcodes or spoofs another application's `client_id` (including `pob`).
> - Omen performs **zero** game memory reading, **zero** screen scraping / OCR, **zero** `POESESSID` cookie usage, **zero** packet sniffing, and **zero** gameplay automation.
> - All character sync features are strictly read-only (`Client.txt`, manual `Ctrl+C` clipboard items, local Path of Building 2 `.xml` exports, and official documented GGG APIs).

---

## Registration Parameters Summary

| Field | Value |
| --- | --- |
| **Application Name** | Omen (Path of Exile 2 Companion & Overlay) |
| **Package / Client Slug** | `omen-poe2` |
| **Version** | `7.0.0` |
| **Client Type** | Public Native Desktop Client (Windows / Tauri + Rust) |
| **OAuth Flow** | Authorization Code Grant with PKCE (`code_challenge_method=S256`, RFC 7636) |
| **Client Secret** | None (Public PKCE client — no embedded secret) |
| **Requested Scopes** | `account:profile account:characters` (read-only) |
| **Primary Redirect URI** | `http://127.0.0.1:49085/oauth/callback` |
| **Optional Fallback Redirect URIs** | `http://127.0.0.1:49086/oauth/callback`, `http://127.0.0.1:49087/oauth/callback` |
| **Token Storage (At Rest)** | Windows DPAPI (`CryptProtectData` with `CRYPTPROTECT_UI_FORBIDDEN` + app entropy) in `%APPDATA%\Omen\oauth_token.bin` (auto-migrates non-destructively from legacy `%APPDATA%\ARC_Overdrive\oauth_token.bin` for upgrading users) |
| **User-Agent Header** | `OAuth <client_id>/7.0.0 (contact: omen-poe2)` |
| **API Endpoints Used** | `GET https://api.pathofexile.com/character/poe2`, `GET https://api.pathofexile.com/character/poe2/<name>` |
| **Rate-Limit Handling** | Strictly honors `Retry-After` and `X-Rate-Limit-*` / `X-Rate-Limit-*-State` headers; manual on-demand sync only (never background-polled) |

---

## Pre-Submission Checklist

Before emailing `oauth@grindinggear.com`, verify:

- [ ] Replace `<YOUR_NAME>`, `<YOUR_POE_ACCOUNT#1234>`, and `<YOUR_CONTACT_EMAIL>` in the template below.
- [ ] Confirm your Path of Exile account name (`Name#1234`) that will own the OAuth client registration.
- [ ] Confirm you are only requesting `account:profile` and `account:characters` (do not request unused write or trade scopes).
- [ ] Confirm whether GGG wants one fixed loopback URI (`http://127.0.0.1:49085/oauth/callback`) or allows the fallback loopback ports (`49086`, `49087`). Omen defaults to `49085` first.

---

## Ready-to-Send Email Template

**To:** `oauth@grindinggear.com`  
**Subject:** OAuth Application Registration Request — Omen (Path of Exile 2 Companion & Overlay)

```text
Hello Grinding Gear Games API Team,

I would like to request registration of a Public OAuth 2.1 desktop client for
"Omen" (omen-poe2 v7.0.0), a free, read-only Path of Exile 2 companion, overlay,
and embedded Path of Building 2 calculator for Windows.

Application Details:
- Application Name: Omen (Path of Exile 2 Companion & Overlay)
- Owner PoE Account: <YOUR_POE_ACCOUNT#1234>
- Contact Email: <YOUR_CONTACT_EMAIL>
- Project / Homepage URL: https://github.com/poggywoggy123/omen (Site: https://poggywoggy123.github.io/omen/)
- Client Type: Public Native Desktop Application (Windows / Rust + Tauri)
- Authorization Flow: Authorization Code with PKCE (RFC 7636, S256)
- Requested Scopes: account:profile account:characters
- Redirect URI: http://127.0.0.1:49085/oauth/callback
  (Optional fallback ports if permitted: http://127.0.0.1:49086/oauth/callback,
   http://127.0.0.1:49087/oauth/callback)

How the Application Uses the API:
- Users explicitly click "Connect Path of Exile" and then select a character
  on demand to import their equipped items, skill gems, and passive tree into
  the local embedded Path of Building 2 calculation engine.
- Calls are strictly user-triggered (no automated background polling of the
  GGG API) and strictly limited to:
    GET https://api.pathofexile.com/character/poe2
    GET https://api.pathofexile.com/character/poe2/<character>
- Every request sends a compliant User-Agent header:
    OAuth <client_id>/7.0.0 (contact: <YOUR_CONTACT_EMAIL>)
- All responses honor Retry-After and X-Rate-Limit-* headers.
- Access and refresh tokens are encrypted at rest on the user's machine using
  Windows DPAPI (CryptProtectData) in %APPDATA%\Omen\oauth_token.bin and are
  never transmitted to any third-party server.
- The application is 100% ToS-compliant: it performs no memory reading, no
  screen scraping/OCR, no POESESSID cookie usage, no client modification, and
  no gameplay automation.

Thank you for your time and for supporting the Path of Exile 2 community!

Best regards,
<YOUR_NAME>
```

---

## Post-Approval Setup in Omen

Once GGG approves your registration and issues your official `client_id`:

1. **Runtime Configuration (Users / Testers):**
   - Open **Omen** -> **Sync Center** -> **Official GGG OAuth**, enter your issued `client_id`, and save (stored in `%APPDATA%\Omen\arc_companion_config.json`).
   - Click **Connect Path of Exile** -> authorize in your browser -> browser redirects cleanly to `http://127.0.0.1:49085/oauth/callback` -> encrypted token is saved to `%APPDATA%\Omen\oauth_token.bin`.
2. **Release Build Configuration (Maintainers):**
   - Set environment variable `OMEN_GGG_OAUTH_CLIENT_ID=<your-issued-client-id>` when building release binaries (`cargo tauri build`) so end users have zero manual Client ID setup. (Legacy `ARC_GGG_OAUTH_CLIENT_ID` is also still honored for backwards compatibility.)
3. **Revoking / Signing Out:**
   - Click **Disconnect / Sign Out** inside **Omen** to zero-overwrite and delete `%APPDATA%\Omen\oauth_token.bin`, or revoke access anytime from `https://www.pathofexile.com/my-account/applications`.
