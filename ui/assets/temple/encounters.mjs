// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Upstream: https://github.com/HonorCodes/a-temple-solver (modified for Omen PoE 2 1.0.1)

import { bossRoute } from './rush.mjs'
import { reservedSlot } from './snake.mjs'
import { restricted, biomes } from './rooms.mjs'
import { layoutOf, layoutStatus } from './target.mjs'
import {
  afterRun,
  atlasRules,
  defaultFarm,
  atziriDoor,
  royalAtRisk,
  reachable,
  tile,
  adj,
  growthTiles,
  blocksGrowth,
  snakeProfile,
  sacrificePlan,
  rewardWorth,
} from './engine.mjs'

export function chamber(board, active = reachable(board)) {
  return board.findIndex((c, i) => c?.id === 'sacrifice' && c.t < 3 && active.has(i))
}
export const architect = (board) => board.findIndex((c) => c?.id === 'architect')
export const newEncounter = (kind, atlasReady) => ({
  kind,
  area: '75+',
  secrets: atlasReady,
  cards: kind === 'altar' ? [{ id: 'sacrificial' }] : [],
  tiles: [],
  review: false,
})

export function canUseConsole({ board, run, rush, redraw, consoleUsed }) {
  return !redraw && !consoleUsed && (!!run || !rush || !board.some((c) => c?.id === 'access'))
}

export function pool(board, event) {
  if (event.kind !== 'console') return []
  if (!event.coldPaste && !reachable(board).has(architect(board))) return []
  if (event.area === 'Present') return ['reward', 'augments', 'uniques']
  return restricted.filter((id) => {
    if (biomes.includes(id)) return event.secrets
    if (id === 'access') return event.area === '75+' && !board.some((c) => c?.id === id)
    return true
  })
}

export function canMark(board, kind, i) {
  if (!Number.isInteger(i) || i < 0 || i >= board.length || i === 76) return false
  const c = board[i]
  if (kind === 'console') return !c
  return (
    !!c &&
    !c.locked &&
    !c.converted &&
    !['architect', 'sacrifice', 'sacrificial', ...restricted].includes(c.id)
  )
}

export function restoreEncounter(board, event) {
  if (
    !event ||
    !['console', 'altar'].includes(event.kind) ||
    !Array.isArray(event.cards) ||
    event.cards.length > 12
  )
    return null
  const next = newEncounter(event.kind, event.secrets === true)
  if (event.coldPaste === true) next.coldPaste = true
  if (['Present', 'Below 75', '75+'].includes(event.area)) next.area = event.area
  const allowed = pool(board, next)
  if (event.kind === 'altar') {
    if (chamber(board) < 0 || event.cards.length !== 1 || event.cards[0]?.id !== 'sacrificial') return null
  } else if (
    !allowed.length ||
    event.cards.some((c) => !allowed.includes(c?.id)) ||
    event.cards.filter((c) => c.id === 'access').length > 1
  )
    return null
  const groups = event.tiles === undefined ? event.cards.map((c) => c.tiles) : [event.tiles]
  if (
    groups.some(
      (tiles) =>
        !Array.isArray(tiles) || tiles.length > 81 || !tiles.every((i) => canMark(board, event.kind, i)),
    )
  )
    return null
  next.cards = event.cards.map(({ id }) => ({ id }))
  next.tiles = [...new Set(groups.flat())]
  next.review = event.review === true && !!next.cards.length && !!next.tiles.length && groups.length === 1
  if (next.kind === 'console' && Array.isArray(event.picks)) {
    const picks = [...new Set(event.picks.filter((i) => Number.isInteger(i) && next.cards[i]))]
    if (picks.length) next.picks = picks
  }
  return next
}

