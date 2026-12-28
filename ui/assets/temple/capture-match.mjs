import { artwork, medallionArt } from './icons.mjs'
import { minimum } from './engine.mjs'
import { rooms } from './rooms.mjs'

export function imageData({ width: w, height: h, data: pixels }) {
  const g = new Float32Array(w * h)
  for (let i = 0, j = 0; i < g.length; i++, j += 4) {
    const light = 0.25 * pixels[j] + 0.6 * pixels[j + 1] + 0.15 * pixels[j + 2]
    g[i] = ((light - 20) * pixels[j + 3]) / 255 + 20
  }
  return { w, h, g, pixels }
}

export async function loadTemplates(readAsset) {
  const entries = [...Object.entries(artwork), ...Object.entries(medallionArt)]
  return Promise.all(
    entries.map(async ([id, file]) => {
      const img = await readAsset('./assets/' + file + '.webp')
      const name = file.replace(/^Icon/, '').replace(/^Medallion/, 'M')
      const kind = id === 'atziri' ? 'anchor' : file.startsWith('Medallion') ? 'medal' : 'room'
      return {
        ...img,
        id,
        kind,
        name,
        pts: sampleIcon(img),
        smoothed: sampleIcon(img, 16, Math.max(1, Math.floor(img.w / 42))),
        color: chroma(img, img.w / 2, img.h / 2, img.w * 0.26),
      }
    }),
  )
}
function chroma(image, x, y, radius) {
  let red = 0,
    blue = 0,
    total = 0
  const { w, pixels } = image
  for (let j = -Math.floor(radius); j <= radius; j++)
    for (let i = -Math.floor(radius); i <= radius; i++) {
      if (i * i + j * j > radius * radius) continue
      const k = (Math.round(y + j) * w + Math.round(x + i)) * 4
      const r = pixels[k],
        g = pixels[k + 1],
        b = pixels[k + 2],
        a = pixels[k + 3]
      red += (r - g) * a
      blue += (b - g) * a
      total += (r + g + b) * a
    }
  return [(red * 3) / Math.max(total, 1), (blue * 3) / Math.max(total, 1)]
}

function level(points) {
  const mean = points.reduce((sum, p) => sum + p.lv, 0) / points.length
  const rms = Math.sqrt(points.reduce((sum, p) => sum + (p.lv - mean) ** 2, 0))
  return points.map((p) => ({ ...p, lv: (p.lv - mean) / rms }))
}

function sampleIcon(t, n = 16, blur = 0) {
  const points = []
  for (let v = 0; v < n; v++)
    for (let u = 0; u < n; u++) {
      let x = (u + 0.5) / n - 0.5,
        y = (v + 0.5) / n - 0.5
      if (x * x + y * y > 0.242) continue
      let j = Math.floor(t.w * (x + 0.5)) + Math.floor(t.h * (y + 0.5)) * t.w
      let lv = t.g[j]
      if (blur) {
        let sum = 0
        for (let b = -blur; b <= blur; b++) for (let a = -blur; a <= blur; a++) sum += t.g[j + b * t.w + a]
        lv = sum / (2 * blur + 1) ** 2
      }
      points.push({ x, y, lv })
    }
  return level(points)
}

function playerStandsAt({ w, h, pixels }, x, y, dx) {
  if (x < dx * 0.1 || y < dx * 0.44 || x + dx * 0.1 >= w || y >= h) return false
  let green = 0
  let samples = 0
  for (let row = Math.round(y - dx * 0.44); row <= y - dx * 0.12; row++) {
    for (let col = Math.round(x - dx * 0.1); col <= x + dx * 0.1; col++) {
      const k = 4 * (row * w + col)
      if (pixels[k + 1] > pixels[k] + 8 && pixels[k + 1] > pixels[k + 2] + 35) green++
      samples++
    }
  }
  return green > samples * 0.35
}

function colorSettles(color, best, next) {
  const gap = (t) => Math.hypot(color[0] - t.color[0], color[1] - t.color[1])
  return gap(best) < 0.15 && gap(next) - gap(best) > 0.2
}

