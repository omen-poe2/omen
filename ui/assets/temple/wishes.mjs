// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Upstream: https://github.com/HonorCodes/a-temple-solver (modified for Omen PoE 2 1.0.1)

import {
  afterRun,
  atlasRules,
  coord,
  defaultFarm,
  farmingReserve,
  layoutFor,
  reachable,
  roomCards,
  roomGains,
  roomToRaise,
  royalAtRisk,
} from './engine.mjs'
import { layoutGains } from './planner.mjs'
import { roadGains } from './rush.mjs'
import { rooms } from './rooms.mjs'
import { layoutOf, layoutSupply } from './target.mjs'
import { beginRun, canRerollReward, medallionUse, roomMedallions, skipFight, waystoneSettings } from './state.mjs'

const bagSize = 6
const wishCount = 3
const spareBelow = 15
const secondRoom = 0.6
const laterRoom = 0.4
const mostLinks = 4
const tiers = ['', 'I', 'II', 'III', 'IV']
const values = {
  rush: { extra: 100, add: 45, reroll: 44, waystone: 35, lock: 30, upgrade: 0 },
  smithies: { add: 100, waystone: 52, reroll: 40, lock: 35, upgrade: 30, extra: 0 },
  custom: { add: 100, waystone: 52, reroll: 45, lock: 35, upgrade: 30, extra: 0 },
  full: { add: 100, waystone: 52, lock: 35, upgrade: 34, reroll: 20, extra: 0 },
}
const dropOrder = ['upgrade', 'waystone', 'extra', 'reward', 'add', 'lock', 'reroll']
const kindOf = (item) => item.split(':')[0]

const wishReasons = {
  rush: {
    add: (i) => `Fits at ${coord(i)} and brings you closer to the boss.`,
    any: (i) => `Any room that fits at ${coord(i)} brings you closer to the boss.`,
    reroll: 'A new draw when your cards don’t reach the boss.',
    lock: 'Keeps the loose end of your road for one run.',
  },
  smithies: {
    add: (i, id) => `Fits at ${coord(i)}. ${id === 'smithy' ? 'More Smithies, more Infusers.' : 'It helps the Smithies there.'}`,
    reroll: 'A new draw can bring the Smithy or Golem Works you need.',
    lock: 'Protects your best Smithy for one run.',
  },
  custom: {
    add: (i) => `Your layout needs it at ${coord(i)}.`,
    reroll: 'A new draw when your cards don’t fit the layout.',
    lock: 'Protects a room of your layout for one run.',
  },
  full: {
    add: (i) => `Fits at ${coord(i)} and adds bonuses.`,
    snake: (i) => `Fits your Snake at ${coord(i)}.`,
    reroll: 'A new draw when your cards don’t fit.',
    lock: 'Protects your best room for one run.',
  },
}

const extraReasons = {
  rush: 'One more reward tile at the Architect, so Royal Access lands closer more often.',
  farm: 'One more reward tile at the Architect.',
}
const roomReasons = {
  rush: 'Doesn’t close a gap',
  smithies: 'No use for your Smithies',
  custom: 'Not needed in your layout',
  full: 'No good spot for it',
}
const raiseReason = (i, { id, t }) => `Raises the ${rooms[id].name} at ${coord(i)} to tier ${tiers[t + 1]}.`

function goalOf(state) {
  if (state.rush && !state.recovering) return 'rush'
  if (state.smithies) return 'smithies'
  return layoutOf({ ...state, rush: false }) ? 'custom' : 'full'
}

function openRooms(state, board, goal) {
  const flexible = (id) => Math.min(1, rooms[id].links.length / mostLinks)
  if (goal === 'rush') return { gains: roadGains(board), later: flexible }
  const farmer = { ...state, rush: false, board, hand: [] }
  const rules = atlasRules(farmer)
  const layout = royalAtRisk(board) ? null : layoutFor(farmer)
  const supply = layout ? layoutSupply(board, layout.cells) : farmingReserve(board, farmer)
  const { farm = defaultFarm } = state
  const gains = layout ? layoutGains(board, layout, rules) : roomGains(board, farm, rules)
  const raise = roomToRaise(board, farm, { ...rules, layout: layoutOf(farmer) })
  return { gains, later: (id) => Number(supply[id] > 0), supply, exact: !!layout, raise }
}

