// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Upstream: https://github.com/HonorCodes/a-temple-solver (modified for Omen PoE 2 1.0.1)

import { biomes, rooms, offered, restricted, medallionRooms } from './rooms.mjs'
import {
  coord,
  adj,
  connects,
  canExtendFrom,
  direction,
  linked,
  looseTiles,
  reachable,
  pathAnchor,
  pairedRoom,
  needsConnection,
} from './connections.mjs'
import { chooseLayout, layoutCells } from './layouts.mjs'
import { isMatch, layoutOf, layoutStatus, layoutSupply } from './target.mjs'
import {
  bridgeReserve,
  profileFor,
  snakeFit,
  describeChain,
  preservesChain,
  extendChain,
  obsoletePath,
} from './snake.mjs'
export { coord, adj, connects, canExtendFrom, direction, linked, reachable }

export const start = () => Array.from({ length: 81 }, (_, i) => (i === 76 ? tile('path') : null))
export const tile = (id, t = 1, mask = 15) => ({ id, t, mask })
export const paths = [5, 10, 3, 6, 12, 9, 7, 14, 13, 11, 15]
export const masks = { 1: 'northeast', 2: 'southeast', 4: 'southwest', 8: 'northwest' }
export const pathName = (mask) =>
  Object.entries(masks)
    .filter(([n]) => mask & n)
    .map(([, s]) => s)
    .join(', ')
export function disconnected(board, active = reachable(board)) {
  return board.flatMap((c, i) => (!active.has(i) && needsConnection(c) ? [i] : []))
}
export function exposedRewards(board, active = reachable(board)) {
  return [...active].filter((i) => restricted.includes(board[i].id) && !board[i].locked)
}
export const atziriDoor = 4
export function royalAtRisk(board, active = reachable(board)) {
  return !active.has(atziriDoor) && active.has(board.findIndex((c) => c?.id === 'access'))
}
export const atlasRules = ({ atlasReady, progress, prerogative, smithies, rush, snake, custom, omen } = {}) => ({
  ...(snake && !smithies && !rush && !custom ? { snake: true } : {}),
  ...(smithies && !rush ? { smithies: true } : {}),
  fullAtlas: !!atlasReady,
  cap: atlasReady || progress ? 4 : 3,
  retention: atlasReady || prerogative ? 0.15 : 0,
  ...(omen ? { omen } : {}),
})

const devices = {
  vault: 'central vault',
  alchemy: 'Soul Core Infuser',
  thaumaturge: 'Gem Corrupter',
  corruption: 'Corruption Altar',
  sacrifice: 'Morphology Mechanism',
}
export function device(c) {
  if (c && (c.id === 'vault' || c.t >= 3)) return devices[c.id]
}

export function vulnerableSpies(board, active, cap) {
  const spies = []
  for (const i of active) if (board[i].id === 'spymaster') spies.push(i)
  if (spies.length < 2) return []
  return spies.filter((i) => {
    if (board[i].locked || !spies.some((j) => i !== j && board[j].t < cap)) return false
    if (linked(board, i).length === 1) return true
    const without = board.slice()
    without[i] = null
    return reachable(without).size === active.size - 1
  })
}

function resolveLosses(board, losses) {
  const survivors = [...reachable(board)].filter((i) => !losses.includes(i))
  for (const i of losses) {
    const room = board[i]
    board[i] = null
    const connected = reachable(board)
    if (survivors.some((j) => !connected.has(j))) board[i] = room
  }
  for (const i of losses) {
    if (!board[i]) continue
    const mask = linked(board, i).reduce((mask, j) => mask | direction(i, j), 0)
    board[i] = { ...tile('path', 1, mask), converted: true }
  }
}

export function afterRun(
  board,
  { architectDefeated = false, used = [], cap = 3, retention = 0, edits = {} } = {},
  active = reachable(board),
) {
  const spies = vulnerableSpies(board, active, cap)
  const avoid = []
  const losses = []
  const next = board.map((c, i) => {
    if (Object.hasOwn(edits, i)) return edits[i]
    if (!c) return null
    if (c.id === 'architect' && architectDefeated) return null
    const reward = active.has(i) && restricted.includes(c.id)
    const trigger = active.has(i) && device(c)
    if (trigger) avoid.push(i)
    const spy = spies.length === 1 && spies[0] === i
    if (!c.locked && (reward || spy || (trigger && used.includes(i)))) losses.push(i)
    return c.locked ? { ...c, locked: false } : c
  })
  if (losses.length) resolveLosses(next, losses)
  const changes = board.flatMap((c, i) => (c?.id !== next[i]?.id ? [i] : []))
  const result = changes.length || Object.keys(edits).length ? adjustTiers(board, next, cap, edits) : next
  return { board: result, changes, avoid, spies, retention }
}

export const lossRate = 1 / 8
export const labels = {
  packs: 'Monster packs',
  rare: 'Rare monsters',
  magic: 'Magic monsters',
  rareEffect: 'Rare effectiveness',
  rarity: 'Monster item rarity',
  rareMods: 'Rare modifier chance',
  normalEffect: 'Normal effectiveness',
  magicEffect: 'Magic effectiveness',
  uniqueEffect: 'Unique effectiveness',
  humanoidEffect: 'Humanoid effectiveness',
  constructEffect: 'Construct effectiveness',
  chestRarity: 'Chest rarity',
  rareChests: 'Rare chests',
  gold: 'Gold',
  experience: 'Experience',
  spyEffect: 'Spymaster bonus',
  golemEffect: 'Golem Works bonus',
  thaumEffect: 'Thaumaturge bonus',
}
export const defaultFarm = { target: 50, crystals: 3, mapMinutes: 2, runMinutes: 6, history: [] }
const decimal = (n, max) => Number.isFinite(n) && Number.isInteger(n * 10) && n >= 0.1 && n <= max
export const roomCount = (n) => Number.isInteger(n) && n >= 0 && n <= 80
export function validFarm(farm) {
  return (
    roomCount(farm?.target) &&
    farm.target > 0 &&
    decimal(farm.crystals, 60) &&
    decimal(farm.mapMinutes, 120) &&
    decimal(farm.runMinutes, 120) &&
    Array.isArray(farm.history) &&
    farm.history.length <= 6 &&
    farm.history.every((s) => roomCount(s?.before) && roomCount(s.sent) && roomCount(s.kept))
  )
}
const utility = new Set(['path', 'architect', ...restricted, 'sacrificial'])
export function pace(farm) {
  const { history } = farm
  const n = history.length
  const sum = (f) => history.reduce((total, s) => total + f(s), 0)
  const gain = sum((s) => s.sent - s.before) / Math.max(n, 1)
  const lost = sum((s) => Math.max(0, s.sent - s.kept))
  const lossRate =
    lost /
    Math.max(
      1,
      sum((s) => s.sent),
    )
  return {
    n,
    gain,
    lossRate,
    lost: lost / Math.max(1, n),
    minutes: farm.runMinutes + (6 * farm.mapMinutes) / farm.crystals,
  }
}
function roomLimit({ gain, lossRate }) {
  return gain > 0 && lossRate > 0 ? (gain * (1 - lossRate)) / lossRate : 0
}
export function levelsOffAt(farm) {
  const limit = farm.history.length < 3 ? 0 : roomLimit(pace(farm))
  return limit && Math.max(1, Math.round(limit))
}
export function forecast(board, farm = defaultFarm, active = reachable(board)) {
  let count = 0
  let capacity = board.length
  for (let i = 0; i < board.length; i++) {
    if (!board[i]) continue
    if (utility.has(board[i].id)) capacity--
    else if (active.has(i)) count++
  }
  const rebuild = Math.max(0, farm.target - capacity)
  const recent = pace(farm)
  const { n, gain, lossRate } = recent
  const left = Math.max(0, farm.target - count)
  let runs = left ? null : 0
  if (left && !rebuild && n >= 3 && gain > 0) {
    if (!lossRate) runs = Math.ceil(left / gain)
    else {
      const limit = roomLimit(recent)
      if (limit > farm.target + 1e-8)
        runs = Math.ceil(Math.log((limit - farm.target) / (limit - count)) / Math.log1p(-lossRate) - 1e-9)
    }
  }
  const maps = runs === null ? null : Math.ceil((runs * 60) / (farm.crystals * 10))
  const restoring = count >= farm.target * 0.9 && farm.history.some((s) => s.kept >= farm.target)
  const stage =
    count >= farm.target || restoring ? 'Farming' : count >= farm.target * 0.4 ? 'Developing' : 'Building'
  return { count, rebuild, runs, maps, stage }
}
function pathBudget(board, farm, count, snake) {
  const placed = board.filter((c, i) => i !== 76 && c?.id === 'path').length
  const paths = snake?.plan.forges && !snake.adaptive ? snake.strayPaths : placed
  const spare = board.length - 1 - Number(board.some((c) => c?.id === 'architect')) - farm.target
  const recent = farm.history.slice(-3)
  const stalled = recent.length === 3 && recent.every((r) => r.kept <= r.before)
  const crowded =
    paths >= 8 &&
    (paths >= spare * 0.75 || (paths > count && (stalled || (paths >= spare / 2 && paths >= count * 2))))
  return { paths, spare, crowded }
}

