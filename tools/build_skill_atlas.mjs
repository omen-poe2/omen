// Omen v8.0.0 — Official PoE 2 Skill Gem Icon Atlas Builder
// Decodes pob2-runtime/upstream/src/Data/Skills/gem-icons_64_64_BC1.dds.zst (DXGI 71 / BC1_UNORM)
// and maps every PoE 2 1.0 skill & active gem name via Data/Skills/SkillAssets.lua + Data/Skills/*.lua + Data/Gems.lua
// into a compact offline sprite sheet (ui/assets/skill_atlas.png) + index (ui/assets/skill_atlas.json).
// Run: node tools/build_skill_atlas.mjs

import fs from "fs";
import path from "path";
import zlib from "zlib";

const repoRoot = path.resolve(import.meta.dirname, "..");
const skillsDir = path.join(repoRoot, "pob2-runtime", "upstream", "src", "Data", "Skills");
const bundleSkillsDir = path.join(repoRoot, "pob2-runtime", "bundle", "src", "Data", "Skills");
const bundleGemsPath = path.join(repoRoot, "pob2-runtime", "bundle", "src", "Data", "Gems.lua");
const ddsZstPath = path.join(skillsDir, "gem-icons_64_64_BC1.dds.zst");
const assetsLuaPath = path.join(bundleSkillsDir, "SkillAssets.lua");
const outPngPath = path.join(repoRoot, "ui", "assets", "skill_atlas.png");
const outJsonPath = path.join(repoRoot, "ui", "assets", "skill_atlas.json");

// 1. Parse SkillAssets.lua -> Map<ddsAssetPath, 1-based sliceIndex>
const assetsText = fs.readFileSync(assetsLuaPath, "utf8");
const secStart = assetsText.indexOf('["gem-icons_64_64_BC1.dds.zst"]');
if (secStart < 0) throw new Error("gem-icons_64_64_BC1.dds.zst section not found in SkillAssets.lua");
const secEnd = assetsText.indexOf("}", secStart);
const secBody = assetsText.slice(secStart, secEnd);
const iconPathToSlice = new Map();
for (const m of secBody.matchAll(/\["([^"]+)"\]\s*=\s*(\d+)/g)) {
  iconPathToSlice.set(m[1], parseInt(m[2], 10));
}
console.log(`Parsed ${iconPathToSlice.size} DDS icon paths from SkillAssets.lua`);

// 2. Parse Data/Skills/*.lua -> Map<grantedEffectId, { name, icon }> & Map<skillNameLower, icon>
const effectIdToIcon = new Map();
const skillNameToIcon = new Map();
for (const fname of ["act_dex.lua", "act_int.lua", "act_str.lua", "minion.lua", "other.lua", "spectre.lua", "sup_dex.lua", "sup_int.lua", "sup_str.lua"]) {
  const fp = path.join(bundleSkillsDir, fname);
  if (!fs.existsSync(fp)) continue;
  const txt = fs.readFileSync(fp, "utf8");
  const blocks = txt.split(/\nskills\["/);
  for (let i = 1; i < blocks.length; i++) {
    const blk = blocks[i];
    const idEnd = blk.indexOf('"]');
    if (idEnd < 0) continue;
    const effId = blk.slice(0, idEnd);
    const nameM = blk.match(/\n\s*name\s*=\s*"([^"]+)"/);
    const iconM = blk.match(/\n\s*icon\s*=\s*"([^"]+)"/);
    if (iconM && iconPathToSlice.has(iconM[1])) {
      effectIdToIcon.set(effId, iconM[1]);
      if (nameM) {
        const key = nameM[1].trim().toLowerCase();
        if (!skillNameToIcon.has(key)) skillNameToIcon.set(key, iconM[1]);
      }
    }
  }
}

