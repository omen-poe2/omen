// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Upstream: https://github.com/HonorCodes/a-temple-solver (modified for Omen PoE 2 1.0.1)

import { architect, restoreEncounter } from './encounters.mjs'
import { encodeLayout, readCode } from './target.mjs'
import { biomes, rooms, offered, restricted, medallionRooms } from './rooms.mjs'
import { calculatePlan, doorsNeed } from './rush.mjs'
import { followLayout } from './planner.mjs'
import {
  afterRun,
  adjustTiers,
  minimum,
  recordedRoom,
  atlasRules,
  atziriDoor,
  royalAtRisk,
  reachable,
  start,
  tile,
  paths,
  defaultFarm,
  validFarm,
  forecast,
  recoveryPlan,
  chainFor,
  layoutFor,
  valuableFarm,
  roomCount,
  rewardWorth,
} from './engine.mjs'
export { minimum }
export const medallions = {
  lock: ['Juatalotli', 'Protects a room or Path from its next destabilisation.'],
  upgrade: ['Quipolatl', 'Raises a room by one tier. Once per room'],
  reroll: ['Puhuarte', 'Rerolls all unplaced normal cards, including Paths.'],
  add: ['Uromoti', 'Add the room named on this medallion.'],
  extra: ['Estazunti', 'Apply to the Architect before entering for an extra reward slot.'],
  reward: ['Hayoxi', 'Rerolls one Architect reward on your board before you open the temple.'],
  waystone: ['Zantipi', 'Add a random Waystone modifier. Max 8.'],
}
export function waystoneSettings(saved) {
  const validCount = (n) => Number.isInteger(n) && n >= 0 && n <= 8
  const active = validCount(saved?.active) ? saved.active : 0
  const target = validCount(saved?.target) ? saved.target : 0
  const remaining = saved?.remaining
  return {
    active,
    target,
    remaining: active && Number.isInteger(remaining) && remaining > 0 && remaining <= 10 ? remaining : 10,
  }
}

export const initial = () => ({
  board: start(),
  hand: [],
  inventory: [],
  waystones: waystoneSettings(),
  turn: 1,
  phase: 'setup',
  snake: true,
  bannerDismissed: false,
  atlasReady: false,
  progress: false,
  prerogative: false,
  rush: false,
  smithies: false,
  custom: false,
  layout: '',
  recovering: false,
  consoleUsed: false,
  encounter: null,
  run: null,
  pending: null,
  turnStart: null,
  redraw: 0,
  limitSet: false,
  tryOne: false,
  skipReroll: false,
  farm: defaultFarm,
})
function cleanTile(c) {
  if (
    !c ||
    !Object.hasOwn(rooms, c.id) ||
    typeof c.id !== 'string' ||
    !Number.isInteger(c.t) ||
    c.t < minimum(c.id) ||
    c.t > rooms[c.id].max ||
    !paths.includes(c.mask)
  )
    throw Error()
  return recordedRoom({
    ...tile(c.id, c.t, c.mask),
    ...(c.id === 'path' && typeof c.converted === 'boolean' ? { converted: c.converted } : {}),
    locked: c.locked === true,
    ...(typeof c.upgraded === 'boolean' ? { upgraded: c.upgraded } : {}),
    ...(restricted.includes(c.id) && c.wanted === true ? { wanted: true } : {}),
    ...(c.id === 'architect' && c.extra === true ? { extra: true } : {}),
  })
}
function cleanOmen(saved) {
  if (!saved || typeof saved !== 'object' || Array.isArray(saved)) return undefined
  const out = {}
  if (biomes.includes(saved.preferredBiome)) out.preferredBiome = saved.preferredBiome
  else if (saved.preferredBiome === null || saved.preferredBiome === '') out.preferredBiome = null
  if (typeof saved.richesOfTheEmpire === 'boolean') out.richesOfTheEmpire = saved.richesOfTheEmpire
  if (typeof saved.protectedTreasures === 'boolean') out.protectedTreasures = saved.protectedTreasures
  if (typeof saved.juatalotliDropFix === 'boolean') out.juatalotliDropFix = saved.juatalotliDropFix
  if (saved.economyWeights && typeof saved.economyWeights === 'object' && !Array.isArray(saved.economyWeights)) {
    const weights = {}
    for (const [k, v] of Object.entries(saved.economyWeights)) {
      if (typeof v === 'number' && Number.isFinite(v) && v >= 0 && v <= 1000) weights[k] = v
    }
    if (Object.keys(weights).length) out.economyWeights = weights
  } else if (saved.economyWeights === null) {
    out.economyWeights = null
  }
  return out
}