export function snakeProfile(board, active, farm, rules, cards = []) {
  if (!rules.snake) return null
  const boss = board.findIndex((c) => c?.id === 'architect')
  const chain = profileFor(board, active, farm, boss, chooseLayout(board, boss, cards))
  if (chain.relocating && !chain.plan.forges) chain.relocating = !valuableFarm(board, farm, rules)
  return chain
}

export function chainFor(board, state) {
  const rules = atlasRules(state)
  if (!rules.snake) return null
  const cards = turnCards(state.phase === 'review' ? [] : (state.hand ?? []), state.inventory ?? [])
  return snakeProfile(board, reachable(board), state.farm ?? defaultFarm, rules, cards)
}

const followsSnake = (chain) => !!chain && !chain.adaptive && !chain.plan.forges

export function layoutFor(state) {
  const { board, hand, inventory, farm } = state
  const custom = layoutOf(state)
  if (custom) return { cells: custom, moveBoss: layoutStatus(board, custom).moveBoss, keepHome: true }
  const cards = turnCards(hand ?? [], inventory ?? [])
  const chain = snakeProfile(board, reachable(board), farm ?? defaultFarm, atlasRules(state), cards)
  if (!followsSnake(chain)) return null
  return { cells: layoutCells(chain.plan), moveBoss: chain.relocating, keepHome: chain.relocating }
}

export function snakeGuide(board, state) {
  return describeChain(chainFor(board, state), board)
}

export function farmingReserve(board, state) {
  if (state.smithies) return forgeSupply
  if (state.custom) return layoutSupply(board, layoutOf(state) ?? [])
  return bridgeReserve(chainFor(board, { ...state, rush: false }))
}

function supportsRooms(board, active, i) {
  if (!active.has(i)) return false
  const without = board.slice()
  without[i] = null
  const remaining = reachable(without)
  return [...active].some((j) => !utility.has(board[j].id) && !remaining.has(j))
}

export function recoveryPlan(board, farm = defaultFarm, rules = {}) {
  const active = reachable(board)
  const { count, rebuild } = forecast(board, farm, active)
  if (count >= farm.target || royalAtRisk(board, active)) return null
  const snake = snakeProfile(board, active, farm, rules)
  const { paths, spare, crowded } = pathBudget(board, farm, count, snake)
  if (spare < 0) return { action: 'goal' }
  const roomToGrow = [...options(board, active)].some(([i, near]) =>
    possibleDraws.some((card) => eligible(board, i, card, near, active)),
  )
  const blocked = !roomToGrow && !exposedRewards(board, active).length
  const buildsAround = followsSnake(snake)
  if (buildsAround && !blocked) return null
  const conflicts = snake?.pathBlocks ?? []
  const obstructed =
    snake?.plan.forges &&
    conflicts.length >= 2 &&
    (paths >= 8 || conflicts.some((i) => supportsRooms(board, active, i)))
  const pathHeavy = (obstructed || crowded) && paths > count && count < farm.target * 0.4
  const short = Math.max(0, rebuild - exposedRewards(board, active).length)
  if (!blocked && !pathHeavy && !short) return null
  const isolated = disconnected(board, active).filter((i) => board[i].id !== 'path')
  const reconnect =
    isolated.length > 1 ||
    isolated.some((i) =>
      !pathHeavy || board[i].t > 1 || board[i].locked || board[i].id === 'sacrifice' ||
      (snake?.core.size > 1 && snake.core.has(i)),
    )
  const worthKeeping =
    snake?.anchored || count >= farm.target * 0.7 || reconnect || valuableFarm(board, farm, rules)
  const clear = !buildsAround && !worthKeeping && (pathHeavy || (crowded && (blocked || short >= 4)))
  return { action: clear ? 'rush' : 'repair', paths, short, blocked, conflicts, reconnect }
}

function hasPathOpening(board, active) {
  for (const i of active) if (pathAnchor(board[i]) && adj[i].some((j) => !board[j])) return true
  return false
}

function priorities(board, active, farm, rules) {
  const { stage, count } = forecast(board, farm, active)
  const { lost, n, minutes, gain, lossRate } = pace(farm)
  const maintenance = stage === 'Farming'
  const estimatedLoss = Math.min(active.size, count * 1.35) / 8
  const need = Math.ceil(n >= 3 ? lost : Math.max(lost, estimatedLoss))
  const buffers = stage === 'Building' && n < 3 ? 0 : Math.max(1, need)
  const net = n >= 3 ? gain * (1 - lossRate) - count * lossRate : 1
  const time = Math.min(5, minutes / 5 / Math.max(0.5, net))
  const { paths, crowded } = pathBudget(board, farm, count)
  const expandPaths = !crowded && paths < Math.max(3, count + 1)
  const seekConsole =
    !(rules.smithies && rules.fullAtlas) &&
    !board.some((c) => c?.id === 'access') &&
    !valuableFarm(board, farm, rules)
  return {
    buffers,
    smithies: rules.smithies,
    time,
    maintenance,
    expandPaths,
    keepOpen:
      expandPaths &&
      !maintenance &&
      !rules.smithies &&
      !rules.snake &&
      hasPathOpening(board, active),
    seekConsole,
    pathLimit: count + Math.max(3, Math.ceil(count / 3)),
  }
}
function exposure(board, active, policy) {
  if (!policy.buffers) return 0
  let buffers = 0,
    exposed = 0
  for (const i of active) {
    const c = board[i]
    if (
      i === 76 ||
      c.locked ||
      restricted.includes(c.id) ||
      c.id === 'architect' ||
      linked(board, i).length !== 1
    )
      continue
    const core = policy.smithies && forgeRooms.has(c.id)
    const worth = core ? 30 : lootValue(rooms[c.id].tiers[c.t - 1])
    if (c.id === 'path') buffers++
    else if (c.t === 1 && worth < 8) buffers += 0.5
    else exposed += Math.min(worth, 30)
  }
  return (
    Math.max(0, policy.buffers - buffers) * (policy.maintenance ? 12 : 9) +
    exposed * (policy.maintenance ? 0.35 : 0.15)
  )
}
function forgeExpansionCost(board, active) {
  let access = 0
  const exits = new Set()
  for (const i of active) {
    if (!pathAnchor(board[i])) continue
    for (const j of adj[i]) {
      if (board[j] || exits.has(j)) continue
      exits.add(j)
      access += Math.min(2, adj[j].filter((k) => !board[k]).length)
      if (access >= 5) return 0
    }
  }
  return [82, 40, 27, 15, 7][access]
}