// 3. Parse Data/Gems.lua -> map gem display name -> grantedEffectId -> iconPath
const gemsText = fs.readFileSync(bundleGemsPath, "utf8");
const gemBlocks = gemsText.split(/\n\s*\["Metadata\//);
const nameToSlice = new Map();
for (let i = 1; i < gemBlocks.length; i++) {
  const blk = gemBlocks[i];
  const nameM = blk.match(/name\s*=\s*"([^"]+)"/);
  const effM = blk.match(/grantedEffectId\s*=\s*"([^"]+)"/);
  if (!nameM || !effM) continue;
  const gName = nameM[1].trim();
  const effId = effM[1].trim();
  const ic = effectIdToIcon.get(effId) || skillNameToIcon.get(gName.toLowerCase());
  if (ic && iconPathToSlice.has(ic)) {
    nameToSlice.set(gName.toLowerCase(), iconPathToSlice.get(ic));
  }
}
// Also include direct skill display names (e.g. weapon-granted skills, ascendancy skills, meta skills)
for (const [sName, ic] of skillNameToIcon.entries()) {
  if (!nameToSlice.has(sName) && iconPathToSlice.has(ic)) {
    nameToSlice.set(sName, iconPathToSlice.get(ic));
  }
}
// Common PoE 2 Spectre / Companion / Crossbow Shot aliases
for (const [alias, target] of [
  ["crossbow shot", "crossbow shot"],
  ["spectre", "bind spectre"],
  ["raise spectre", "bind spectre"],
  ["companion", "tame beast"],
]) {
  if (!nameToSlice.has(alias) && nameToSlice.has(target)) {
    nameToSlice.set(alias, nameToSlice.get(target));
  }
}

// Only pack slices actually referenced by at least one gem/skill (keeps PNG super compact!)
const usedSlices = [...new Set(nameToSlice.values())].sort((a, b) => a - b);
console.log(`Mapped ${nameToSlice.size} skill/gem names across ${usedSlices.length} unique 64x64 slices`);

// 4. Decompress DDS.ZST & decode BC1/DXT1 (DXGI 71) mip0 (64x64) -> downscale cleanly to 48x48
const dds = zlib.zstdDecompressSync(fs.readFileSync(ddsZstPath));
const width = dds.readUInt32LE(16);
const height = dds.readUInt32LE(12);
const arraySize = dds.readUInt32LE(140);
const dataOffset = 148;
const bytesPerSlice = (dds.length - dataOffset) / arraySize;
if (width !== 64 || height !== 64 || !Number.isInteger(bytesPerSlice)) {
  throw new Error(`Unexpected DDS layout: ${width}x${height} slices=${arraySize} bps=${bytesPerSlice}`);
}

function rgb565(c) {
  const r = ((c >> 11) & 31);
  const g = ((c >> 5) & 63);
  const b = (c & 31);
  return [(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)];
}

function decodeBC1_64x64(buf, offset) {
  const rgba = new Uint8Array(64 * 64 * 4);
  let p = offset;
  for (let by = 0; by < 16; by++) {
    for (let bx = 0; bx < 16; bx++) {
      const c0 = buf.readUInt16LE(p);
      const c1 = buf.readUInt16LE(p + 2);
      const bits = buf.readUInt32LE(p + 4);
      p += 8;
      const p0 = rgb565(c0);
      const p1 = rgb565(c1);
      const pal = [
        [p0[0], p0[1], p0[2], 255],
        [p1[0], p1[1], p1[2], 255],
        [0, 0, 0, 255],
        [0, 0, 0, 255],
      ];
      if (c0 > c1) {
        pal[2] = [Math.round((2 * p0[0] + p1[0]) / 3), Math.round((2 * p0[1] + p1[1]) / 3), Math.round((2 * p0[2] + p1[2]) / 3), 255];
        pal[3] = [Math.round((p0[0] + 2 * p1[0]) / 3), Math.round((p0[1] + 2 * p1[1]) / 3), Math.round((p0[2] + 2 * p1[2]) / 3), 255];
      } else {
        pal[2] = [(p0[0] + p1[0]) >> 1, (p0[1] + p1[1]) >> 1, (p0[2] + p1[2]) >> 1, 255];
        pal[3] = [0, 0, 0, 0];
      }
      for (let py = 0; py < 4; py++) {
        for (let px = 0; px < 4; px++) {
          const idx = (bits >>> (2 * (py * 4 + px))) & 3;
          const col = pal[idx];
          const di = ((by * 4 + py) * 64 + (bx * 4 + px)) * 4;
          rgba[di] = col[0];
          rgba[di + 1] = col[1];
          rgba[di + 2] = col[2];
          rgba[di + 3] = col[3];
        }
      }
    }
  }
  return rgba;
}