function edgeScore(image, points, cx, cy, size) {
  let count = 0,
    sum = 0,
    squared = 0,
    weight = 0,
    norm = 0,
    dot = 0
  for (const p of points) {
    const x = cx + Math.round(p.x * size)
    const y = cy + Math.round(p.y * size)
    if (x < 0 || x >= image.w || y < 0 || y >= image.h) continue
    const light = image.g[y * image.w + x]
    sum += light
    squared += light * light
    weight += p.lv
    norm += p.lv * p.lv
    dot += p.lv * light
    count++
  }
  if (count < points.length * 0.6) return -1
  const contrast = Math.max(20 * count, squared - (sum * sum) / count)
  const energy = norm - (weight * weight) / count
  if (energy < 0.26) return -1
  return (dot - (sum * weight) / count) / Math.sqrt(contrast * energy) - 0.1 * (1 - count / points.length)
}

function scan(s, t, x, y, size) {
  const n = t.pts.length,
    weights = new Float32Array(n),
    offsets = new Int32Array(n)
  const edge = Math.round((size * 15) / 32)
  const right = Math.min(s.w - 1, x[1]),
    bottom = Math.min(s.h - 1, y[1])
  let best = -1,
    bx,
    by
  for (let i = 0; i < n; i++) {
    const p = t.pts[i]
    weights[i] = p.lv
    offsets[i] = Math.round(p.x * size) + s.w * Math.round(p.y * size)
  }
  for (let j = Math.max(0, y[0]); j <= bottom; j++)
    for (let k = Math.max(0, x[0]); k <= right; k++) {
      if (k < edge || j < edge || k + edge >= s.w || j + edge >= s.h) {
        const score = edgeScore(s, t.pts, k, j, size)
        if (score > best) {
          best = score
          bx = k
          by = j
        }
        continue
      }
      const offset = j * s.w + k
      let sum = 0,
        squared = 0,
        dot = 0
      for (let i = 0; i < n; i++) {
        const light = s.g[offsets[i] + offset]
        sum += light
        squared += light * light
        dot += weights[i] * light
      }
      const val = dot / Math.sqrt(Math.max(20 * n, squared - (sum * sum) / n))
      if (val > best) {
        best = val
        bx = k
        by = j
      }
    }
  return [best, bx, by, size]
}
export function bestMatch(s, types, x, y, sizes, rad, color) {
  const ranked = types
    .map((t) => {
      let best = [-1, x, y, 0]
      for (const size of sizes) {
        const r = scan(
          s,
          t,
          [Math.round(x) - rad, Math.round(x) + rad],
          [Math.round(y) - rad, Math.round(y) + rad],
          size,
        )
        if (r[0] > best[0]) best = r
      }
      if (color && t.color)
        best[0] -= Math.min(0.028, 0.08 * Math.hypot(color[0] - t.color[0], color[1] - t.color[1]))
      return [t.name, ...best]
    })
    .sort((a, b) => b[1] - a[1])
  return [...ranked[0], ...(ranked[1]?.slice(0, 2) ?? [null, -1])]
}
function tooltip(image, geometry) {
  const { g, w, h } = image
  const { x, y, dx, dy } = geometry
  const left = Math.max(0, Math.round(x - 12 * dx)),
    right = Math.min(w, Math.round(x + 12 * dx))
  const height = Math.max(2, Math.round(0.08 * dy))
  const top = Math.max(height, Math.round(y - dy))
  const bottom = Math.min(h - height, Math.round(y + 17 * dy))
  const stride = Math.max(1, Math.round(dx / 16))
  for (let row = bottom - 1; row >= top; row--) {
    let start = left,
      misses = 0,
      hits = 0
    for (let col = left; col < right; col += stride) {
      const k = row * w + col
      const shade = g[k]
      if (shade < 15 && Math.abs(g[k - w] - shade) < 4 && g[k + height * w] - shade >= 2) {
        hits++
        misses = 0
        continue
      }
      if (++misses * stride < dx * 0.6 && col + stride < right) continue
      const end = col - misses * stride
      if (end - start > dx * 5 && hits * stride > (end - start) * 0.63) {
        const first = Math.max(1, Math.round(row - dy * 9))
        const last = row - Math.round(dy * 1.85)
        for (let j = first; j < last; j++) {
          let edge = 0,
            samples = 0
          for (let u = start; u < end; u += stride) {
            const idx = j * w + u
            if (g[idx + 2 * w] - g[idx - w] > 6) edge++
            samples++
          }
          if (edge > samples * 0.45) return { left: start, right: end, top: j, bottom: row + height }
        }
      }
      hits = 0
      start = col + stride
      misses = 0
    }
  }
}