function effort(board, active, farm, policy) {
  const { count, rebuild } = forecast(board, farm, active)
  const roomCost = policy.smithies
    ? forgeExpansionCost(board, active)
    : policy.time * Math.max(0, farm.target - count) + rebuild * 14
  return roomCost + exposure(board, active, policy)
}
const weights = {
  packs: 1.4,
  rare: 1.15,
  magic: 0.28,
  rareEffect: 0.6,
  rarity: 0.85,
  rareMods: 0.85,
  normalEffect: 0.24,
  magicEffect: 0.35,
  uniqueEffect: 0.12,
  humanoidEffect: 0.28,
  constructEffect: 0.22,
  chestRarity: 0.32,
  rareChests: 0.3,
  gold: 0.03,
  experience: 0,
}
const groups = {
  golemEffect: ['garrison', 'commander', 'armoury', 'smithy', 'legion'],
  spyEffect: ['generator', 'synth', 'surgeon', 'transcendent', 'alchemy'],
  thaumEffect: ['corruption', 'vault', 'sacrifice'],
}
export function totals(b, active = reachable(b), rules = {}) {
  const ranks = {}
  for (const i of active) {
    const { id } = b[i]
    if (!utility.has(id)) (ranks[id] ??= []).push(i)
  }
  const base = rules.fullAtlas ? 10 + Object.keys(ranks).length + Number(active.has(76)) : 0
  const mods = {}
  const boost = {}
  for (const [id, indices] of Object.entries(ranks)) {
    const sum = (mods[id] = {})
    const adjacency = (i) =>
      rules.fullAtlas && adj[i].length === 4 && adj[i].every((j) => active.has(j)) ? 15 : 0
    indices
      .sort((i, j) => b[j].t - b[i].t || adjacency(j) - adjacency(i))
      .forEach((i, n) => {
        const scale = 0.5 ** Math.max(0, n - 2)
        for (const [k, v] of Object.entries(rooms[id].tiers[b[i].t - 1] ?? {})) {
          const amount = v * scale
          if (groups[k]) for (const target of groups[k]) boost[target] = (boost[target] || 0) + amount
          const stat = (sum[k] ??= { amount: 0, adjacent: 0 })
          stat.amount += amount
          stat.adjacent += amount * adjacency(i)
        }
      })
  }
  const result = {}
  for (const [id, stats] of Object.entries(mods)) {
    for (const [key, { amount, adjacent }] of Object.entries(stats)) {
      const bonus = groups[key] ? 0 : amount * (base + (boost[id] || 0)) + adjacent
      result[key] = (result[key] || 0) + amount + bonus / 100
    }
  }
  return result
}

export function displayedTotals(board, active, rules) {
  const mods = totals(board, active, rules)
  for (const key of Object.keys(mods)) mods[key] = Math.floor(mods[key] + 1e-8)
  return mods
}

export function lootValue(mods) {
  const {
    packs = 0,
    rare = 0,
    rareMods = 0,
    rareEffect = 0,
    rarity = 0,
    rareChests = 0,
    chestRarity = 0,
  } = mods
  const monsters = packs * (rare + rarity) + rare * (rareMods + rareEffect / 2)
  const chests = rareChests * chestRarity
  return (
    Object.entries(mods).reduce((s, [k, v]) => s + v * (weights[k] ?? 0), 0) + monsters / 250 + chests / 400
  )
}

const forgeRooms = new Set(['smithy', 'golem', 'generator', 'armoury'])
const forgeSupply = { smithy: Infinity, golem: Infinity, generator: Infinity }
const forgeValue = [0, 32, 62, 155, 215]

const benchRooms = new Set(['corruption', 'sacrifice', 'alchemy', 'thaumaturge'])

function smithyValue(board, active, mods, rules = {}) {
  let value = lootValue(mods) * 0.16 + (mods.chestRarity || 0) * 0.2
  const omen = rules?.omen
  const smithyScale = omen
    ? Math.min(2.5, Math.max(0.5, Number.isFinite(omen.economyWeights?.smithy) ? omen.economyWeights.smithy : 1)) *
      (omen.richesOfTheEmpire ? 1.15 : 1)
    : 1
  for (const i of active) {
    const { id, t } = board[i]
    if (id === 'smithy') {
      value += t >= 3 ? forgeValue[t] * smithyScale : forgeValue[t]
      if (adj[i].some((j) => board[j]?.id === 'path')) value += 6
    }
    if (id === 'armoury' && has(board, i, 'smithy')) value += 4 * t
    if (id === 'golem') {
      if (has(board, i, 'smithy')) value += 5 * t
      else if (adj[i].some((j) => !board[j] && has(board, j, 'path'))) value += 6
    }
  }
  return value
}

export function farmValue(board, active, rules = {}) {
  const mods = totals(board, active, rules)
  if (rules.smithies) return smithyValue(board, active, mods, rules)
  let score = lootValue(mods)
  const omen = rules?.omen
  if (!omen) {
    for (const i of active) {
      const c = board[i]
      if (c.id === 'smithy' && c.t >= 3) score += c.t === 4 ? 18 : 5
      if (c.id === 'alchemy' && c.t >= 3 && linked(board, i).length > 1) score -= 12
    }
    return score
  }
  const weights = omen.economyWeights
  const riches = omen.richesOfTheEmpire ? 1.15 : 1
  const smithyScale = Math.min(
    2.5,
    Math.max(0.5, Number.isFinite(weights?.smithy) ? weights.smithy : 1),
  )
  for (const i of active) {
    const c = board[i]
    if (c.id === 'smithy' && c.t >= 3) score += (c.t === 4 ? 18 : 5) * smithyScale * riches
    if (c.id === 'alchemy' && c.t >= 3 && linked(board, i).length > 1) score -= 12
    if (c.t >= 3 && weights && benchRooms.has(c.id)) {
      const w = weights[c.id]
      if (typeof w === 'number' && Number.isFinite(w) && w > 0) {
        score += w * (c.t === 4 ? 0.42 : 0.25) * riches
      }
    }
  }
  return score
}

