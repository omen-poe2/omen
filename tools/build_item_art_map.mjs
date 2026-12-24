// Omen v8.0.0 — Official PoE 2 1.0 Gear Base Types, Uniques & Support Gems Art Map Builder
// Builds ui/assets/item_art_map.json mapping lowercased item/gem names -> compact relative cdn.poe2db.tw paths
// (prefix "https://cdn.poe2db.tw/image/" stored once at root to keep JSON <150 KiB!).
// Run: node tools/build_item_art_map.mjs

import fs from "fs";
import path from "path";
import https from "https";

const repoRoot = path.resolve(import.meta.dirname, "..");
const outPath = path.join(repoRoot, "ui", "assets", "item_art_map.json");
const CDN_PREFIX = "https://cdn.poe2db.tw/image/";

function fetchPage(slug) {
  const url = `https://poe2db.tw/us/${slug}`;
  return new Promise((resolve) => {
    const req = https.get(url, { headers: { "User-Agent": "OmenPoE2ArtBuilder/8.0" } }, (res) => {
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
        res.resume();
        const next = res.headers.location.replace(/^https?:\/\/poe2db\.tw\/us\//i, "").replace(/^\/us\//i, "");
        return fetchPage(next).then(resolve);
      }
      let data = "";
      res.on("data", (c) => (data += c));
      res.on("end", () => resolve({ slug, status: res.statusCode, data }));
    });
    req.on("error", () => resolve({ slug, status: 0, data: "" }));
    req.setTimeout(15000, () => {
      req.destroy();
      resolve({ slug, status: 0, data: "" });
    });
  });
}

const PAGES = [
  // Support & Active Gems
  "Support_Gems",
  "Lineage_Supports",
  "Skill_Gems",
  "Spirit_Gems",
  // Weapons
  "Crossbows",
  "Bows",
  "Wands",
  "Staves",
  "Sceptres",
  "Quarterstaves",
  "Spears",
  "One_Hand_Maces",
  "Two_Hand_Maces",
  "One_Hand_Swords",
  "Two_Hand_Swords",
  "One_Hand_Axes",
  "Two_Hand_Axes",
  "Daggers",
  "Claws",
  "Flails",
  "Talismans",
  "Traps",
  // Offhands & Armour
  "Quivers",
  "Foci",
  "Shields",
  "Tower_Shields",
  "Crest_Shields",
  "Targes",
  "Bucklers",
  "Helmets",
  "Body_Armours",
  "Gloves",
  "Boots",
  // Jewellery, Flasks, Charms, Jewels
  "Amulets",
  "Rings",
  "Belts",
  "Life_Flasks",
  "Mana_Flasks",
  "Charms",
  "Jewels",
  // Uniques, Socketables & Endgame
  "Unique_item",
  "Runes",
  "Soul_Core",
  "Idol",
  "Waystones",
  "Tablets",
  "Liquid_Emotions",
  "Omens",
  "Essence",
  "Catalysts",
  "Stackable_Currency",
  "Conquerors_of_Wraeclast",
];

const artMap = {};
const supportMap = {};