function rushRewards(board, projected, cards, open, omen) {
  const royal = cards.find((c) => c.card.id === 'access')
  if (!royal && !projected.some((c) => c?.id === 'access')) return { moves: [] }
  let plans = [{ board, projected, moves: [], route: bossRoute(projected), unsafe: royalAtRisk(projected) }]
  const ordered = royal ? [royal, ...cards.filter((c) => c !== royal)] : cards
  for (const entry of ordered) {
    const choices = entry === royal ? [] : plans.slice()
    const seen = new Set()
    const { card, index } = entry
    for (const plan of plans) {
      if (entry !== royal && plan.route.ready && !plan.unsafe) continue
      for (const i of entry.choices) {
        if (plan.board[i]) continue
        const moves = [...plan.moves, { index, card, i }]
        const key =
          moves[0].i +
          ':' +
          moves
            .slice(1)
            .map((m) => m.i)
            .sort()
            .join()
        if (seen.has(key)) continue
        seen.add(key)
        const current = plan.board.slice()
        const after = plan.projected.slice()
        current[i] = after[i] = card
        const route = bossRoute(after)
        if (!route.tiles.length || (!route.ready && blocksGrowth(after, open))) continue
        const unsafe = royalAtRisk(current) || royalAtRisk(after)
        choices.push({ board: current, projected: after, moves, route, unsafe })
      }
    }
    choices.sort(
      (a, b) =>
        a.route.steps - b.route.steps ||
        Number(a.route.detour) - Number(b.route.detour) ||
        a.moves.length - b.moves.length ||
        a.route.cost - b.route.cost ||
        Number(b.route.target === atziriDoor) - Number(a.route.target === atziriDoor),
    )
    const safe = choices.filter((p) => !p.unsafe).slice(0, 24)
    const provisional = choices.filter((p) => p.unsafe).slice(0, 24)
    plans = safe.concat(provisional)
  }
  const best = plans.find((p) => !p.unsafe && p.route.tiles.length)
  if (!best) return { moves: [], noSafeSlot: !!royal }
  const moves = best.moves.slice()
  const isValuableRush = (card) =>
    omen ? card.id !== 'access' && rewardWorth(card, omen) >= 16 : ['reward', 'gems'].includes(card.id)
  for (const { index, card, choices } of cards) {
    if (!isValuableRush(card) || moves.some((m) => m.index === index)) continue
    for (const i of choices) {
      if (moves.some((m) => m.i === i) || !adj[i].some((j) => best.route.tiles.includes(j))) continue
      const candidate = [...moves, { index, card, i }]
      const after = withRewards(projected, candidate)
      if (!reachable(after).has(i) || blocksGrowth(after, open)) continue
      if (royalAtRisk(withRewards(board, candidate)) || royalAtRisk(after)) continue
      const route = bossRoute(after)
      if (route.cost > best.route.cost || routeGaps(route) > routeGaps(best.route)) continue
      moves.push({ index, card, i })
      break
    }
  }
  return { moves }
}

function withRewards(layout, moves) {
  const next = layout.slice()
  for (const { i, card } of moves) next[i] = card
  return next
}

function farmRewards(board, projected, cards, open) {
  const key = cards.find((entry) => entry.card.id === 'access')
  const safe = (moves) => {
    const next = withRewards(projected, moves)
    return !royalAtRisk(withRewards(board, moves)) && !royalAtRisk(next) && !blocksGrowth(next, open)
  }
  let best = []
  let bestScore = 0
  for (const reserved of [...(key?.choices ?? []), undefined]) {
    const moves = []
    if (reserved !== undefined) moves.push({ i: reserved, index: key.index, card: key.card })
    for (const { index, card, choices } of cards) {
      if (card.id === 'access') continue
      const next = withRewards(projected, moves)
      const active = reachable(next)
      for (const i of choices) {
        if (next[i] || !adj[i].some((j) => active.has(j) || (!next[j] && open.has(j)))) continue
        const move = { index, card, i }
        if (safe([...moves, move])) {
          moves.push(move)
          break
        }
      }
    }
    if (!safe(moves)) continue
    const score = cards.reduce((n, entry) => n * 2 + Number(moves.some((m) => m.index === entry.index)), 0)
    if (score > bestScore) {
      best = moves
      bestScore = score
    }
    if (best.length === cards.length) break
  }
  return { moves: cards.flatMap((entry) => best.filter((m) => m.index === entry.index)) }
}

function routeGaps(route) {
  return route.tiles.length ? route.gaps.length + Number(route.detour) : Infinity
}

function slotRank(i, replaced, active, open, next, omen) {
  if (replaced) {
    if (omen) return rewardWorth(replaced.card, omen) >= 32 ? 4 : 3
    return replaced.card.id === 'reward' ? 4 : 3
  }
  if (adj[i].some((j) => active.has(j))) return 0
  return adj[i].some((j) => open.has(j) && !next[j]) ? 1 : 2
}

function optionalSlot(board, projected, moves, open, entry, omen) {
  const next = withRewards(projected, moves)
  const active = reachable(next)
  const route = next.some((c) => c?.id === 'access') ? bossRoute(next) : null
  let best
  for (const i of entry.choices) {
    const replaced = moves.find((m) => m.i === i)
    if (replaced && (replaced.card.id === 'access' || replaced.optional)) continue
    const after = next.slice()
    after[i] = entry.card
    const current = withRewards(board, moves)
    current[i] = entry.card
    if (royalAtRisk(current) || royalAtRisk(after) || blocksGrowth(after, open)) continue
    const gaps = route ? routeGaps(bossRoute(after)) : 0
    if (route && (!Number.isFinite(gaps) || gaps > routeGaps(route))) continue
    const rank = slotRank(i, replaced, active, open, next, omen)
    if (!best || gaps < best.gaps || (gaps === best.gaps && rank < best.rank))
      best = { i, gaps, rank, replaces: replaced?.card.id }
  }
  return best
}

