// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Upstream: https://github.com/HonorCodes/a-temple-solver (modified for Omen PoE 2 1.0.1)

import {
  adj,
  afterRun,
  atlasRules,
  atziriDoor as door,
  royalAtRisk,
  canExtendFrom,
  connects,
  eligible,
  lootValue,
  rewardValue,
  totals,
  options,
  place,
  reachable,
  tile,
  turnCards,
  defaultFarm,
  farmingReserve,
  finishPlacements,
  layoutFor,
  roomCards,
  markSpentUpgrades,
  possibleDraws,
  solve,
  future,
} from './engine.mjs'
import { offered, restricted } from './rooms.mjs'
import { looseTiles, pathAnchor } from './connections.mjs'

const entrance = 76
const gapCost = 10000
const roomGapCost = 2 * gapCost

function reaches(board, near, far, layered) {
  const i = near % 81
  const j = far % 81
  if (board[i] && board[j]) return connects(board[i], board[j], i, j)
  if (board[i]) return layered && far < 81 ? pathAnchor(board[i]) : canExtendFrom(board[i])
  return !!board[j] || near - i === far - j
}

function distances(board, costs, start, forward = false) {
  const size = costs.length
  const distance = new Float64Array(size).fill(Infinity)
  const parent = new Int16Array(size).fill(-1)
  const settled = new Float64Array(size).fill(-1)
  const queue = []
  for (let n = start; n < size; n += 81) {
    distance[n] = costs[n]
    queue.push(n)
  }
  for (const n of queue) {
    if (settled[n] === distance[n]) continue
    settled[n] = distance[n]
    for (const j of adj[n % 81])
      for (let m = j; m < size; m += 81) {
        const d = distance[n] + costs[m]
        if (d >= distance[m]) continue
        if (!(forward ? reaches(board, n, m, size > 81) : reaches(board, m, n, size > 81))) continue
        distance[m] = d
        parent[m] = n
        queue.push(m)
      }
  }
  return { distance, parent }
}

function canFinishAt(board, i, target, needsDoor) {
  const active = reachable(board)
  const near = adj[i].filter((j) => active.has(j))
  return possibleDraws.some((card) => {
    if (!eligible(board, i, card, near, active)) return false
    const connected = reachable(place(board, i, card))
    return (
      connected.has(target) &&
      (!needsDoor || connected.has(door)) &&
      [...active].every((j) => connected.has(j))
    )
  })
}

export function bossRoute(board) {
  const access = board.findIndex((c) => c?.id === 'access')
  const boss = board.findIndex((c) => c?.id === 'architect')
  const target = access >= 0 ? access : boss
  const stage = access >= 0 ? 'atziri' : boss >= 0 ? 'architect' : 'missing'
  const blocked = { stage, target, tiles: [], gaps: [], steps: Infinity, ready: false, cost: Infinity }
  if (target < 0 || !board[entrance]) return blocked
  const costs = [gapCost, roomGapCost].flatMap((gap) =>
    board.map((c, i) => {
      if (!c) return gap + 1 + (access < 0 && i === door ? 200 : 0)
      if (gap === roomGapCost) return Infinity
      if (i === boss && access >= 0) return 3500
      return c.id === 'path' ? 1 : 15
    }),
  )
  const fields = [distances(board, costs, target)]
  let junction = entrance
  let cost = fields[0].distance[entrance]
  if (access >= 0) {
    const fromEntry = distances(board, costs, entrance, true)
    const fromDoor = distances(board, costs, door)
    cost = Infinity
    for (let i = 0; i < costs.length; i++) {
      const sum = fromEntry.distance[i] + fields[0].distance[i] + fromDoor.distance[i] - 2 * costs[i]
      if (sum < cost) {
        cost = sum
        junction = i
      }
    }
    fields.push(fromEntry, fromDoor)
  }
  if (!Number.isFinite(cost)) return blocked
  const route = new Set()
  for (const { parent } of fields) {
    for (let i = junction; i >= 0; i = parent[i]) route.add(i % 81)
  }
  const tiles = [...route]
  const gaps = tiles.filter((i) => !board[i])
  const detour = gaps.length === 1 && !canFinishAt(board, gaps[0], target, access >= 0)
  return { stage, target, tiles, gaps, steps: Math.floor(cost / gapCost), ready: !gaps.length, cost, detour }
}