export function restore(raw) {
  const {
    board,
    hand,
    inventory,
    waystones,
    turn,
    phase,
    snake,
    bannerDismissed,
    atlasReady,
    progress,
    prerogative,
    rush,
    smithies,
    custom,
    layout: savedLayout,
    recovering,
    pending,
    turnStart,
    redraw,
    limitSet,
    tryOne,
    skipReroll,
    farm,
    encounter,
    consoleUsed,
    run,
    omen,
  } = JSON.parse(raw)
  if (
    board.length !== 81 ||
    hand.length > 12 ||
    inventory.length > 6 ||
    !Number.isSafeInteger(turn) ||
    turn < 1 ||
    !['setup', 'plan', 'review'].includes(phase)
  )
    throw Error()
  const cards = hand.filter((c) => !restricted.includes(c?.id))
  const items = inventory.filter(
    (k) =>
      k !== 'crystals' &&
      k !== 'add:sacrifice' &&
      (typeof k !== 'string' || !k.startsWith('add:') || !restricted.includes(k.slice(4))),
  )
  const valid = [
    ...Object.keys(medallions).filter((k) => k !== 'add'),
    ...medallionRooms.map((k) => 'add:' + k),
  ]
  if (
    !Array.isArray(inventory) ||
    !items.every((k) => valid.includes(k)) ||
    !cards.every((c) => offered.includes(c.id))
  )
    throw Error()
  const layout = board.map((c) => (c === null ? null : cleanTile(c)))
  if (layout[76]) delete layout[76].converted
  const { cells: target } = readCode(savedLayout)
  const migrated = cards.length !== hand.length || items.length !== inventory.length
  const state = {
    board: layout,
    hand: cards.map(cleanTile),
    inventory: items,
    waystones: waystoneSettings(waystones),
    turn,
    consoleUsed: consoleUsed === true,
    encounter:
      phase === 'plan' && !(consoleUsed && encounter?.kind === 'console')
        ? restoreEncounter(layout, encounter)
        : null,
    phase: migrated && phase === 'review' ? 'plan' : phase,
    farm: settings(farm),
    snake: snake !== false,
    bannerDismissed: bannerDismissed === true,
    atlasReady: atlasReady === true,
    progress: progress === true,
    prerogative: prerogative === true,
    rush: rush === true,
    smithies: smithies === true,
    custom: custom === true,
    layout: target ? encodeLayout(target) : '',
    recovering: rush === true && recovering === true,
    pending:
      roomCount(pending?.before) && roomCount(pending.sent)
        ? { before: pending.before, sent: pending.sent, ...(pending.rush === true ? { rush: true } : {}) }
        : null,
    turnStart: roomCount(turnStart) ? turnStart : null,
    redraw: roomCount(turnStart) && roomCount(redraw) && redraw <= 12 ? redraw : 0,
    limitSet: limitSet === true,
    tryOne: false,
    skipReroll: false,
    run: null,
  }
  if (phase === 'plan' && (run || (state.pending && !cards.length))) state.run = restoreRun(state, run)
  if (!state.run && (layout[76]?.id !== 'path' || !(layout[76].mask & 4))) state.phase = 'setup'
  if (state.phase === 'review') {
    state.tryOne = tryOne === true
    state.skipReroll = skipReroll === true
  }
  const savedOmen = cleanOmen(omen)
  if (savedOmen !== undefined) state.omen = savedOmen
  return state
}
export function demo() {
  const s = initial()
  for (const [id, positions] of Object.entries({
    path: [75, 67, 58, 49, 40, 31, 59, 32],
    garrison: [57, 48, 41, 50],
    golem: [39],
    synth: [22, 23],
    architect: [14],
    vault: [33],
  })) {
    for (const i of positions) s.board[i] = tile(id)
  }
  s.hand = [
    tile('garrison'),
    tile('path', 1, 5),
    tile('armoury'),
    tile('alchemy'),
    tile('spymaster'),
    tile('path', 1, 12),
  ]
  s.inventory = ['lock', 'upgrade']
  return s
}

