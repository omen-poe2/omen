import { forecast, minimum, paths, recordedRoom, tile } from './engine.mjs'
import { biomes, rooms, offered, medallionRooms } from './rooms.mjs'
import { medallions, recordPlan, runLayout } from './state.mjs'
import { canMark, canUseConsole, chamber, newEncounter, pool } from './encounters.mjs'

const singleRooms = new Set(['architect', 'access', 'sacrifice'])
const inventoryItems = new Set([
  ...Object.keys(medallions).filter((key) => key !== 'add'),
  ...medallionRooms.map((id) => 'add:' + id),
])

function readTile(card, previous) {
  if (card === null) return null
  const id = card?.id
  if (typeof id !== 'string' || !Object.hasOwn(rooms, id) || id === 'sacrificial') return
  const same = previous?.id === id ? previous : null
  const t = card.t ?? same?.t ?? minimum(id)
  const mask = id === 'path' ? (card.mask ?? same?.mask) : 15
  if (!paths.includes(mask) || !Number.isInteger(t) || t < minimum(id) || t > rooms[id].max) return
  if (id === 'path' && previous && !same) return { ...tile(id, t, mask), converted: true }
  return recordedRoom({ ...(same ?? tile(id)), t, mask, ...(card.upgraded === true ? { upgraded: true } : {}) })
}

function readBoard(state, cells) {
  const board = state.run ? Object.assign(state.board.slice(), state.run.edits) : state.board
  const edits = {}
  const seen = new Set()
  for (const [key, card] of Object.entries(cells ?? {})) {
    const i = Number(key)
    if (!Number.isInteger(i) || i < 0 || i >= board.length || key !== String(i)) return
    const old = state.board[i]
    const corrected =
      old && old.id === card?.id && (board[i]?.id !== card.id || (card.t === old.t && board[i].t !== old.t))
    const next = readTile(card, corrected ? old : board[i])
    if (i === 76 && !(next?.id === 'path' && next.mask & 4)) continue
    if (next === undefined) return
    if (i !== 76 && next?.id === 'path' && typeof card.converted === 'boolean') next.converted = card.converted
    if (singleRooms.has(next?.id)) {
      if (seen.has(next.id)) return
      seen.add(next.id)
    }
    edits[i] = next
  }
  board.forEach((card, i) => {
    if (seen.has(card?.id) && !Object.hasOwn(edits, i)) edits[i] = null
  })
  return edits
}

function updateRun(state, edits) {
  const run = { ...state.run, edits: { ...state.run.edits } }
  const retain = []
  for (const [i, card] of Object.entries(edits)) {
    const old = state.board[i]
    if (
      card?.id === old?.id &&
      card?.mask === old?.mask &&
      card?.t === old?.t &&
      card?.converted === old?.converted &&
      card?.upgraded === old?.upgraded
    ) {
      delete run.edits[i]
      if (card) retain.push(i)
    } else run.edits[i] = card
  }
  const projected = runLayout({ ...state, run }).board
  for (const i of retain) {
    const card = edits[i]
    if (projected[i]?.id !== card.id || projected[i].t !== card.t) run.edits[i] = card
  }
  return run
}

export function confirmedTurn(state, plan) {
  if (state.phase !== 'review' || !plan || state.run || state.encounter) return null
  const turn = recordPlan(state, plan, plan.reroll)
  if (!turn || (turn.run && turn.run.step !== 'update')) return null
  return { ...state, ...turn }
}

const earlyRewards = ['reward', 'augments', 'uniques']