export function rewardWorth(c, omen) {
  if (!c) return 0
  if (!omen) {
    if (c.id === 'reward') return 32
    if (c.id === 'gems') return 20
    return c.wanted && c.id !== 'access' ? 16 : 0
  }
  if (c.id === 'access' || !restricted.includes(c.id)) return 0
  const weights = omen.economyWeights
  const preferred = biomes.includes(c.id) && omen.preferredBiome && c.id === omen.preferredBiome
  let base = 0
  if (preferred) {
    const weighted = typeof weights?.[c.id] === 'number' && Number.isFinite(weights[c.id]) ? weights[c.id] : 0
    base = Math.max(42, weighted)
  } else if (weights && typeof weights[c.id] === 'number' && Number.isFinite(weights[c.id])) {
    base = Math.max(0, weights[c.id])
  } else if (c.id === 'reward') {
    base = 32
  } else if (c.id === 'gems') {
    base = 20
  }
  if (c.wanted && base < 16) base = 16
  if (base <= 0) return 0
  let mult = 1
  if (omen.richesOfTheEmpire) mult *= 1.15
  if (omen.protectedTreasures && restricted.includes(c.id)) mult *= 1.5
  return base * mult
}

export function rewardValue(board, active = reachable(board), rules = {}) {
  const omen = rules?.omen
  let score = 0
  for (const i of active) score += rewardWorth(board[i], omen)
  return score
}

export function valuableFarm(board, farm = defaultFarm, rules = {}) {
  const vulnerable = reachable(board)
  for (const i of vulnerable) if (board[i].locked) vulnerable.delete(i)
  if (rules.smithies && [...vulnerable].some((i) => board[i].id === 'smithy' && board[i].t >= 3)) return true
  const { n, lossRate } = pace(farm)
  const risk = n >= 3 ? Math.max(0.15, Math.min(0.4, 2 * lossRate)) : 0.2
  return farmValue(board, vulnerable, rules) * risk >= rewardWorth({ id: 'reward' }, rules?.omen)
}

function lastingValue(board, active, rules) {
  const current = farmValue(board, active, rules)
  const loot = rewardValue(board, active, rules)
  let spyCount = 0
  let expires = false
  for (const i of active) {
    if (board[i].id === 'spymaster') spyCount++
    if (restricted.includes(board[i].id) && !board[i].locked) expires = true
  }
  if (!expires && spyCount < 2) return current + loot
  const projected = afterRun(board, rules, active)
  const retained = farmValue(projected.board, reachable(projected.board), rules)
  let cost = 0
  for (const i of projected.spies) {
    const kept = new Set(active)
    kept.delete(i)
    const risk = projected.spies.length > 1 ? current - farmValue(board, kept, rules) : 0
    cost += (risk + board[i].t * 3) / projected.spies.length
  }
  return loot + (current + 3 * retained) / 4 - cost
}

const has = (b, i, id) => adj[i].some((j) => b[j]?.id === id)
function commanderInChain(b, i) {
  const seen = new Set([i])
  for (const p of seen) {
    if (b[p].id === 'commander') return true
    if (b[p].id === 'path') continue
    for (const j of linked(b, p)) seen.add(j)
  }
  return false
}
const conversions = { garrison: ['spymaster', 'synth'], spymaster: ['garrison'], synth: ['garrison', 'legion'] }
const upgradeSlots = { alchemy: 2 }

function gainsNothing(board, from, id) {
  const source = board[from].id
  if (source === 'path' || rooms[id].upgrades.includes(source) || conversions[id]?.includes(source)) return false
  if (!rooms[source].upgrades.includes(id)) return true
  return linked(board, from).filter((j) => board[j].id === id).length >= (upgradeSlots[source] ?? 1)
}

function canConvert(b, i, near) {
  const besidePath = near.some((j) => b[j].id === 'path')
  return adj[i].every((j) => {
    if (b[j]?.id === 'garrison') return b[j].t === minimum('garrison')
    return b[j]?.id !== 'legion' || besidePath || !has(b, j, 'spymaster')
  })
}

export function eligible(b, i, card, near, active) {
  const { id, mask } = card
  if (b[i] || !offered.includes(id)) return false
  if (id === 'sacrifice' && b.some((c) => c?.id === 'sacrifice')) return false
  if (id === 'path')
    return (i === 76 && !!(mask & 4)) || near.some((j) => pathAnchor(b[j]) && mask & direction(i, j))
  if (id === 'generator') return near.some((j) => pathAnchor(b[j]) && connects(card, b[j], i, j))
  if (
    id === 'spymaster' &&
    adj[i].some((j) => b[j]?.id === 'garrison' && (has(b, j, 'commander') || commanderInChain(b, j)))
  )
    return false
  if (id === 'garrison' && has(b, i, 'spymaster') && (has(b, i, 'synth') || has(b, i, 'commander')))
    return false
  if (id === 'synth' && !canConvert(b, i, near)) return false
  const blocked = pairedRoom[id]
  if (blocked) {
    if (
      adj[i].filter((j) => b[j]?.id === blocked).length > 1 ||
      adj[i].some((j) => b[j]?.id === blocked && has(b, j, id))
    )
      return false
  }
  const supported = near.some((j) => {
    const source = b[j]
    return canExtendFrom(source) && connects(card, source, i, j) && !gainsNothing(b, j, id)
  })
  if (!supported) return false
  const converted = barracksConversion(b, i, card)
  if (!converted) return true
  const connected = reachable(converted)
  if (!connected.has(i)) return false
  for (const j of active ?? reachable(b)) if (!connected.has(j)) return false
  return true
}
function power(b) {
  const counts = {}
  b.forEach((c, i) => {
    if (c?.id !== 'generator') return
    const dist = new Map([[i, 0]])
    for (const [p, d] of dist) {
      if (d >= Math.min(5, c.t + 2)) continue
      for (const j of linked(b, p)) {
        if (dist.has(j)) continue
        if (b[j].id === 'path') dist.set(j, d + 1)
        else if (['smithy', 'golem', 'synth', 'transcendent'].includes(b[j].id)) {
          counts[j] = (counts[j] || 0) + 1
          dist.set(j, 99)
        }
      }
    }
  })
  return counts
}
function upgraded(b, i, counts) {
  const { id } = b[i]
  const around = adj[i].map((j) => b[j]).filter(Boolean)
  const matches = around.filter((c) => rooms[id].upgrades.includes(c.id))
  const different = new Set(matches.map((c) => c.id)).size
  switch (id) {
    case 'commander':
      return Math.min(3, Math.max(1, matches.length))
    case 'legion':
      return 2 + Number(has(b, i, 'armoury'))
    case 'transcendent':
      return 2 + Number(!!counts[i])
    case 'alchemy':
      return 1 + Math.min(2, matches.length)
    case 'thaumaturge':
    case 'surgeon':
      return Math.max(1, ...matches.map((c) => c.t))
    case 'spymaster':
    case 'sacrifice':
      return 1
    case 'golem':
      return 1 + Math.min(2, counts[i] || 0)
    case 'smithy':
    case 'synth':
      return 1 + Number(matches.some((c) => c.id !== 'generator')) + Number(!!counts[i])
    default:
      return 1 + different
  }
}
export const minimum = (id) => (id === 'legion' || id === 'transcendent' ? 2 : 1)