const lockT3Sources = new Set(['smithy', 'legion', 'surgeon', 'alchemy', 'thaumaturge', 'sacrifice'])

export function juatalotliSources(board) {
  const active = reachable(board)
  const sources = []
  for (const i of active) {
    const c = board[i]
    if (!c) continue
    if (c.id === 'spymaster' || (lockT3Sources.has(c.id) && c.t >= 3)) {
      sources.push({ i, id: c.id, t: c.t, name: rooms[c.id].name })
    }
  }
  return sources
}

let latest
function outlook(state, start, architectDefeated, settled) {
  const goal = goalOf(state)
  const { layout, snake, atlasReady, progress, inventory, farm, omen } = state
  const asked = [goal, architectDefeated, settled, layout, snake, atlasReady, progress, farm?.target, inventory, omen]
  const key = JSON.stringify([asked, start])
  if (latest?.key === key) return latest
  const board = settled ? start : afterRun(start, { ...atlasRules(state), architectDefeated }).board
  const { gains, later, supply = {}, exact, raise } = openRooms(state, board, goal)
  const free = gains.filter(({ i }) => !start[i]).sort((a, b) => b.gain - a.gain)
  const best = new Map()
  for (const { id, i, gain } of free)
    if (gain > 0 && !best.has(id)) best.set(id, { i, share: gain / free[0].gain })
  function roomWorth(id, copies) {
    const spare = Math.max(0, copies + 1 - Math.max(supply[id] ?? 0, exact ? 0 : 1))
    if (spare && exact) return 0
    return Math.max(best.get(id)?.share ?? 0, laterRoom * later(id)) / 2 ** spare
  }
  const equals = [...best.values()].filter(({ share }) => share === 1).length
  const any = goal === 'rush' && equals > roomCards.length / 2
  latest = { key, goal, board, best, any, roomWorth, exact, raise }
  return latest
}

function leftOver(state, plan) {
  const { inventory } = medallionUse(state, plan)
  for (const { item } of roomMedallions(state, plan)) inventory.splice(inventory.indexOf(item), 1)
  return inventory
}

function weigh(state, plan) {
  const start = plan?.board ?? state.board
  const settled = !!plan?.settled
  const { step } = beginRun(start, state)
  const fights = !settled && step !== 'update' && !skipFight(start, state, step)
  const { goal, board, best, any, exact, raise, roomWorth } = outlook(state, start, fights && step === 'architect', settled)
  const { active, target } = waystoneSettings(state.waystones)
  const added = plan ? medallionUse(state, plan).waystone.use : 0
  const modifiers = Math.max(0, target - active - added)
  const undecided = !target && !active && !state.limitSet
  const meets = goal === 'rush' || !skipFight(board, state, 'architect')
  const dropFix = Boolean(state.omen && state.omen.juatalotliDropFix !== false)
  const lockSources = dropFix ? juatalotliSources(start) : []
  function worth(item, copies = 0) {
    const [kind, id] = item.split(':')
    if (kind === 'add') return values[goal].add * roomWorth(id, copies)
    if (kind === 'waystone') return copies < modifiers ? values[goal].waystone : undecided && !copies ? 20 : 0
    if (kind === 'reward') return board.some((c) => canRerollReward(c, state.omen)) ? 20 / 4 ** copies : 5
    if (kind === 'extra') return (values[goal].extra || (meets ? 30 : 0)) / 3 ** copies
    return values[goal][kind] / 2 ** copies
  }
  function reason(kind, id) {
    if (kind === 'extra') return extraReasons[goal === 'rush' ? 'rush' : 'farm']
    if (kind === 'waystone') return `Adds a Waystone modifier. You have ${active + added} of ${target}.`
    if (kind === 'reward') return 'Rerolls an Architect reward you don’t need.'
    if (kind === 'upgrade') return raiseReason(raise, board[raise])
    if (kind === 'lock') {
      if (!fights && lockSources.length) {
        const names = [...new Set(lockSources.map((s) => (s.id === 'spymaster' ? s.name : `T${s.t} ${s.name}`)))]
        const shown = names.slice(0, 2).join(' / ') + (names.length > 2 ? ` (+${names.length - 2})` : '')
        return `${wishReasons[goal].lock} Can drop from ${shown}.`
      }
      return wishReasons[goal].lock
    }
    if (kind !== 'add') return wishReasons[goal][kind]
    if (!id) return wishReasons.rush.any([...best.values()][0].i)
    const fits = goal === 'full' && exact ? wishReasons.full.snake : wishReasons[goal].add
    return fits(best.get(id).i, id)
  }
  function idleRooms(before, item) {
    if (goal !== 'rush' || !item.startsWith('add:') || best.has(item.slice(4))) return 0
    return new Set(before.filter((k) => k !== item && k.startsWith('add:') && !best.has(k.slice(4)))).size
  }
  const kinds = ['extra', 'reroll', 'reward']
  if (raise !== undefined) kinds.push('upgrade')
  if (modifiers) kinds.push('waystone')
  if (fights || lockSources.length) kinds.push('lock')
  return { goal, best, any, kinds, meets, worth, reason, idleRooms }
}