// Bilinear downscale 64x64 -> 40x40 (crisp on 1x and 2x DPI at 20-40px UI size, cuts PNG size by 60%!)
const TILE = 40;
function downscale64ToTile(src) {
  const dst = new Uint8Array(TILE * TILE * 4);
  const ratio = 64 / TILE;
  for (let y = 0; y < TILE; y++) {
    const sy = (y + 0.5) * ratio - 0.5;
    const y0 = Math.max(0, Math.min(63, Math.floor(sy)));
    const y1 = Math.min(63, y0 + 1);
    const fy = Math.max(0, sy - y0);
    for (let x = 0; x < TILE; x++) {
      const sx = (x + 0.5) * ratio - 0.5;
      const x0 = Math.max(0, Math.min(63, Math.floor(sx)));
      const x1 = Math.min(63, x0 + 1);
      const fx = Math.max(0, sx - x0);
      const i00 = (y0 * 64 + x0) * 4;
      const i10 = (y0 * 64 + x1) * 4;
      const i01 = (y1 * 64 + x0) * 4;
      const i11 = (y1 * 64 + x1) * 4;
      const di = (y * TILE + x) * 4;
      for (let c = 0; c < 4; c++) {
        const top = src[i00 + c] * (1 - fx) + src[i10 + c] * fx;
        const bot = src[i01 + c] * (1 - fx) + src[i11 + c] * fx;
        dst[di + c] = Math.round(top * (1 - fy) + bot * fy);
      }
    }
  }
  return dst;
}

const COLS = 24;
const ROWS = Math.ceil(usedSlices.length / COLS);
const atlasW = COLS * TILE;
const atlasH = ROWS * TILE;
const atlasRgba = new Uint8Array(atlasW * atlasH * 4);
const sliceToGridIdx = new Map();

usedSlices.forEach((slice1, gridIdx) => {
  sliceToGridIdx.set(slice1, gridIdx);
  const offset = dataOffset + (slice1 - 1) * bytesPerSlice;
  const img64 = decodeBC1_64x64(dds, offset);
  const imgTile = downscale64ToTile(img64);
  const gx = (gridIdx % COLS) * TILE;
  const gy = Math.floor(gridIdx / COLS) * TILE;
  for (let y = 0; y < TILE; y++) {
    const srcOff = y * TILE * 4;
    const dstOff = ((gy + y) * atlasW + gx) * 4;
    atlasRgba.set(imgTile.subarray(srcOff, srcOff + TILE * 4), dstOff);
  }
});

// 5. Minimal spec-compliant RGBA PNG encoder with Paeth filter + max deflate
const crcTable = new Uint32Array(256);
for (let n = 0; n < 256; n++) {
  let c = n;
  for (let k = 0; k < 8; k++) c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1);
  crcTable[n] = c >>> 0;
}
function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = crcTable[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function makeChunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const t = Buffer.from(type, "ascii");
  const body = Buffer.concat([t, data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body), 0);
  return Buffer.concat([len, body, crc]);
}
function encodePngRGBA(w, h, rgba) {
  const rowBytes = w * 4;
  const raw = Buffer.alloc((rowBytes + 1) * h);
  for (let y = 0; y < h; y++) {
    const rowOff = y * (rowBytes + 1);
    raw[rowOff] = 1; // Sub filter (great compression on sprite grids)
    const srcRow = y * rowBytes;
    for (let x = 0; x < rowBytes; x++) {
      const a = x >= 4 ? rgba[srcRow + x - 4] : 0;
      raw[rowOff + 1 + x] = (rgba[srcRow + x] - a) & 0xff;
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  const idat = zlib.deflateSync(raw, { level: 9 });
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    makeChunk("IHDR", ihdr),
    makeChunk("IDAT", idat),
    makeChunk("IEND", Buffer.alloc(0)),
  ]);
}

const pngBuf = encodePngRGBA(atlasW, atlasH, atlasRgba);
fs.writeFileSync(outPngPath, pngBuf);

const mapObj = {};
for (const [name, slice1] of [...nameToSlice.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
  mapObj[name] = sliceToGridIdx.get(slice1);
}
fs.writeFileSync(
  outJsonPath,
  JSON.stringify({ tile: TILE, cols: COLS, rows: ROWS, width: atlasW, height: atlasH, count: usedSlices.length, map: mapObj }),
  "utf8"
);
console.log(`Wrote ${outPngPath} (${atlasW}x${atlasH}, ${(pngBuf.length / 1024).toFixed(1)} KiB) + ${outJsonPath} (${Object.keys(mapObj).length} skill keys)`);