function withInferredUpgrade(c) {
  if (c?.t !== 4 || c.upgraded !== undefined) return c
  if (['surgeon', 'thaumaturge', 'spymaster', 'sacrifice'].includes(c.id)) return c
  return { ...c, upgraded: true }
}

export function recordedRoom(c) {
  if (c?.upgraded !== undefined && c.t === minimum(c.id)) {
    const { upgraded, ...base } = c
    return base
  }
  return withInferredUpgrade(c)
}

const raisedElsewhere = ['spymaster', 'sacrifice']
export function markSpentUpgrades(board) {
  const counts = power(board)
  return board.map((c, i) => {
    if (!c || c.upgraded !== undefined || raisedElsewhere.includes(c.id)) return c
    return c.t > Math.max(minimum(c.id), upgraded(board, i, counts)) ? { ...c, upgraded: true } : c
  })
}

function supportedTier(board, i, counts, cap) {
  const c = withInferredUpgrade(board[i])
  return Math.min(cap, rooms[c.id].max, upgraded(board, i, counts) + Number(!!c.upgraded))
}

export function adjustTiers(before, layout, cap = 3, edits = {}) {
  const next = layout.map((c, i) => {
    const old = before[i]
    if (c?.id !== 'path' || !old || i === 76 || c.converted !== undefined) return recordedRoom(c)
    return old.id !== 'path' || old.converted ? { ...c, converted: true } : c
  })
  function adjust(i, oldPower, newPower) {
    const c = next[i]
    const old = before[i]
    if (old?.id !== c.id || old.t !== c.t || Object.hasOwn(edits, i)) return
    const limit = Math.max(cap, old.t)
    const was = supportedTier(before, i, oldPower, limit)
    const now = supportedTier(next, i, newPower, limit)
    if (was === now) return
    const extra = Math.max(0, old.t - was)
    const t = now < was ? Math.min(old.t, now + extra) : Math.max(old.t, now)
    if (t !== old.t) next[i] = { ...c, t }
  }
  next.forEach((c, i) => {
    if (c?.id === 'generator') adjust(i, {}, {})
  })
  const previous = power(before)
  const current = power(next)
  next.forEach((c, i) => {
    if (c && rooms[c.id].max > 1 && c.id !== 'generator' && c.id !== 'surgeon') adjust(i, previous, current)
  })
  next.forEach((c, i) => {
    if (c?.id === 'surgeon') adjust(i, previous, current)
  })
  return next
}

function withCard(board, i, card) {
  const b = board.slice()
  b[i] = card
  return b
}

function barracksConversion(board, i, card) {
  if (card.id === 'garrison') {
    const id = has(board, i, 'spymaster') ? 'legion' : has(board, i, 'synth') ? 'transcendent' : null
    return id ? withCard(board, i, { ...card, id, t: 2 }) : null
  }
  if (card.id !== 'synth' && card.id !== 'spymaster') return null
  const id = card.id === 'synth' ? 'transcendent' : 'legion'
  let next = null
  for (const j of adj[i]) {
    const room = board[j]
    if (room?.id !== 'garrison' && !(card.id === 'synth' && room?.id === 'legion')) continue
    next ??= withCard(board, i, card)
    next[j] = { ...room, id, t: 2 }
  }
  return next
}

export function place(board, i, card, cap = 3) {
  const b = barracksConversion(board, i, card) ?? withCard(board, i, card)
  const local = [i, ...adj[i]].filter((j) => b[j])
  function raise(j, counts) {
    const c = b[j]
    const t = supportedTier(b, j, counts, cap)
    if (t <= c.t) return
    b[j] = { ...c, t }
    if (c.id === 'synth') for (const k of adj[j]) if (b[k]?.id === 'surgeon') raise(k, counts)
  }
  for (const j of local) {
    raise(j, {})
    if (j === i || b[j].id === board[j].id) continue
    for (const k of adj[j]) {
      if (b[k] && rooms[b[k].id].upgrades.includes(b[j].id)) raise(k, {})
    }
  }
  if (b.some((c) => c?.id === 'generator')) {
    const counts = power(b)
    b.forEach((c, j) => {
      if (c) raise(j, counts)
    })
  }
  return b
}
export function options(b, active) {
  const result = new Map()
  if (!b[76]) result.set(76, [])
  for (const p of active)
    for (const i of adj[p])
      if (!b[i] && !result.has(i))
        result.set(
          i,
          adj[i].filter((j) => active.has(j)),
        )
  return result
}
export function growthTiles(board, active) {
  const open = new Set()
  for (const [i, near] of options(board, active)) {
    if (possibleDraws.some((c) => eligible(board, i, c, near, active))) open.add(i)
  }
  return open
}

export function blocksGrowth(board, open) {
  if (!open.size) return false
  for (const i of open) if (!board[i]) return false
  return !growthTiles(board, reachable(board)).size
}

function canKeepGrowing({ b, active, policy, rules }) {
  if (!policy) return true
  for (const [i, near] of options(b, active)) {
    if (possibleDraws.some((c) => eligible(b, i, c, near, active))) return true
  }
  const projected = afterRun(b, rules, active)
  return projected.changes.length && growthTiles(projected.board, reachable(projected.board)).size > 0
}