export function editTile(board, i, card, cap = 3) {
  const next = board.slice()
  if (card?.id === 'architect') {
    for (const [j, room] of next.entries()) if (room?.id === 'architect') next[j] = null
  }
  next[i] = card
  return adjustTiers(board, next, cap)
}

function settings(saved) {
  const farm = {
    ...defaultFarm,
    target: saved?.target,
    crystals: saved?.crystals,
    mapMinutes: saved?.mapMinutes ?? 2,
    runMinutes: saved?.runMinutes ?? 6,
  }
  if (!validFarm(farm)) return defaultFarm
  const recorded = { ...farm, history: saved.history }
  return validFarm(recorded) ? recorded : farm
}
export function trackTurn(state, board, reroll) {
  const before = state.turnStart ?? forecast(state.board).count
  if (reroll) return { turnStart: before, pending: null }
  return {
    turnStart: null,
    pending: { before, sent: forecast(board).count, ...(state.rush ? { rush: true } : {}) },
  }
}
export function finishRun({ pending, farm, board }) {
  if (!pending) return {}
  if (pending.rush) return { pending: null }
  const sample = { ...pending, kept: forecast(board).count }
  return { pending: null, farm: { ...farm, history: [...farm.history, sample].slice(-6) } }
}

export function beginRun(board, { consoleUsed = false, rush = false } = {}) {
  const active = reachable(board)
  const access = board.findIndex((c) => c?.id === 'access')
  let step = 'update'
  if (active.has(access) && active.has(atziriDoor)) step = 'atziri'
  else if (!consoleUsed && (!rush || access < 0) && active.has(architect(board))) step = 'architect'
  return { step, rewards: [], edits: {}, atziri: false, architectDefeated: false, sacrificed: false }
}

const layoutInUse = (state) => (state.hand && royalAtRisk(state.board) ? null : layoutFor(state))

export function planTurn(state) {
  const layout = layoutInUse(state)
  return layout ? followLayout(state, layout) : calculatePlan(state)
}

export function skipFight(board, state, step) {
  if (state.rush || step === 'update') return false
  if (step === 'architect' && doorsNeed(board)) return true
  const layout = step === 'architect' && layoutInUse({ ...state, board, hand: [] })
  if (layout) return !layout.moveBoss
  const key = board.find((c) => c?.id === 'access')
  if (step === 'architect' && (key || (state.smithies && state.atlasReady))) return true
  if (step === 'atziri' && (!state.atlasReady || key?.wanted)) return false
  const chain = chainFor(board, state)
  if (chain) {
    if (step === 'architect' && !chain.adaptive) return !chain.relocating
    if (chain.anchored || chain.boss === chain.plan.anchor) return true
  }
  return valuableFarm(board, state.farm, atlasRules(state))
}

export function waystonePlan(state, plan, reroll = plan.reroll) {
  const { active, target } = waystoneSettings(state.waystones)
  const held = state.inventory.filter((k) => k === 'waystone').length
  if (active === 8) return { use: 0, reason: 'Eight modifiers active' }
  if (reroll) return { use: 0, reason: 'Finish the hand first' }
  if (!forecast(plan.board, state.farm).count) return { use: 0, reason: 'Add bonus rooms first' }
  if (!target && state.tryOne && held) return { use: 1, reason: 'One copy this run' }
  if (!target) return { use: 0, reason: 'Limit off', suggest: held > 0 && !state.limitSet && !active }
  return { use: Math.min(held, Math.max(0, target - active)), reason: 'Limit reached' }
}

function openTemple(settings, added) {
  const { active, target, remaining } = waystoneSettings(settings)
  const count = active + added
  if (!count || remaining === 1) return { active: Math.max(0, count - 1), target, remaining: 10 }
  return { active: count, target, remaining: remaining - 1 }
}