function royalChoice(board, projected, moves, cards, open, key) {
  const chosen = moves.filter((m) => m.optional)
  const layout = withRewards(projected, chosen)
  const automatic = cards.filter((c) => moves.some((m) => !m.optional && m.index === c.index))
  const candidates = [key, ...automatic].map((c) => ({
    ...c,
    choices: c.choices.filter((i) => !layout[i]),
  }))
  const planned = farmRewards(withRewards(board, chosen), layout, candidates, open).moves
  const placement = planned.find((m) => m.index === key.index)
  if (!placement) return
  const replaced = automatic.find((c) => !planned.some((m) => m.index === c.index))
  return {
    i: placement.i,
    replaces: replaced?.card.id,
    keep: [...planned.filter((m) => m !== placement), ...chosen],
  }
}

function optionalRewards(board, projected, base, cards, picks, open, optionalKey, omen) {
  let moves = base.moves
  function suggestions() {
    const remaining = cards.filter((c) => !moves.some((m) => m.index === c.index))
    const normal = remaining.find((c) => c.card.id !== 'access')
    const slot = normal && optionalSlot(board, projected, moves, open, normal, omen)
    return remaining.flatMap((entry) => {
      const { card, index } = entry
      const choice =
        card.id === 'access' ? optionalKey && royalChoice(board, projected, moves, cards, open, entry) : slot
      if (!choice || choice.replaces === card.id) return []
      const move = {
        index,
        i: choice.i,
        card: { ...card, wanted: true },
        optional: true,
        replaces: choice.replaces,
      }
      return [{ move, keep: choice.keep ?? moves.filter((m) => m.i !== choice.i) }]
    })
  }
  let optional = suggestions()
  for (const index of picks) {
    const choice = optional.find((c) => c.move.index === index)
    if (!choice) continue
    moves = choice.keep.concat(choice.move)
    optional = suggestions()
  }
  return { ...base, board: withRewards(board, moves), moves, optional: optional.map((c) => c.move) }
}

export function planEncounter(state) {
  const { board, encounter, atlasReady, rush, recovering, farm } = state
  const rules = { ...atlasRules(recovering ? { ...state, rush: false } : state), layout: layoutOf(state) }
  const farmAltar = recovering && encounter.kind === 'altar'
  return encounterPlan(board, encounter, atlasReady, rush && !farmAltar, rules, farm)
}

export function encounterPlan(
  board,
  event,
  atlasReady,
  rush = false,
  rules = atlasRules({ atlasReady }),
  farm = defaultFarm,
) {
  if (event.kind === 'altar') return sacrificePlan(board, event.tiles, rules.cap, rules, rush ? null : farm)
  const allowed = pool(board, event)
  const slots = [...new Set(event.tiles)].filter((i) => canMark(board, 'console', i))
  const projected = afterRun(board, { ...rules, architectDefeated: event.area !== 'Present' }).board
  const active = reachable(projected)
  const open = growthTiles(projected, active)
  const chain = snakeProfile(projected, active, farm, rules)
  const kept = rules.layout && layoutStatus(projected, rules.layout)
  const omen = rules?.omen
  const priority = !omen
    ? atlasReady
      ? ['reward', 'gems', 'access']
      : ['access', 'reward', 'gems']
    : (() => {
        const valuable = restricted
          .filter((id) => id !== 'access' && rewardWorth(tile(id), omen) >= 16)
          .sort((a, b) => rewardWorth(tile(b), omen) - rewardWorth(tile(a), omen))
        return atlasReady ? [...valuable, 'access'] : ['access', ...valuable]
      })()
  const rank = (id) => (priority.includes(id) ? priority.indexOf(id) : priority.length)
  const cards = event.cards
    .flatMap(({ id }, index) => {
      if (!allowed.includes(id) || (id === 'access' && event.cards.findIndex((c) => c.id === id) !== index))
        return []
      const score = (i) => {
        const near = adj[i].filter((j) => active.has(j))
        return (
          (reservedSlot(chain, i) || kept?.landing.has(i) || rules.layout?.[i] ? -60 : 0) +
          (id === 'access' && i === atziriDoor ? 120 : 0) +
          (near.length ? 100 - near.length : 0) +
          (id === 'access' ? 12 - Math.floor(i / 9) - Math.abs((i % 9) - 4) : 0)
        )
      }
      const choices = slots.slice().sort((a, b) => score(b) - score(a))
      return [{ index, card: tile(id), choices }]
    })
    .sort((a, b) => rank(a.card.id) - rank(b.card.id))
  const optionalKey = atlasReady && !rush
  const base = rush
    ? rushRewards(
        board,
        projected,
        cards.filter((c) => c.card.id !== 'uniques' || (omen && rewardWorth(c.card, omen) >= 16)),
        open,
        omen,
      )
    : farmRewards(
        board,
        projected,
        cards.filter((c) => priority.includes(c.card.id) && !(optionalKey && c.card.id === 'access')),
        open,
      )
  return optionalRewards(board, projected, base, cards, event.picks ?? [], open, optionalKey, omen)
}