const lockedDoors = ['architect', 'access']
const beforeDoors = (board) => reachable(board.map((c) => (lockedDoors.includes(c?.id) ? null : c)))

export function doorsNeed(board, planned = 0) {
  const active = [...reachable(board)]
  const doors = active.filter((i) => lockedDoors.includes(board[i].id))
  if (!planned && !doors.length) return 0
  const outside = beforeDoors(board)
  const ready = [...outside].filter((i) => board[i].id !== 'path')
  const total = active.filter((i) => board[i].id !== 'path').length + Number(active.includes(door)) + planned
  const royal = planned > 0 || doors.some((i) => board[i].id === 'access')
  const first = Number(royal && ready.every((i) => restricted.includes(board[i].id)))
  return Math.max(first, total - 2 * ready.length - 1)
}

function lacksRooms(state, board, active) {
  const access = board.findIndex((c) => c?.id === 'access')
  return state.opened || !active.has(access) ? 0 : doorsNeed(board)
}

function bonuses(state) {
  return (state.bonuses ??= lootValue(totals(state.board, state.active, state.rules)))
}

function comparePlans(a, b) {
  return (
    a.route.steps - b.route.steps ||
    Number(a.route.detour) - Number(b.route.detour) ||
    a.moves.length - b.moves.length ||
    Number(a.openedEarly) - Number(b.openedEarly) ||
    Number(b.active.has(door)) - Number(a.active.has(door)) ||
    a.stored - b.stored ||
    a.route.cost - b.route.cost ||
    b.rewards - a.rewards ||
    bonuses(b) - bonuses(a)
  )
}

function* placements(state, cards, cap, frontier) {
  const { board, remaining, active } = state
  const seen = new Set()
  const available = []
  for (const index of remaining) {
    const card = cards[index]
    const key = card.id + ':' + card.mask
    if (seen.has(key)) continue
    seen.add(key)
    available.push(index)
  }
  for (const [i, near] of frontier) {
    for (const index of available) {
      const card = cards[index]
      if (!eligible(board, i, card, near, active)) continue
      const b = place(board, i, card, cap)
      const connected = reachable(b)
      if (!connected.has(i) || [...active].some((j) => !connected.has(j))) continue
      const exposed = royalAtRisk(b, connected) || lacksRooms(state, b, connected) > 0
      yield {
        exposed,
        opened: state.opened,
        openedEarly: state.openedEarly || exposed,
        board: b,
        active: connected,
        remaining: remaining.filter((n) => n !== index),
        moves: [...state.moves, { index, i }],
        stored: state.stored + Number(!!card.source),
        rewards: rewardValue(b, connected, state.rules),
        rules: state.rules,
      }
    }
  }
}

function extend(state, cards, cap) {
  const next = []
  for (const candidate of placements(state, cards, cap, options(state.board, state.active))) {
    const { i, index } = candidate.moves.at(-1)
    const path = bossRoute(candidate.board)
    if (!path.tiles.length || path.steps > state.route.steps) continue
    if (candidate.exposed && path.gaps.length > candidate.remaining.length) continue
    const nearby = cards[index].id === 'path' ? path.tiles : path.gaps
    if (!path.tiles.includes(i) && !adj[i].some((j) => nearby.includes(j))) continue
    candidate.route = path
    const complete = unlockDoors(candidate, cards, cap)
    if (complete !== candidate) next.push(complete)
    next.push(candidate)
  }
  return next
}