export function submitHand(state, board, reroll = false, added = 0) {
  return {
    ...trackTurn(state, board, reroll),
    waystones: reroll ? state.waystones : openTemple(state.waystones, added),
    board,
    hand: [],
    redraw: 0,
    tryOne: false,
    skipReroll: false,
    run: reroll ? null : beginRun(board, state),
    turn: state.turn + Number(!reroll),
    phase: 'plan',
  }
}

export function medallionUse(state, plan, reroll = plan.reroll) {
  const copy = reroll ? state.inventory.indexOf('reroll') : -1
  const waystone = waystonePlan(state, plan, reroll)
  const spent = new Set(plan.spend.map((s) => s.n))
  let left = waystone.use
  const inventory = state.inventory.filter((item, i) => {
    if (i === copy || spent.has(i)) return false
    if (item !== 'waystone' || !left) return true
    left--
    return false
  })
  return { inventory, waystone }
}

export function canRecordExposedRun(state) {
  return (
    !state.run && !state.encounter && ['plan', 'review'].includes(state.phase) && royalAtRisk(state.board)
  )
}

export function recordExposedRun(state) {
  return canRecordExposedRun(state) ? submitHand(state, state.board) : null
}

export function recordPlan(state, plan, reroll = false) {
  if (royalAtRisk(plan.board) && (!reroll || !royalAtRisk(state.board))) return null
  if (reroll && (!state.inventory.includes('reroll') || !plan.reroll || !plan.skipped.length)) return null
  const { inventory, waystone } = medallionUse(state, plan, reroll)
  return {
    ...submitHand(state, plan.board, reroll, waystone.use),
    inventory,
    redraw: reroll ? plan.skipped.length : 0,
  }
}

export const canRerollReward = (c, omen) => {
  if (!restricted.includes(c?.id) || ['access', 'reward', 'gems'].includes(c.id) || c.locked || c.wanted)
    return false
  if (omen?.preferredBiome && c.id === omen.preferredBiome) return false
  if (omen?.economyWeights && rewardWorth(c, omen) >= 20) return false
  return true
}

export function roomMedallions(state, plan) {
  if (state.run || state.encounter || plan.reroll) return []
  const { board } = plan
  const next = beginRun(board, state)
  const actions = []
  const fight = next.step === 'architect' && !doorsNeed(board) && !skipFight(board, state, next.step)
  if (fight && state.inventory.includes('extra')) {
    const i = architect(board)
    if (!board[i].extra && !board[i].locked) actions.push({ item: 'extra', i })
  }
  if (state.inventory.includes('reward')) {
    const active = reachable(board)
    const i = [...active].find((j) => canRerollReward(board[j], state.omen))
    if (i !== undefined) actions.push({ item: 'reward', i })
  }
  return actions
}

export function recordRoomMedallion(state, plan, item, i, result) {
  if (!roomMedallions(state, plan).some((a) => a.item === item && a.i === i)) return null
  if (item === 'reward' && (!restricted.includes(result) || result === 'access')) return null
  const n = state.inventory.indexOf(item)
  const inventory = state.inventory.filter((_, j) => j !== n)
  const update = (layout) => {
    const board = layout.slice()
    board[i] = item === 'extra' ? { ...board[i], extra: true } : { ...tile(result), wanted: true }
    return board
  }
  const spend = plan.spend.map((s) => (s.n > n ? { ...s, n: s.n - 1 } : s))
  const cards = plan.cards.map((c) => (c.source > n + 1 ? { ...c, source: c.source - 1 } : c))
  return {
    patch: { board: update(state.board), inventory },
    plan: { ...plan, board: update(plan.board), spend, cards },
  }
}

function restoreRun(state, saved) {
  const { board, consoleUsed } = state
  const run = beginRun(board, state)
  if (consoleUsed || saved?.step === 'update') run.step = 'update'
  run.architectDefeated = consoleUsed && (!saved || saved.architectDefeated === true)
  run.atziri = saved?.atziri === true
  run.sacrificed = saved?.sacrificed === true
  const boss = architect(board)
  let placed = boss >= 0 && !run.architectDefeated && !Object.hasOwn(saved?.edits ?? {}, boss)
  board.forEach((c, i) => {
    if (
      consoleUsed &&
      restricted.includes(c?.id) &&
      (!saved || (Array.isArray(saved.rewards) && saved.rewards.includes(i)))
    )
      run.rewards.push(i)
    if (!Object.hasOwn(saved?.edits ?? {}, i)) return
    const edit = saved.edits[i]
    if (i === 76 && !(edit?.id === 'path' && edit.mask & 4)) return
    if (edit?.id === 'architect') {
      if (placed) return
      placed = true
    }
    run.edits[i] = edit === null ? null : cleanTile(edit)
  })
  return run
}