function fillConsole(state, rewards, lit, opts = {}) {
  const { encounter, board } = state
  const allowCold = opts.allowCold === true
  if (
    encounter
      ? encounter.kind !== 'console'
      : state.run?.step === 'atziri' || (!allowCold && !canUseConsole(state))
  )
    return null
  const event = { ...newEncounter('console', state.atlasReady), ...encounter, review: false, picks: undefined }
  const keep = !rewards || (rewards.partial && event.cards.length)
  const ids = (keep ? event.cards : rewards.items).flatMap((c) => (c ? [c.id] : []))
  if (ids.some((id) => biomes.includes(id))) event.secrets = true
  if (ids.includes('access')) event.area = '75+'
  else if (event.area === 'Present' && ids.some((id) => !earlyRewards.includes(id))) event.area = 'Below 75'
  if (allowCold && !pool(board, event).length) event.coldPaste = true
  const allowed = pool(board, event)
  if (!allowed.length) return null
  event.cards = ids
    .filter((id, i) => allowed.includes(id) && (id !== 'access' || ids.indexOf(id) === i))
    .slice(0, 12)
    .map((id) => ({ id }))
  event.tiles = (lit.length ? lit : event.tiles).filter((i) => canMark(board, 'console', i))
  return { ...state, phase: 'plan', encounter: event }
}

export function openedTurn(state, plan) {
  if (state.phase !== 'review' || !plan || plan.reroll) return state
  return { ...state, ...recordPlan(state, plan) }
}

export function applyRewards(state, { board, uncertain = [], rewards, lit = [], inventory }, opts = {}) {
  const cells = Object.fromEntries(Object.entries(board ?? {}).filter(([i]) => !uncertain.includes(Number(i))))
  const edits = readBoard({ ...state, run: null }, cells) ?? {}
  const nextBoard = Object.assign(state.board.slice(), edits)
  let nextInv = state.inventory
  if (inventory && !inventory.partial && Array.isArray(inventory.items)) {
    const cleanInv = inventory.items.filter((k) => typeof k === 'string' && inventoryItems.has(k))
    if (cleanInv.length === inventory.items.length && cleanInv.length <= 6) nextInv = cleanInv
  }
  const seen = { ...state, board: nextBoard, inventory: nextInv }
  const kept = ([i]) => seen.board[i]?.id === state.board[i]?.id
  if (state.run) seen.run = { ...state.run, edits: Object.fromEntries(Object.entries(state.run.edits).filter(kept)) }
  if (state.pending) seen.pending = { ...state.pending, sent: forecast(seen.board).count }
  return fillConsole(seen, rewards, lit, opts) ?? fillConsole(state, rewards, lit, opts)
}

export function applyCapture(state, capture) {
  if (state.encounter || (state.run && state.run.step !== 'update')) return state
  const { board, hand, inventory } = capture
  const edits = readBoard(state, board)
  if (!edits) return state
  const hasBoard = Object.keys(edits).length > 0
  if (!hasBoard && !hand && !inventory) return state
  const next = { ...state, skipReroll: false, tryOne: false }
  if (inventory != null) {
    if (!Array.isArray(inventory) || inventory.length > 6) return state
    next.inventory = [...inventory]
    if (!next.inventory.every((k) => inventoryItems.has(k))) return state
  }
  if (state.run) next.run = updateRun(state, edits)
  else {
    next.board = Object.assign(state.board.slice(), edits)
    const ready = next.board[76]?.id === 'path' && next.board[76].mask & 4
    const missing = state.rush && !next.board.some((c) => c?.id === 'architect' || c?.id === 'access')
    next.phase = ready && !missing && (state.phase !== 'setup' || hasBoard) ? 'plan' : 'setup'
  }
  if (hand != null) {
    if (!Array.isArray(hand) || hand.length > 12) return state
    const cards = Array.from(hand)
      .filter((card) => card?.id !== 'sacrificial')
      .map((card) => readTile(card))
    if (!cards.every((card) => offered.includes(card?.id))) return state
    const sacrifices = cards.filter((card) => card.id === 'sacrifice').length
    if (
      sacrifices > 1 ||
      (sacrifices && (next.run ? runLayout(next).board : next.board).some((c) => c?.id === 'sacrifice'))
    )
      return state
    next.hand = cards
    next.redraw = 0
    if (cards.length < hand.length && !next.run && next.phase === 'plan' && chamber(next.board) >= 0)
      next.encounter = newEncounter('altar', next.atlasReady)
  }
  if (capture.rewards && next.phase === 'plan' && !next.run)
    return fillConsole(next, capture.rewards, capture.lit ?? []) ?? next
  return next
}