function moveKey(moves, cards) {
  return moves
    .map(({ index, i }) => cards[index].id + ':' + cards[index].mask + '@' + i)
    .sort()
    .join()
}

function findFinish(start, cards, cap) {
  const { board, active, route, remaining } = start
  if (!route.tiles.length || route.ready) return
  const targets = new Set([route.target])
  if (route.stage === 'atziri') targets.add(door)
  const costs = board.map((c, i) => (active.has(i) ? Infinity : c ? 0 : 1))
  const fields = [...targets]
    .filter((i) => !active.has(i))
    .map((i) => ({
      i,
      distance: distances(board, costs, i).distance,
    }))
  const frontier = [...options(board, active).keys()]
  const least = Math.max(...fields.map(({ distance }) => Math.min(...frontier.map((i) => distance[i]))))
  if (least > remaining.length) return
  const seen = new Map()
  let budget = 4000
  let best
  function visit(state, left) {
    const goals = fields.filter((g) => !state.active.has(g.i))
    if (!goals.length) {
      const reached = { ...state, route: bossRoute(state.board) }
      const finish = unlockDoors(reached, cards, cap)
      if (finish !== reached) budget -= 60
      if (lacksRooms(state, finish.board, finish.active)) return
      const shut = doorsNeed(finish.board)
      const next = shut ? reached : finish
      if (!best || shut < best.shut || (shut === best.shut && comparePlans(next, best) < 0)) best = { ...next, shut }
      return
    }
    if (!left) return
    const key = moveKey(state.moves, cards)
    if (seen.get(key) >= left) return
    seen.set(key, left)
    const frontier = [...options(state.board, state.active)]
    const urgent = goals.filter((g) => frontier.every(([i]) => g.distance[i] >= left))
    const distance = (i) => Math.min(...goals.map((g) => g.distance[i]))
    const choices = frontier
      .filter(([i]) => distance(i) <= left && urgent.every((g) => g.distance[i] <= left))
      .sort(([i], [j]) => distance(i) - distance(j))
    for (const next of placements(state, cards, cap, choices)) {
      if (--budget < 0) return
      visit(next, left - 1)
    }
  }
  for (let n = least; n <= remaining.length && budget > 0; n++) {
    visit(start, n)
    if (best && !best.shut) break
  }
  return best
}

function doorDistances(board, access) {
  const isolated = reachable(board, access)
  const costs = board.map((card, i) => {
    if (i === door) return 0
    if (card) return pathAnchor(card) && !isolated.has(i) ? 1 : Infinity
    return adj[i].some((j) => isolated.has(j)) ? Infinity : 1
  })
  return distances(board, costs, door).distance
}

function prepareDoor(state, cards, cap) {
  const { board, route, active } = state
  if (active.has(door) || !route.tiles.length || royalAtRisk(board, active)) return
  const beforeConsole = route.stage === 'architect'
  if (beforeConsole && !route.ready) return
  if (!beforeConsole && (state.moves.length || route.target === door)) return
  const distance = beforeConsole
    ? board.map((_, i) => Math.floor(i / 9) + Math.abs(door - (i % 9)))
    : doorDistances(board, route.target)
  while (!state.active.has(door)) {
    let pick
    const starts = [...state.active].filter((i) => pathAnchor(state.board[i]))
    let closest = Math.min(...starts.map((i) => distance[i]))
    for (const [i, near] of options(state.board, state.active)) {
      if ((beforeConsole && i === door) || distance[i] >= closest) continue
      const index = state.remaining.find(
        (n) => cards[n].id === 'path' && eligible(state.board, i, cards[n], near),
      )
      if (index === undefined) continue
      closest = distance[i]
      pick = { i, index }
    }
    if (!pick) break
    const next = place(state.board, pick.i, cards[pick.index], cap)
    const connected = reachable(next)
    if (royalAtRisk(next, connected) || lacksRooms(state, next, connected)) break
    state.moves.push(pick)
    state.remaining = state.remaining.filter((n) => n !== pick.index)
    state.board = next
    state.active = connected
    state.route = bossRoute(next)
  }
}