export function wishes(state, plan) {
  if (plan.reroll) return []
  const { best, any, kinds, worth, reason } = weigh(state, plan)
  const held = leftOver(state, plan)
  const named = [...best.keys()].map((id) => 'add:' + id).filter((item) => !held.includes(item))
  const chosen = named
    .slice(0, any ? 1 : 2)
    .map((item, n) => ({ item: any ? 'add' : item, value: worth(item) * secondRoom ** n }))
  const ranked = [
    ...chosen,
    ...kinds.filter((item) => !held.includes(item)).map((item) => ({ item, value: worth(item) })),
  ]
  return ranked
    .filter(({ value }) => value >= spareBelow)
    .sort((a, b) => b.value - a.value)
    .slice(0, wishCount)
    .map(({ item }) => ({ item, reason: reason(...item.split(':')) }))
}

function spareReason(state, { goal, meets }, item, copies) {
  const kind = kindOf(item)
  if (kind === 'waystone') {
    const { active, target } = waystoneSettings(state.waystones)
    if (active === 8) return 'Eight mods active'
    if (target) return 'Limit reached'
    return state.limitSet ? 'Waystone mods off' : 'Spare copy'
  }
  if (copies) return 'Spare copy'
  if (kind === 'upgrade') return 'No help in Rush'
  if (kind === 'reward') return 'No reward to reroll'
  if (kind === 'extra' && !meets) return 'No Architect fight planned'
  return roomReasons[goal]
}

export function spareMedallion(state, plan) {
  const { inventory } = state
  if (inventory.length < bagSize || plan?.reroll) return null
  if (plan && leftOver(state, plan).length < bagSize) return null
  const view = weigh(state, plan)
  const rank = (item) => dropOrder.indexOf(kindOf(item))
  const idle = ['waystone', 'extra', 'reward', view.goal === 'rush' ? 'upgrade' : '']
  const [worst] = inventory
    .map((item, n) => {
      const copies = inventory.slice(0, n).filter((k) => k === item).length
      return { item, n, copies, value: view.worth(item, copies + view.idleRooms(inventory.slice(0, n), item)) }
    })
    .filter(({ item }) => plan || idle.includes(kindOf(item)))
    .sort((a, b) => a.value - b.value || rank(a.item) - rank(b.item) || b.n - a.n)
  if (!worst || worst.value >= spareBelow) return null
  return { item: worst.item, n: worst.n, reason: spareReason(state, view, worst.item, worst.copies) }
}