function moves(state, cards, limit, farm) {
  const route = !farm
  const { b, active, policy, rules } = state
  const boss = policy?.seekConsole ? b.findIndex((c) => c?.id === 'architect') : -1
  const royal = b.findIndex((c) => c?.id === 'access')
  const frontier = options(b, active)
  const seen = new Set()
  const candidates = []
  for (const index of state.remaining) {
    const card = cards[index],
      key = card.id + card.mask + card.t
    if (seen.has(key)) continue
    seen.add(key)
    const choices = []
    for (const [i, near] of frontier) {
      if (!eligible(b, i, card, near, active)) continue
      const degree = near.filter((j) => connects(card, b[j], i, j)).length
      const onward = adj[i].filter((j) => !b[j]).length
      const end = near.some((j) => connects(card, b[j], i, j) && linked(b, j).length + Number(j === 76) <= 1)
      const join = adj[i].some((j) =>
        !active.has(j) && needsConnection(b[j]) && (!state.snake || state.snake.repair.get(j) === 0) &&
        connects(card, b[j], i, j),
      )
      const loot = adj[i].reduce((sum, j) => sum + (active.has(j) ? 0 : rewardWorth(b[j], rules?.omen)), 0)
      const unlocksConsole = !active.has(boss) && adj[i].includes(boss)
      const bridge = unlocksConsole || join || loot > 0 || (!active.has(royal) && adj[i].includes(royal))
      const upgrades = near.filter(
        (j) => rooms[b[j].id].upgrades.includes(card.id) || rooms[card.id].upgrades.includes(b[j].id),
      ).length
      const fit =
        rules.smithies && forgeRooms.has(card.id)
          ? near.reduce((bonus, j) => {
              if (b[j].id === 'smithy' && card.id === 'golem') return bonus + 25
              if (card.id === 'smithy' && b[j].id === 'golem') return bonus + 25
              if (card.id === 'smithy' && b[j].id === 'path') return bonus + 6
              return bonus
            }, 0)
          : 0
      const rank =
        fit + loot + upgrades * 4 + Number(end) * 3 + Number(bridge) * 10 + onward - (degree - 1) * 2
      const tail = state.moves.at(-1)?.i
      const continues = tail !== undefined && near.includes(tail) && connects(card, b[tail], i, tail)
      const chain = snakeFit(state.snake, b, active, card, i, end, near, join)
      if (!Number.isFinite(chain)) continue
      const bends =
        chain +
        (route && !state.snake ? (continues ? 22 : 0) + (end ? 12 : 0) - Math.max(0, degree - 1) * 48 : 0)
      choices.push({ i, rank: rank + bends, degree, end, onward, join, bridge, bends, upgrades })
    }
    choices.sort((a, b) => b.rank - a.rank)
    for (const { i, degree, end, onward, join, bridge, bends, upgrades } of choices.slice(0, limit)) {
      const next = place(b, i, card, rules.cap)
      const access = reachable(next)
      if ((route || state.remaining.length === 1) && royalAtRisk(next, access)) continue
      if (!access.has(i) || access.size <= active.size || [...active].some((j) => !access.has(j))) continue
      const score = lastingValue(next, access, rules)
      const path = card.id === 'path'
      const sidePath =
        path &&
        degree === 1 &&
        !end &&
        policy?.buffers &&
        policy.expandPaths &&
        !bridge &&
        active.size + 1 <= policy.pathLimit
      const growth =
        rules.smithies && (path || forgeRooms.has(card.id))
          ? onward
            ? 2
            : 0
          : sidePath
            ? 0
            : (end ? (policy?.maintenance ? 1 : 3) : -5) + (onward ? 1 : -3) - Math.max(0, degree - 1) * 15
      const penalty = sidePath
        ? 6
        : path && policy && (!policy.expandPaths || active.size >= policy.pathLimit) && !bridge
          ? 18
          : path
            ? end && onward && degree <= 1
              ? 7
              : 12
            : 2
      const stored = state.stored + Number(!!card.source)
      const repair = join || (degree === 1 && end && upgrades > 0)
      const reserve = card.source ? (7 + policy.time + (repair ? 0 : policy.buffers ? 7 : 0)) * stored : 0
      const remainingCost = farm ? effort(next, access, farm, policy) : 0
      const blocksPath =
        policy?.keepOpen &&
        !hasPathOpening(next, access) &&
        (access.size <= farm.target || forecast(next, farm, access).count < farm.target)
      const opensAtziri =
        access.has(royal) && access.has(atziriDoor) && !(active.has(royal) && active.has(atziriDoor))
      const unlock = !active.has(boss) && access.has(boss)
      const incidental =
        rules.smithies && !forgeRooms.has(card.id) && !bridge && !(policy?.buffers && !card.source && !end)
      const filler = !unlock && !path && !join && (score <= state.modifiers || incidental) && !opensAtziri
      const extra =
        state.extra -
        (filler ? 10 : 0) +
        growth +
        bends -
        penalty +
        (unlock ? 14 : 0) +
        (join || opensAtziri ? 5 : 0) -
        reserve -
        (card.id === 'spymaster' && b.some((c) => c?.id === 'spymaster') ? 3 : 0)
      candidates.push({
        b: next,
        active: access,
        remaining: state.remaining.filter((n) => n !== index),
        moves: [...state.moves, { index, i }],
        extra,
        snake: extendChain(state.snake, next, access),
        reconnected: join && state.snake
          ? [...access].filter((j) => state.snake.repair.get(j) === 0 && !utility.has(next[j].id)).length
          : state.reconnected,
        policy,
        rules,
        stored,
        remainingCost,
        modifiers: score,
        score: score + extra - remainingCost - (blocksPath ? 24 : 0),
      })
    }
  }
  return candidates
}
function keyOf(s) {
  return s.moves
    .map((m) => m.index + '@' + m.i)
    .sort()
    .join()
}
function closesLoop(board, i) {
  const neighbors = linked(board, i)
  if (neighbors.length < 2) return false
  const without = board.slice()
  without[i] = null
  const seen = new Set()
  for (const neighbor of neighbors) {
    if (seen.has(neighbor)) return true
    for (const j of reachable(without, neighbor)) seen.add(j)
  }
  return false
}
function safeChain(state, preview = false) {
  const { snake, b, active, rules } = state
  if (!preservesChain(snake, b)) return false
  if (!snake || preview) return true
  return vulnerableSpies(b, active, rules.cap).every((i) => snake.exposed.includes(i))
}

function growthMove(state, cards, candidates) {
  for (const next of candidates) {
    const { index, i } = next.moves[0]
    const card = cards[index]
    if (card.source || !safeChain(next)) continue
    if (state.snake && next.score < state.score - 10) continue
    if (next.modifiers < state.modifiers || next.remainingCost > state.remainingCost) continue
    if (closesLoop(next.b, i) || !canKeepGrowing(next)) continue
    if (
      next.active.size > state.active.size + 1 &&
      [...next.active].some((j) => !state.active.has(j) && needsConnection(state.b[j]))
    )
      return { ...next, extension: 'reconnect' }
    if (state.rules.smithies && !forgeRooms.has(card.id) && card.id !== 'path') continue
    if (next.modifiers > state.modifiers) return { ...next, extension: 'bonus' }
    if (
      card.id === 'path' &&
      state.policy.expandPaths &&
      adj[i].some((j) => !next.b[j] && adj[j].every((k) => !state.b[k]))
    )
      return { ...next, extension: 'space' }
  }
}
function searchStart(board, cards, farm, rules, goal = farm) {
  const active = reachable(board)
  const modifiers = lastingValue(board, active, rules)
  const policy = farm ? priorities(board, active, farm, rules) : null
  const chain = goal ? snakeProfile(board, active, goal, rules, cards) : null
  const snake = chain && { ...chain, adaptive: chain.adaptive || !chain.plan.forges }
  if (snake) snake.exposed = vulnerableSpies(board, active, rules.cap)
  if (snake && policy && !snake.adaptive) policy.seekConsole = snake.relocating
  const remainingCost = farm ? effort(board, active, farm, policy) : 0
  return {
    b: board,
    active,
    remaining: cards.flatMap((card, i) => (offered.includes(card.id) ? [i] : [])),
    moves: [],
    snake,
    extra: 0,
    policy,
    rules,
    stored: 0,
    remainingCost,
    modifiers,
    score: modifiers - remainingCost,
  }
}
function diverseHands(choices, width) {
  const hands = new Set()
  const leaders = []
  const rest = []
  for (const choice of choices) {
    const hand = choice.remaining.join()
    if (hands.has(hand) || leaders.length >= width / 2) rest.push(choice)
    else {
      hands.add(hand)
      leaders.push(choice)
    }
  }
  return leaders.concat(rest.slice(0, width - leaders.length))
}

function comparePlans(a, b) {
  return (b.snake?.restored ?? 0) - (a.snake?.restored ?? 0) ||
    (b.reconnected ?? 0) - (a.reconnected ?? 0) || b.score - a.score
}