export function runLayout(state) {
  const { run, board } = state
  function clearSpentMedallions(c) {
    if (run.architectDefeated && c?.id === 'architect' && c.extra) return tile('architect')
    return c?.locked ? { ...c, locked: false } : c
  }
  const entered = board.slice()
  for (const i of run.rewards) entered[i] = null
  const result = afterRun(entered, {
    ...atlasRules(state),
    architectDefeated: run.architectDefeated,
    edits: run.edits,
  })
  for (const i of run.rewards) if (!Object.hasOwn(run.edits, i)) result.board[i] = board[i]
  const changes = []
  const original = board.map((c, i) => {
    const next = result.board[i]
    if (
      c?.id !== next?.id ||
      c?.mask !== next?.mask ||
      !!c?.converted !== !!next?.converted ||
      c?.t !== next?.t ||
      !!c?.upgraded !== !!next?.upgraded
    )
      changes.push(i)
    result.board[i] = clearSpentMedallions(next)
    return clearSpentMedallions(c)
  })
  return {
    ...result,
    original,
    changes,
    needsArchitect: run.architectDefeated && architect(result.board) < 0,
  }
}

export function amendRun(run, board, i, card) {
  const edits = { ...run.edits, [i]: card }
  const old = architect(board)
  if (card?.id === 'architect' && old >= 0 && old !== i) edits[old] = null
  return { ...run, edits }
}

export function restoreRunTile(state, i) {
  if (state.board[i]?.id === 'architect') {
    const { original, board } = runLayout(state)
    return amendRun(state.run, board, i, original[i])
  }
  const run = { ...state.run, edits: { ...state.run.edits } }
  delete run.edits[i]
  const { original, board } = runLayout({ ...state, run })
  return board[i]?.id === original[i]?.id ? run : amendRun(run, board, i, original[i])
}

export function completeRun(state, board) {
  const finished =
    state.recovering &&
    !royalAtRisk(board) &&
    recoveryPlan(board, state.farm, atlasRules({ ...state, rush: false }))?.action !== 'rush'
  return {
    ...finishRun({ ...state, board }),
    ...(finished ? { recovering: false, rush: false } : {}),
    board,
    run: null,
    consoleUsed: false,
    encounter: null,
  }
}

export function endsTurnAtConsole(state) {
  return state.encounter?.kind === 'console' && !state.run && !state.pending
}

export function applyEncounter(state, board) {
  const consoleUsed = state.encounter.kind === 'console'
  const entry = endsTurnAtConsole(state) ? submitHand(state, state.board) : {}
  let run = entry.run ?? state.run
  let pending = entry.pending ?? state.pending
  if (consoleUsed) {
    if (state.rush && pending) pending = { ...pending, rush: true }
    const rewards = board.flatMap((c, i) => (c && !state.board[i] ? [i] : []))
    run = {
      ...(run ?? beginRun(state.board)),
      step: 'update',
      rewards,
      architectDefeated: state.encounter.area !== 'Present',
    }
  } else if (pending) pending = { ...pending, sent: forecast(board).count }
  if (run) {
    const edits = { ...run.edits }
    for (const [i, edit] of Object.entries(edits)) {
      const before = state.board[i]
      const next = board[i]
      if (before?.id !== next?.id) delete edits[i]
      else if (edit && edit.id === before?.id && edit.t === before.t && next.t !== before.t)
        edits[i] = { ...edit, t: next.t }
    }
    run = { ...run, edits, sacrificed: run.sacrificed || !consoleUsed }
  }
  return {
    ...entry,
    board,
    run,
    encounter: null,
    consoleUsed: consoleUsed || state.consoleUsed,
    pending,
  }
}