function rushReroll(state, count, cap) {
  const { route, board, active } = state
  if (!count || !route.tiles.length) return false
  const need = route.ready && route.stage === 'atziri' ? doorsNeed(board) : 0
  if (route.ready && !need) return false
  const redraw = { ...state, remaining: possibleDraws.map((_, i) => i) }
  for (const next of placements(redraw, possibleDraws, cap, options(board, active))) {
    if (need) {
      if (doorsNeed(next.board) < Math.min(need, count) && !royalAtRisk(next.board, next.active)) return true
      continue
    }
    const path = bossRoute(next.board)
    if (
      !path.tiles.length ||
      path.steps + Number(path.detour) >= route.steps + Number(route.detour)
    )
      continue
    const rooms = lacksRooms(state, next.board, next.active) - Number(!path.ready)
    if (!next.exposed || path.gaps.length + Math.max(0, rooms) < count) return true
  }
  return false
}

function nearbyLoot(state, cards, cap) {
  const { active, board, route, remaining } = state
  if (!route.tiles.length || !remaining.some((n) => !cards[n].source)) return state
  const onRoute = (i) => route.tiles.includes(i)
  const buffsChests = (index) => ['smithy', 'sacrifice'].includes(cards[index].id)
  const chest =
    route.ready &&
    remaining.some(buffsChests) &&
    [...active].some((i) => ['vault', 'reward'].includes(board[i].id) && (onRoute(i) || adj[i].some(onRoute)))
  const stops = new Set()
  const frontier = [...options(board, active)].filter(([i, near]) => {
    if (i === door && route.stage === 'architect') return false
    if (!near.some(onRoute)) return false
    const inactive = adj[i].filter((j) => !active.has(j))
    if (rewardValue(board, inactive, state.rules)) stops.add(i)
    return chest || stops.has(i)
  })
  if (!frontier.length) return state
  const later = (layout) => bossRoute(afterRun(layout, state.rules).board)
  const baseline = route.ready ? null : later(board)
  let best
  for (const next of placements(state, cards, cap, frontier)) {
    if (next.exposed || next.stored > state.stored) continue
    const { i, index } = next.moves.at(-1)
    if (!stops.has(i) && !buffsChests(index)) continue
    next.route = bossRoute(next.board)
    if (slowsRoute(next.route, route) || (baseline && slowsRoute(later(next.board), baseline))) continue
    if (!best || comparePlans(next, best) < 0) best = next
  }
  return best ?? state
}

function unlockDoors(state, cards, cap) {
  const { board, active, route } = state
  const need = route.ready ? doorsNeed(board) : 0
  if (!need) return state
  const choices = []
  for (const next of placements(state, cards, cap, options(board, active))) {
    next.need = doorsNeed(next.board)
    if (next.need >= need || royalAtRisk(next.board, next.active)) continue
    next.vault = Number(cards[next.moves.at(-1).index].id === 'vault')
    choices.push(next)
  }
  const rank = (a, b) => a.need - b.need || a.vault - b.vault || a.stored - b.stored
  choices.sort((a, b) => rank(a, b) || b.rewards - a.rewards)
  let best
  let checks = 12
  for (const next of choices) {
    if (best && (!checks || rank(next, best))) break
    checks--
    next.route = bossRoute(next.board)
    if (!slowsRoute(next.route, route) && (!best || comparePlans(next, best) < 0)) best = next
  }
  return best ? unlockDoors(best, cards, cap) : state
}