function search(board, cards, width, depth, farm, rules, goal = farm) {
  const route = !farm
  let best = searchStart(board, cards, farm, rules, goal)
  const diversify = farm && (rules.smithies || best.policy.keepOpen)
  let beam = [best]
  for (let d = 0; d < depth; d++) {
    const next = beam.flatMap((s) => moves(s, cards, route ? 3 : 7, farm)).sort(comparePlans)
    if (!next.length) break
    const seen = new Set()
    beam = []
    for (const s of next) {
      const k = keyOf(s)
      if (seen.has(k)) continue
      seen.add(k)
      beam.push(s)
      if (beam.length === (diversify ? width * 5 : width)) break
    }
    if (diversify) beam = diverseHands(beam, width)
    const safe = next.find(
      (s) =>
        comparePlans(s, best) < 0 &&
        !royalAtRisk(s.b, s.active) &&
        safeChain(s, route) &&
        canKeepGrowing(s),
    )
    if (safe) best = safe
  }
  return best
}
export function turnCards(hand, inventory, reserve) {
  const cards = hand.slice()
  const saved = { ...reserve }
  inventory.forEach((item, n) => {
    if (!item.startsWith('add:')) return
    const id = item.slice(4)
    if (saved[id] > 0) saved[id]--
    else if (medallionRooms.includes(id)) cards.push({ ...tile(id), source: n + 1 })
  })
  return cards
}
function upgradeOrder(room) {
  if (room.id === 'generator') return 0
  if (room.id === 'synth' || room.id === 'sacrifice') return 1
  return 2
}

function applyUpgrade(board, i, cap) {
  const next = board.slice()
  next[i] = { ...board[i], t: board[i].t + 1, upgraded: true }
  return upgradeOrder(board[i]) < 2 ? adjustTiers(board, next, cap) : next
}

function upgradeTarget(board, active, rules, spies, chain) {
  const { cap } = rules
  const farmingValue = (layout) => farmValue(layout, active, rules)
  const base = farmingValue(board)
  let best
  for (const i of active) {
    const c = board[i]
    if (c.upgraded || c.locked || spies.includes(i) || c.t >= Math.min(cap, rooms[c.id].max)) continue
    if (rules.smithies && c.id === 'smithy' && c.t < 2) continue
    if (rules.layout && !isMatch(rules.layout[i], c)) continue
    if (chain && c.id === 'alchemy' && c.t === 2 && (chain.core.has(i) || linked(board, i).length > 1))
      continue
    const next = applyUpgrade(board, i, cap)
    if (
      rules.smithies &&
      c.id !== 'smithy' &&
      ![...active].some((j) => next[j].id === 'smithy' && next[j].t > board[j].t)
    )
      continue
    const gain = farmingValue(next) - base
    if (gain <= 0) continue
    const tierFour = next[i].t === 4
    if (
      !best ||
      (rules.smithies
        ? gain > best.gain
        : (tierFour && !best.tierFour) || (tierFour === best.tierFour && gain > best.gain))
    )
      best = { i, tierFour, gain }
  }
  return best?.i
}

export function roomToRaise(board, farm, rules) {
  const marked = markSpentUpgrades(board)
  const active = reachable(marked)
  const spies = vulnerableSpies(marked, active, rules.cap)
  return upgradeTarget(marked, active, rules, spies, snakeProfile(marked, active, farm, rules))
}

function planUpgrades(board, active, inventory, rules, spies, chain) {
  const { cap } = rules
  const copies = inventory.flatMap((item, n) => (item === 'upgrade' ? [n] : []))
  let layout = board
  let targets = []
  while (targets.length < copies.length) {
    const pick = upgradeTarget(layout, active, rules, spies, chain)
    if (pick === undefined) break
    const order = [...targets, pick].sort((a, b) => upgradeOrder(board[a]) - upgradeOrder(board[b]))
    layout = board
    targets = []
    for (const i of order) {
      if (layout[i].t >= cap) continue
      layout = applyUpgrade(layout, i, cap)
      targets.push(i)
    }
  }
  return { layout, spend: targets.map((i, k) => ({ i, n: copies[k] })) }
}

export const possibleDraws = offered.map((id) => tile(id))
export const roomCards = medallionRooms.map((id) => tile(id))

export function roomGains(board, farm, rules) {
  const start = searchStart(board, roomCards, farm, rules)
  return moves(start, roomCards, board.length, farm)
    .filter((next) => !royalAtRisk(next.b, next.active) && safeChain(next) && canKeepGrowing(next))
    .map(({ moves: [{ index, i }], modifiers }) => ({ id: roomCards[index].id, i, gain: modifiers - start.modifiers }))
}

function farmReroll(best, hand, inventory, farm, rules) {
  if (rules.skipReroll) return false
  const copies = inventory.filter((item) => item === 'reroll').length
  const left = best.remaining.filter((index) => index < hand.length)
  if (!copies || !left.length) return false
  const { b, active } = best
  const { count } = forecast(b, farm, active)
  const repairs = disconnected(b, active).length
  const draw = searchStart(b, possibleDraws, farm, rules)
  const useful = new Set()
  for (const next of moves(draw, possibleDraws, 7, farm)) {
    if (royalAtRisk(next.b, next.active) || !safeChain(next) || !canKeepGrowing(next))
      continue
    const id = possibleDraws[next.moves[0].index].id
    if (repairs && disconnected(next.b, next.active).length < repairs && next.modifiers >= draw.modifiers)
      return true
    if (next.score <= draw.score) continue
    if (draw.snake && next.score - draw.score >= 40) return true
    if (rewardValue(next.b, next.active, rules) > rewardValue(b, active, rules)) return true
    if (rules.smithies && forgeRooms.has(id) && next.modifiers - draw.modifiers >= 20) return true
    if (id === 'path' || next.modifiers <= draw.modifiers) continue
    if (count >= farm.target && next.score - draw.score < 10) continue
    useful.add(id)
  }
  return (
    useful.size > 0 &&
    (left.length > 1 ||
      hand.length === left.length ||
      left.some((i) => hand[i].id === 'path') ||
      copies > 1 ||
      inventory.length === 6 ||
      count + left.length >= farm.target ||
      useful.size >= possibleDraws.length / 2)
  )
}

const runsAhead = 3
const leastGain = { drawn: 1, stored: 5 }

function forgeStakes({ b, active }, rules) {
  const value = farmValue(b, active, rules)
  const stakes = new Map()
  for (const i of active) {
    if (!forgeRooms.has(b[i].id)) continue
    const without = b.slice()
    without[i] = null
    const next = adjustTiers(b, without, rules.cap)
    stakes.set(i, value - farmValue(next, reachable(next), rules))
  }
  return stakes
}

function forgeRisk({ b, active }, stakes) {
  const loose = looseTiles(b, active)
  const atStake = loose.reduce((sum, i) => sum + (stakes.get(i) ?? 0), 0)
  return atStake && atStake * Math.min(1, (active.size * lossRate) / loose.length)
}

const openTiles = 2
function crowdsForges(before, after) {
  return Object.keys(forgeSupply).some((id) => {
    const spots = ({ b, active }) =>
      [...options(b, active)].filter(([i, near]) => eligible(b, i, tile(id), near, active)).length
    return spots(after) < Math.min(openTiles, spots(before))
  })
}