function decodeHtml(s) {
  return String(s || "")
    .replace(/&amp;/g, "&")
    .replace(/&#0?39;|&apos;/g, "'")
    .replace(/&quot;/g, '"')
    .trim();
}

function extractPairs(html, isSupportPage) {
  let count = 0;
  // Pattern 1: <img ... src="https://cdn.poe2db.tw/image/..." /></a></div><div ...><a ...>Name</a>
  const re1 = /(?:data-src|src)="(https:\/\/cdn\.poe2db\.tw\/image\/[^"]+\.(?:webp|png))"[^>]*><\/a><\/div>\s*<div[^>]*>\s*<a[^>]*>([^<]{2,80})<\/a>/gi;
  let m;
  while ((m = re1.exec(html)) !== null) {
    const rel = m[1].slice(CDN_PREFIX.length);
    const name = decodeHtml(m[2]);
    if (!name || name.length > 72) continue;
    const key = name.toLowerCase();
    if (isSupportPage && /support|lineage/i.test(rel)) {
      if (!supportMap[key]) { supportMap[key] = rel; count++; }
    } else if (/^Art\/2DItems\//i.test(rel) || /^art\/2ditems\//i.test(rel)) {
      if (!artMap[key]) { artMap[key] = rel; count++; }
    } else if (isSupportPage && /^art\/2dart\/skillicons\/support/i.test(rel)) {
      if (!supportMap[key]) { supportMap[key] = rel; count++; }
    }
  }
  // Pattern 2 (support / unique tables where img and anchor are slightly further apart inside the same row)
  const re2 = /(?:data-src|src)="(https:\/\/cdn\.poe2db\.tw\/image\/(?:Art\/2DItems|art\/2ditems|art\/2dart\/skillicons\/support)[^"]+\.(?:webp|png))"[\s\S]{0,240}?<a[^>]*class="[^"]*(?:whiteitem|uniqueitem|gemitem|currency|gem_)[^"]*"[^>]*>([^<]{2,80})<\/a>/gi;
  while ((m = re2.exec(html)) !== null) {
    const rel = m[1].slice(CDN_PREFIX.length);
    const name = decodeHtml(m[2]);
    if (!name || name.length > 72) continue;
    const key = name.toLowerCase();
    if (isSupportPage || /support/i.test(rel)) {
      if (!supportMap[key]) { supportMap[key] = rel; count++; }
    } else {
      if (!artMap[key]) { artMap[key] = rel; count++; }
    }
  }
  // Pattern 3: Support Gems figure/figcaption grid
  const re3 = /(?:data-src|src)="(https:\/\/cdn\.poe2db\.tw\/image\/(?:art\/2dart\/skillicons\/support|Art\/2DItems\/Gems)[^"]+\.(?:webp|png))"[^>]*><\/a><\/div><figcaption[^>]*><a[^>]*>([^<]{2,80})<\/a>/gi;
  while ((m = re3.exec(html)) !== null) {
    const rel = m[1].slice(CDN_PREFIX.length);
    const name = decodeHtml(m[2]);
    if (!name || name.length > 72) continue;
    const key = name.toLowerCase();
    if (!supportMap[key]) { supportMap[key] = rel; count++; }
  }
  // Pattern 4: Unique_item cards (<a class="UniqueItems..." href="Ingenuity"><img ... src=".../Uniques/Widowmaker.webp">)
  const re4 = /class="[^"]*UniqueItem[^"]*"[^>]*href="([^"]+)"[^>]*>\s*<img[^>]*src="(https:\/\/cdn\.poe2db\.tw\/image\/Art\/2DItems\/[^"]+\.(?:webp|png))"/gi;
  while ((m = re4.exec(html)) !== null) {
    let rawSlug = m[1].replace(/^\/us\//i, "");
    try { rawSlug = decodeURIComponent(rawSlug); } catch (_) {}
    const slugName = decodeHtml(rawSlug.replace(/_/g, " "));
    const rel = m[2].slice(CDN_PREFIX.length);
    if (!slugName || slugName.length > 72) continue;
    const key = slugName.toLowerCase();
    if (!artMap[key]) { artMap[key] = rel; count++; }
  }
  // Pattern 5: Inline <a ...><img ...>Name</a> used on Essence, Stackable_Currency & Conquerors_of_Wraeclast
  const re5 = /<a[^>]*>\s*<img[^>]*?(?:data-src|src)="(https:\/\/cdn\.poe2db\.tw\/image\/(?:Art\/2DItems|art\/2ditems|art\/2dart\/skillicons\/support)[^"]+\.(?:webp|png))"[^>]*>\s*([^<]{2,80})<\/a>/gi;
  while ((m = re5.exec(html)) !== null) {
    const rel = m[1].slice(CDN_PREFIX.length);
    const name = decodeHtml(m[2]);
    if (!name || name.length > 72) continue;
    const key = name.toLowerCase();
    if (isSupportPage || /support/i.test(rel)) {
      if (!supportMap[key]) { supportMap[key] = rel; count++; }
    } else {
      if (!artMap[key]) { artMap[key] = rel; count++; }
    }
  }
  // Pattern 6: Unique item cards displaying exact punctuated name in <span class="uniqueName"> (e.g. "Zalatl's Ire")
  const re6 = /(?:data-src|src)="(https:\/\/cdn\.poe2db\.tw\/image\/(?:Art\/2DItems|art\/2ditems)[^"]+\.(?:webp|png))"[^>]*><\/a><\/div>\s*<div[^>]*>\s*<div[^>]*>\s*<a[^>]*class="[^"]*UniqueItem[^"]*"[^>]*>\s*<span class="uniqueName">([^<]{2,80})<\/span>/gi;
  while ((m = re6.exec(html)) !== null) {
    const rel = m[1].slice(CDN_PREFIX.length);
    const name = decodeHtml(m[2]);
    if (!name || name.length > 72) continue;
    const key = name.toLowerCase();
    if (!artMap[key]) { artMap[key] = rel; count++; }
  }
  return count;
}

// Run with concurrency 6 so all pages finish in ~6 seconds
let idx = 0;
async function worker() {
  while (idx < PAGES.length) {
    const slug = PAGES[idx++];
    const isSup = slug.includes("Support");
    const r = await fetchPage(slug);
    if (r.status === 200 && r.data.length > 500) {
      const n = extractPairs(r.data, isSup);
      if (n > 0) console.log(`  ${slug}: +${n}`);
    } else {
      console.warn(`  [WARN] ${slug}: HTTP ${r.status} (${r.data.length} bytes)`);
    }
  }
}
await Promise.all(Array.from({ length: 6 }, worker));

// Strip Roman tier suffix aliases for Support Gems so "Rapid Attacks I/II/III" and "Rapid Attacks" both resolve!
for (const [k, rel] of Object.entries({ ...supportMap })) {
  const base = k.replace(/\s+(i|ii|iii|iv|v)$/i, "").trim();
  if (base && base !== k && !supportMap[base]) {
    supportMap[base] = rel;
  }
}

const out = {
  cdnPrefix: CDN_PREFIX,
  items: Object.fromEntries(Object.entries(artMap).sort((a, b) => a[0].localeCompare(b[0]))),
  supports: Object.fromEntries(Object.entries(supportMap).sort((a, b) => a[0].localeCompare(b[0]))),
};
const json = JSON.stringify(out);
fs.writeFileSync(outPath, json, "utf8");
console.log(
  `Wrote ${outPath} (${(json.length / 1024).toFixed(1)} KiB): ${Object.keys(out.items).length} item/unique/currency icons + ${Object.keys(out.supports).length} support gem icons`
);