function linkRooms(state, cards, cap) {
  const { board, route, remaining } = state
  const outside = beforeDoors(board)
  const queue = board.flatMap((c, i) => (c && !outside.has(i) && !lockedDoors.includes(c.id) ? [i] : []))
  const steps = new Map(queue.map((i) => [i, 0]))
  for (const i of queue)
    for (const j of adj[i]) {
      if (board[j] || steps.has(j)) continue
      steps.set(j, steps.get(i) + 1)
      queue.push(j)
    }
  let budget = 1500
  let best
  function finish(next) {
    const rooms = next.remaining.filter((n) => cards[n].id !== 'path').length
    if (doorsNeed(next.board) > rooms) return false
    next.route = bossRoute(next.board)
    if (slowsRoute(next.route, route)) return false
    budget -= 50
    const open = unlockDoors(next, cards, cap)
    if (doorsNeed(open.board)) return false
    if (!best || comparePlans(open, best) < 0) best = open
    return true
  }
  function visit(current, left) {
    const frontier = [...options(current.board, current.active)].filter(([i]) => steps.get(i) <= left)
    for (const next of placements(current, cards, cap, frontier)) {
      if (--budget < 0) return
      if (!royalAtRisk(next.board, next.active) && !finish(next) && left > 1) visit(next, left - 1)
    }
  }
  for (let n = 1; n <= Math.min(4, remaining.length) && !best && budget > 0; n++) visit(state, n)
  return best
}

function openDoors(state, cards, cap) {
  if (!state.route.ready) return state
  const open = unlockDoors(state, cards, cap)
  return doorsNeed(open.board) ? (linkRooms(state, cards, cap) ?? open) : open
}

function slowsRoute(next, current) {
  return !next.tiles.length || next.cost > current.cost || (next.detour && !current.detour)
}

export function rushPlan(board, hand, inventory, cap = 3, rules = {}) {
  const cards = turnCards(hand, inventory, rules.reserve)
  const active = reachable(board)
  const start = {
    board,
    opened: active.has(board.findIndex((c) => c?.id === 'access')),
    openedEarly: false,
    route: bossRoute(board),
    active,
    moves: [],
    stored: 0,
    rewards: rewardValue(board, active, rules),
    rules,
    remaining: cards.flatMap((c, i) => (offered.includes(c.id) ? [i] : [])),
  }
  let best = start
  const canReroll = !rules.skipReroll && inventory.includes('reroll')
  const exposed = canReroll && royalAtRisk(board, active)
  const bridges = []
  let beam = [best]
  for (
    let depth = 0;
    depth < cards.length && beam.length && !best.route.ready && best.route.tiles.length;
    depth++
  ) {
    const candidates = beam.flatMap((s) => extend(s, cards, cap)).sort(comparePlans)
    const safe = []
    const provisional = []
    const seen = new Set()
    for (const candidate of candidates) {
      const group = candidate.exposed ? provisional : safe
      if (group.length >= 14) continue
      const key = moveKey(candidate.moves, cards)
      if (seen.has(key)) continue
      seen.add(key)
      group.push(candidate)
    }
    if (safe.length && comparePlans(safe[0], best) < 0) best = safe[0]
    if (exposed) bridges.push(...provisional.filter((s) => s.route.steps < start.route.steps))
    beam = safe.concat(provisional)
  }
  if (!best.route.ready) best = findFinish(start, cards, cap) ?? best
  const redrawCount = (s) => s.remaining.filter((n) => n < hand.length).length
  if (!best.route.ready && bridges.length) {
    best =
      bridges.sort(comparePlans).find((s) => {
        const count = redrawCount(s)
        return count >= s.route.gaps.length && rushReroll(s, count, cap)
      }) ?? best
  }
  let open = openDoors(best, cards, cap)
  if (open.route.ready && doorsNeed(open.board)) {
    const other = openDoors(findFinish(start, cards, cap) ?? best, cards, cap)
    if (doorsNeed(other.board) < doorsNeed(open.board)) best = open = other
  }
  const reroll = canReroll && rushReroll(open, redrawCount(open), cap)
  if (reroll) best = open
  if (!reroll && (!rules.recovering || best.route.stage === 'atziri')) prepareDoor(best, cards, cap)
  if (!reroll) {
    const collect = (state) => (rules.recovering ? state : nearbyLoot(state, cards, cap))
    const looted = openDoors(collect(best), cards, cap)
    const opened = doorsNeed(looted.board) ? collect(openDoors(best, cards, cap)) : looted
    best = doorsNeed(opened.board) < doorsNeed(looted.board) ? opened : looted
  }
  const result = best.board.slice()
  const spend = []
  for (const { index, i } of best.moves) {
    if (cards[index].source) spend.push({ n: cards[index].source - 1, i })
    result[i] = tile(result[i].id, result[i].t, result[i].mask)
  }
  const skipped = best.remaining.filter((i) => i < hand.length)
  return {
    board: result,
    cards,
    moves: best.moves,
    spend,
    skipped,
    reroll,
    route: best.route,
  }
}