function shelterForges(state, cards, rules) {
  const stakes = forgeStakes(state, rules)
  const boss = state.b.findIndex((c) => c?.id === 'architect')
  const outlook = (s) => farmValue(s.b, s.active, rules) - runsAhead * forgeRisk(s, stakes)
  const idle = (n) => !cards[n].source || !forgeSupply[cards[n].id]
  function shelter(best) {
    const now = outlook(best)
    let most = 0
    let pick
    const seen = new Set()
    for (const n of best.remaining) {
      const key = cards[n].id + cards[n].mask
      if (!idle(n) || seen.has(key)) continue
      seen.add(key)
      for (const [i, near] of options(best.b, best.active)) {
        if (!eligible(best.b, i, cards[n], near, best.active)) continue
        const b = place(best.b, i, cards[n], rules.cap)
        const active = reachable(b)
        if (active.has(boss) !== best.active.has(boss) || royalAtRisk(b, active)) continue
        if (!active.has(i) || [...best.active].some((j) => !active.has(j) || b[j].id !== best.b[j].id)) continue
        const next = { ...best, b, active, moves: [...best.moves, { index: n, i }] }
        const gain = outlook(next) - now - (cards[n].source ? leastGain.stored : leastGain.drawn)
        if (gain <= most || crowdsForges(best, next) || !canKeepGrowing(next)) continue
        most = gain
        pick = { ...next, remaining: best.remaining.filter((m) => m !== n) }
      }
    }
    return pick ? shelter(pick) : best
  }
  return stakes.size ? shelter(state) : state
}

export function solve(board, hand, inventory, farm = defaultFarm, rules = atlasRules()) {
  const cards = turnCards(hand, inventory)
  let best = search(board, cards, rules.smithies ? 26 : 14, cards.length, farm, rules)
  let noPlacement = false
  let reroll
  if (hand.some((c) => offered.includes(c.id)) && !best.moves.length) {
    const choices = moves(best, cards, board.length, farm)
      .filter((s) => !royalAtRisk(s.b, s.active))
      .sort((a, b) => b.score - a.score)
    noPlacement =
      !choices.length &&
      (!best.snake ||
        !moves({ ...best, snake: null }, cards, board.length, farm).some((s) => !royalAtRisk(s.b, s.active)))
    if (!best.policy.maintenance) {
      const extension = growthMove(best, cards, choices)
      if (extension?.extension === 'space' && farmReroll(best, hand, inventory, farm, rules)) reroll = true
      else best = extension ?? best
    }
  }
  reroll ??= farmReroll(best, hand, inventory, farm, rules)
  if (reroll && best.moves.length && best.moves.every((m) => cards[m.index].source)) {
    const original = searchStart(board, cards, farm, rules)
    if (farmReroll(original, hand, inventory, farm, rules)) best = original
  }
  if (rules.smithies && !reroll) best = shelterForges(best, cards, rules)
  const placed = best.b.slice()
  const spend = []
  for (const { index, i } of best.moves) {
    const c = cards[index]
    if (c.source) spend.push({ n: c.source - 1, i })
    placed[i] = tile(placed[i].id, placed[i].t, placed[i].mask)
  }
  const plan = {
    board: placed,
    cards,
    moves: best.moves,
    noPlacement,
    extension: best.extension,
    skipped: best.remaining.filter((i) => i < hand.length),
    reroll,
    spend,
  }
  return plan.reroll ? plan : finishPlacements(plan, inventory, farm, rules)
}

export function finishPlacements(plan, inventory, farm, rules) {
  const placed = plan.board.slice()
  const active = reachable(placed)
  const policy = priorities(placed, active, farm, rules)
  const spies = vulnerableSpies(placed, active, rules.cap)
  const chain = snakeProfile(placed, active, farm, rules)
  const { layout: boardAfter, spend: upgrades } = planUpgrades(placed, active, inventory, rules, spies, chain)
  const spend = [...plan.spend, ...upgrades]
  for (const [n, item] of inventory.entries()) {
    if (item !== 'lock') continue
    let gain = 10 + 3 / farm.crystals
    let pick
    const base = farmValue(boardAfter, active, rules)
    for (const i of active) {
      const c = boardAfter[i]
      if (utility.has(c.id) || c.locked || c.upgraded) continue
      if (rules.layout && !isMatch(rules.layout[i], c)) continue
      const protection = linked(boardAfter, i).length === 1 && policy.buffers ? 1.6 : 1
      const removed = boardAfter.slice()
      resolveLosses(removed, [i])
      const reduced = adjustTiers(boardAfter, removed, rules.cap)
      const delta = protection * (base - farmValue(reduced, reachable(reduced), rules))
      const saving =
        delta +
        (spies.includes(i) ? 6 * c.t : 0) +
        (chain?.core.has(i) && !chain.adaptive && linked(boardAfter, i).length === 1 ? 24 : 0)
      if (saving > gain) {
        pick = i
        gain = saving
      }
    }
    if (pick === undefined) break
    boardAfter[pick] = { ...boardAfter[pick], locked: true }
    spend.push({ n, i: pick })
  }
  return { ...plan, board: boardAfter, reroll: false, spend }
}
export function future(board, farm = defaultFarm, options = atlasRules()) {
  let b = afterRun(board, options).board
  const { fullAtlas, cap, retention, smithies, snake, omen } = options
  const rules = { fullAtlas, cap, retention, smithies, snake, ...(omen ? { omen } : {}) }
  const steps = []
  const cards = [
    'garrison',
    'spymaster',
    'armoury',
    'commander',
    'alchemy',
    'thaumaturge',
    'corruption',
    'smithy',
    'sacrifice',
    'golem',
    'vault',
    ...(smithies || rules.snake ? ['generator'] : []),
    'synth',
    'path',
  ].map((id) => tile(id))
  for (let n = 0; n < board.length; n++) {
    if (forecast(b, farm).count >= farm.target) break
    const next = search(b, cards, 3, rules.snake ? 1 : 2, null, rules, farm)
    if (!next.moves.length) break
    const m = next.moves[0]
    b = place(b, m.i, cards[m.index], rules.cap)
    steps.push({ ...m, card: cards[m.index] })
  }
  return { board: b, steps }
}
export function sacrificePlan(board, targets, cap = 3, rules = {}, farm = defaultFarm) {
  const altar = board.findIndex((c) => c?.id === 'sacrifice' && c.t < 3)
  const active = reachable(board)
  let best = { board, moves: [] }
  if (altar < 0) return best
  const chain = farm && snakeProfile(board, active, farm, rules)
  let score = farmValue(board, active, rules)
  for (const i of targets) {
    const c = board[i]
    if (!c || c.locked || i === 76 || (utility.has(c.id) && (c.id !== 'path' || c.converted)) || i === altar)
      continue
    const retire = obsoletePath(chain, i)
    if ((chain?.core.has(i) && !chain.adaptive) || isMatch(rules.layout?.[i], c)) continue
    if (c.id === 'path' && !retire && (chain?.helper.has(i) || chain?.toBoss.has(i))) continue
    const copy = board.slice()
    copy[i] = null
    const next = place(adjustTiers(board, copy, cap), altar, { ...board[altar], t: board[altar].t + 1 }, cap)
    const connected = reachable(next)
    if (
      !connected.has(altar) ||
      [...active].some((j) => j !== i && !connected.has(j)) ||
      royalAtRisk(next, connected)
    )
      continue
    const clearsRoute = rules.layout?.[i] || (c.id === 'path' && (
      retire || chain?.pathBlocks.includes(i) || extendChain(chain, next, connected)?.restored
    ))
    const gain = farmValue(next, connected, rules) + (clearsRoute ? 20 : 0)
    if (gain > score) {
      best = { board: next, moves: [{ i, card: tile('sacrificial'), index: 0 }] }
      score = gain
    }
  }
  return best
}