export function readLayout(image, geometry, templates, readGround, readTier, raisedByMedallion) {
  const board = {},
    uncertain = []
  if (!geometry) return { board: null, uncertain }
  const { x, y, dx, dy } = geometry
  const covered = tooltip(image, geometry)
  const hidden = []
  const types = templates
    .filter((t) => t.kind === 'room' && t.id !== 'sacrificial')
    .map((t) => ({ ...t, pts: t.smoothed }))
  const sides = types.map((t) => ({ ...t, pts: level(t.pts.filter((p) => Math.abs(p.x) > 0.22)) }))
  const sizes = [0.72, 0.78, 0.84, 0.9, 0.96, 1].map((z) => z * dx)
  const radius = Math.ceil(dx * 0.075)
  for (let i = 0; i < 81; i++) {
    const row = Math.floor(i / 9),
      col = i % 9
    const cx = x + (col - row) * dx,
      cy = y + (col + row) * dy
    if (cx < dx * 0.15 || cy < dy * 0.15 || cx >= image.w - dx * 0.15 || cy >= image.h - dy * 0.15) continue
    const ground = readGround(image, cx, cy, dx, dy)
    const marginX = (ground === undefined ? 0.12 : 0.6) * dx
    const marginY = (ground === undefined ? 0.33 : 0.6) * dy
    if (
      covered &&
      cx > covered.left - marginX &&
      cx < covered.right + marginX &&
      cy > covered.top - marginY &&
      cy < covered.bottom + marginY
    ) {
      hidden.push(i)
      continue
    }
    const clipped = cx < dx * 0.6 || cy < dy * 0.6 || cx >= image.w - dx * 0.6 || cy >= image.h - dy * 0.6
    if (ground !== undefined && (i !== 76 || ground?.mask & 4)) {
      board[i] = ground
      continue
    }
    const color = clipped ? null : chroma(image, cx, cy, dx * 0.21)
    let match = bestMatch(image, types, cx, cy, sizes, radius, color)
    const standing = playerStandsAt(image, cx, cy, dx)
    const unsure = match[1] > 0.5 && (match[1] < 0.65 || match[1] - match[6] < 0.07)
    if (standing || (unsure && !clipped)) {
      const beside = bestMatch(image, sides, cx, cy, sizes, radius)
      if (standing || (beside[1] > 0.8 && beside[1] - beside[6] > 0.2)) match = beside
    }
    const [name, score, , , , next, second] = match
    if (clipped && (score < 0.61 || score - second < 0.08)) continue
    if (score >= 0.46 && i !== 76) {
      const best = types.find((t) => t.name === name)
      const id = best.id
      const level = rooms[id].max > 1 ? readTier(image, cx, cy, dx, dy) : 1
      const tier = level >= minimum(id) && level <= rooms[id].max ? level : null
      board[i] = { id, t: tier }
      if (tier > minimum(id) && raisedByMedallion(image, cx, cy, dx, dy)) board[i].upgraded = true
      const alike = score - second < 0.07
      const rival = types.find((t) => t.name === next)
      const settled = alike && score > 0.6 && color && rival && colorSettles(color, best, rival)
      if (!tier || (alike && !settled) || score < 0.49) uncertain.push(i)
    } else uncertain.push(i)
  }
  return { board, uncertain, hidden }
}