function roadCost(board, target) {
  const costs = [gapCost, roomGapCost].flatMap((gap) =>
    board.map((c) => (!c ? gap + 1 : gap === roomGapCost ? Infinity : c.id === 'path' ? 1 : 15)),
  )
  return distances(board, costs, target).distance[entrance]
}

function roadLeft(board) {
  const route = bossRoute(board)
  const locked = route.ready ? doorsNeed(board) : 0
  return (route.tiles.length ? route.cost : 0) + roadCost(board, door) + locked * gapCost
}

const reachesBoss = (board) => bossRoute(board).ready && !doorsNeed(board)

export function roadGains(board) {
  const active = reachable(board)
  const left = roadLeft(board)
  const reached = reachesBoss(board)
  return [...options(board, active)].flatMap(([i, near]) =>
    roomCards.flatMap((card) => {
      if (!eligible(board, i, card, near, active)) return []
      const next = place(board, i, card)
      const connected = reachable(next)
      if (!connected.has(i) || royalAtRisk(next, connected) || [...active].some((j) => !connected.has(j))) return []
      const gain = !reached && reachesBoss(next) ? left : left - roadLeft(next)
      return gain > gapCost / 2 ? [{ id: card.id, i, gain }] : []
    }),
  )
}

function guardRoad(plan, inventory) {
  const board = plan.board.slice()
  const spend = plan.spend.slice()
  const { stage } = plan.route
  const fights = reachesBoss(board)
  for (const [n, item] of inventory.entries()) {
    if (item !== 'lock') continue
    const road = fights ? board.map((c) => (c?.id === stage || c?.id === 'access' ? null : c)) : board
    let pick
    let most = roadLeft(road) + gapCost / 2
    for (const i of looseTiles(road, reachable(road))) {
      if (road[i].upgraded || restricted.includes(road[i].id)) continue
      const without = road.slice()
      without[i] = null
      const cost = roadLeft(without)
      if (cost > most) [pick, most] = [i, cost]
    }
    if (pick === undefined) break
    board[pick] = { ...board[pick], locked: true }
    spend.push({ n, i: pick })
  }
  return { ...plan, board, spend }
}

export function calculatePlan(state) {
  const { hand, inventory, rush, farm = defaultFarm } = state
  const board = markSpentUpgrades(state.board)
  const rules = atlasRules(state)
  if (!hand)
    return future(board, farm, { ...rules, used: state.used, architectDefeated: state.architectDefeated })
  if (state.skipReroll) rules.skipReroll = true
  if (rush && state.recovering) {
    rules.recovering = true
    if (!royalAtRisk(board)) rules.reserve = farmingReserve(board, state)
  }
  if (!rush && !royalAtRisk(board)) return solve(board, hand, inventory, farm, rules)
  const plan = rushPlan(board, hand, inventory, rules.cap, rules)
  if (plan.reroll || royalAtRisk(plan.board) || rules.recovering) return plan
  if (rush) return plan.route.tiles.length ? guardRoad(plan, inventory) : plan
  return finishPlacements(plan, inventory, farm, { ...rules, layout: layoutFor(state)?.cells })
}
