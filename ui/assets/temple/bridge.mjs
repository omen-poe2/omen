// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Upstream: https://github.com/HonorCodes/a-temple-solver (Omen PoE 2 1.0.1 facade & coach)

import { biomes, rooms, offered, restricted, medallionRooms } from './rooms.mjs'
import { adj, connects, coord, direction, linked, reachable } from './connections.mjs'
import { blank, encodeLayout, layoutGuide, layoutOf, readCode } from './target.mjs'
import { buildOrder, decodeLayout, layoutBoard, openTiles, putRoom, takeRoom } from './blueprint.mjs'
import {
  atlasRules,
  atziriDoor,
  defaultFarm,
  device,
  displayedTotals,
  farmValue,
  forecast,
  labels,
  paths,
  pathName,
  place,
  rewardValue,
  rewardWorth,
  royalAtRisk,
  snakeGuide,
  tile,
  vulnerableSpies,
} from './engine.mjs'
import { bossRoute, doorsNeed } from './rush.mjs'
import {
  architect,
  canMark,
  canUseConsole,
  chamber,
  encounterPlan,
  newEncounter,
  planEncounter,
  pool,
} from './encounters.mjs'
import {
  amendRun,
  applyEncounter,
  beginRun,
  canRecordExposedRun,
  canRerollReward,
  completeRun,
  demo,
  editTile,
  initial,
  medallions,
  planTurn,
  recordExposedRun,
  recordPlan,
  recordRoomMedallion,
  restore,
  restoreRunTile,
  roomMedallions,
  runLayout,
  skipFight,
  submitHand,
  waystonePlan,
  waystoneSettings,
} from './state.mjs'
import { juatalotliSources, spareMedallion, wishes } from './wishes.mjs'
import { artwork, medallionArt, roman } from './icons.mjs'
import { imageData, loadTemplates } from './capture-match.mjs'
import { readScreenshot } from './capture-read.mjs'
import { applyCapture, applyRewards, confirmedTurn, openedTurn } from './capture-state.mjs'

// ---------------------------------------------------------------------------
// Re-exports for Omen UI (tools_temple.js) and tests
// ---------------------------------------------------------------------------

export {
  // State & lifecycle
  restore as restoreState,
  editTile,
  planTurn as planTurnSync,
  submitHand,
  recordPlan,
  beginRun,
  runLayout,
  amendRun,
  restoreRunTile,
  completeRun,
  applyEncounter,
  recordRoomMedallion,
  roomMedallions,
  recordExposedRun,
  canRecordExposedRun,
  medallions,
  waystonePlan,
  waystoneSettings,
  canRerollReward,
  skipFight,
  // Encounters
  newEncounter,
  encounterPlan,
  planEncounter,
  canUseConsole,
  pool,
  canMark,
  chamber,
  architect,
  // Layout & blueprint builder
  blank,
  encodeLayout,
  readCode,
  decodeLayout,
  layoutBoard,
  layoutOf,
  layoutGuide,
  openTiles,
  putRoom,
  takeRoom,
  buildOrder,
  // Rooms, geometry & scoring
  coord,
  adj,
  connects,
  linked,
  reachable,
  direction,
  rooms,
  biomes,
  offered,
  restricted,
  medallionRooms,
  paths,
  pathName,
  tile,
  roman,
  forecast,
  displayedTotals,
  labels,
  rewardValue,
  rewardWorth,
  farmValue,
  defaultFarm,
  snakeGuide,
  bossRoute,
  doorsNeed,
  // Wishes
  wishes,
  spareMedallion,
  juatalotliSources,
}

// ---------------------------------------------------------------------------
// Omen PoE 2 1.0.1 state helpers & metadata
// ---------------------------------------------------------------------------

export function createOmenConfig(overrides = {}) {
  return {
    preferredBiome: null,
    richesOfTheEmpire: false,
    protectedTreasures: false,
    economyWeights: null,
    juatalotliDropFix: true,
    ...(overrides && typeof overrides === 'object' ? overrides : {}),
  }
}

export function initialState(omenOverrides) {
  return {
    ...initial(),
    omen: createOmenConfig(omenOverrides),
  }
}

export function demoState(omenOverrides) {
  return {
    ...demo(),
    omen: createOmenConfig(omenOverrides),
  }
}

export function tileIconUrl(id) {
  const file = artwork[id]
  return file ? new URL('./assets/' + file + '.webp', import.meta.url).href : null
}

export function medallionIconUrl(item) {
  if (!item || typeof item !== 'string') return null
  const kind = item.split(':')[0]
  const file = medallionArt[kind]
  return file ? new URL('./assets/' + file + '.webp', import.meta.url).href : null
}

export const PLAIN_MEDALLION_MAP = {
  lock: {
    id: 'lock',
    vaaliName: 'Juatalotli',
    label: 'Protect Room (Juatalotli)',
    shortLabel: 'Protect Room',
    action: 'Protect a room or Path from collapsing',
    description: 'Protects one room or Path from its next destabilisation.',
  },
  upgrade: {
    id: 'upgrade',
    vaaliName: 'Quipolatl',
    label: 'Upgrade +1 Tier (Quipolatl)',
    shortLabel: 'Upgrade +1 Tier',
    action: 'Raise a room by one tier',
    description: 'Permanently raises a room by one tier (usable once per room).',
  },
  reroll: {
    id: 'reroll',
    vaaliName: 'Puhuarte',
    label: 'Reroll Hand (Puhuarte)',
    shortLabel: 'Reroll Hand',
    action: 'Reroll all unplaced normal cards',
    description: 'Redraws every unplaced normal room card and Path in your current hand.',
  },
  add: {
    id: 'add',
    vaaliName: 'Uromoti',
    label: 'Bonus Room Card (Uromoti)',
    shortLabel: 'Bonus Room',
    action: 'Place the stored room card',
    description: 'Places the room card stored on this medallion onto the temple board.',
  },
  extra: {
    id: 'extra',
    vaaliName: 'Estazunti',
    label: 'Extra Architect Reward (Estazunti)',
    shortLabel: 'Extra Reward',
    action: 'Apply to the Architect before opening',
    description: "Adds +1 reward slot at Xipocado's Console when you defeat the Architect.",
  },
  reward: {
    id: 'reward',
    vaaliName: 'Hayoxi',
    label: 'Reroll Reward Vault (Hayoxi)',
    shortLabel: 'Reroll Vault',
    action: 'Reroll one unwanted reward room',
    description: 'Rerolls one Architect reward room on your board before you open the temple.',
  },
  waystone: {
    id: 'waystone',
    vaaliName: 'Zantipi',
    label: '+1 Waystone Mod (Zantipi)',
    shortLabel: '+1 Waystone Mod',
    action: 'Add a Waystone modifier',
    description: 'Adds a random Waystone modifier to the temple (up to 8 max).',
  },
}

export const ROOM_BENCH_GUIDE = {
  vault: {
    roomId: 'vault',
    device: 'Central Vault Chest',
    destabilises: true,
    minTier: 1,
    currencyItem: null,
    safeAction: 'Clear monsters and outer chests safely (+25% monster item rarity).',
    dangerAction: 'DO NOT open the central vault chest — it destabilises and removes the Treasure Vault.',
  },
  alchemy: {
    roomId: 'alchemy',
    device: 'Soul Core Infuser',
    destabilises: true,
    minTier: 3,
    safeBossTier: 4,
    currencyItem: 'Core Destabiliser',
    safeAction: 'Kill T4 Alchemy Lab boss safely — drops extra Soul Cores without destabilising.',
    dangerAction: 'DO NOT click the Soul Core Infuser bench (T3/T4) unless cashing out — it destabilises the Lab.',
  },
  corruption: {
    roomId: 'corruption',
    device: 'Corruption Altar',
    destabilises: true,
    minTier: 3,
    currencyItem: "Architect's Orb",
    safeAction: 'Clear rare monsters safely for extra modifier drops.',
    dangerAction: 'DO NOT click the T3/T4 Corruption Altar unless cashing out — it destabilises the room.',
  },
  sacrifice: {
    roomId: 'sacrifice',
    device: 'Morphology Mechanism',
    destabilises: true,
    minTier: 3,
    currencyItem: 'Vaal Cultivation Orb',
    safeAction: 'Clear rare chests safely without clicking the bench.',
    dangerAction: 'DO NOT click the T3/T4 Morphology Mechanism unless cashing out — it destabilises the chamber.',
  },
  thaumaturge: {
    roomId: 'thaumaturge',
    device: 'Gem Corrupter',
    destabilises: true,
    minTier: 3,
    currencyItem: 'Crystallised Corruption',
    safeAction: 'Keep alive to amplify Corruption, Treasure Vault, and Sacrificial Chambers.',
    dangerAction: 'DO NOT click the T3/T4 Gem Corrupter unless cashing out — it destabilises the Thaumaturge.',
  },
  smithy: {
    roomId: 'smithy',
    device: 'Masterwork Forge',
    destabilises: false,
    minTier: 3,
    safeBossTier: 4,
    currencyItem: 'Vaal Infuser',
    safeAction: 'Take the free Vaal Infuser from the T3/T4 Masterwork Forge — SAFE, does not destabilise the room. T4 boss drops bonus loot.',
    dangerAction: null,
  },
  surgeon: {
    roomId: 'surgeon',
    device: 'Transcendent Limb Bench',
    destabilises: false,
    minTier: 3,
    currencyItem: null,
    safeAction: 'Use the Transcendent Limb bench (T3 grants 1 mod, T4 grants 2) — SAFE, does not destabilise the room.',
    dangerAction: null,
  },
  extraction: {
    roomId: 'extraction',
    device: 'Extraction Bench',
    destabilises: true,
    minTier: 1,
    currencyItem: 'Orb of Extraction',
    safeAction: 'Loot/use Extraction Chamber (recover socketed augments; reward room clears after run).',
    dangerAction: null,
  },
  reward: {
    roomId: 'reward',
    device: "Kishara's Currency Chests",
    destabilises: true,
    minTier: 1,
    currencyItem: 'Currency Chests',
    safeAction: "Loot all currency chests in Kishara's Vault (reward room clears after run).",
    dangerAction: null,
  },
  gems: {
    roomId: 'gems',
    device: 'Vault of Reverence',
    destabilises: true,
    minTier: 1,
    currencyItem: 'Lineage Support Gem',
    safeAction: 'Loot the Lineage Support Gem cache (reward room clears after run).',
    dangerAction: null,
  },
  augments: {
    roomId: 'augments',
    device: "Jiquani's Rune Cache",
    destabilises: true,
    minTier: 1,
    currencyItem: 'Perfect Runes / Soul Cores',
    safeAction: "Loot the Rune / Soul Core cache in Jiquani's Vault (reward room clears after run).",
    dangerAction: null,
  },
  tablets: {
    roomId: 'tablets',
    device: 'Tablet Research Bench',
    destabilises: true,
    minTier: 1,
    currencyItem: 'Corrupted Tablet',
    safeAction: 'Corrupt a Precursor Tablet if you brought one (reward room clears after run).',
    dangerAction: null,
  },
  uniques: {
    roomId: 'uniques',
    device: 'Ancient Reliquary',
    destabilises: true,
    minTier: 1,
    currencyItem: 'Unique Item',
    safeAction: 'Loot the Ancient Reliquary unique chest (reward room clears after run).',
    dangerAction: null,
  },
}

export const CAPTURE_PROBLEMS = {
  picture: 'This file cannot be decoded as an image. Paste or upload a PNG, JPEG, or WebP screenshot.',
  icons: 'Template icons failed to load. Check local asset hosting and try again.',
  hidden: 'Canvas readback is scrambled by browser privacy settings. Allow canvas access for this view.',
  small: 'Screenshot resolution is too small to read accurately. Use the original game screenshot.',
  unclear: 'Many tiles are unclear. Use an uncropped screenshot with HDR turned off.',
  oversized: 'Image exceeds 150 MB. Crop to the game window or save as JPEG/PNG.',
  unknown: 'Unable to parse screenshot. Try another capture with the Temple Console clearly visible.',
}

export function formatCompassExits(mask) {
  const dirs = [
    [1, 'NE'],
    [2, 'SE'],
    [4, 'SW'],
    [8, 'NW'],
  ]
  return dirs.filter(([bit]) => mask & bit).map(([, name]) => name).join(' · ')
}

export function formatMedallionPlain(item) {
  if (!item || typeof item !== 'string') return 'Unknown Medallion'
  const [kind, roomId] = item.split(':')
  if (kind === 'add') {
    const roomName = roomId && rooms[roomId] ? rooms[roomId].name : 'Any Room'
    return `Bonus Room: ${roomName} (Uromoti)`
  }
  return PLAIN_MEDALLION_MAP[kind]?.label ?? item
}

// ---------------------------------------------------------------------------
// Persistent Module Workers + Seamless Main-Thread Fallbacks
// ---------------------------------------------------------------------------

let solveWorker = null
let solveWorkerDisabled = false
let solveSeq = 0
const solvePending = new Map()

function failAllPending(map, err) {
  for (const [, entry] of map) entry.reject(err)
  map.clear()
}

function getSolveWorker() {
  if (solveWorkerDisabled || typeof Worker === 'undefined') return null
  if (solveWorker) return solveWorker
  try {
    const worker = new Worker(new URL('./route.mjs', import.meta.url), { type: 'module' })
    worker.onmessage = ({ data }) => {
      if (data && typeof data === 'object' && 'id' in data) {
        const entry = solvePending.get(data.id)
        if (!entry) return
        solvePending.delete(data.id)
        if (data.error) entry.reject(new Error(data.error))
        else entry.resolve(data.plan)
      }
    }
    worker.onerror = () => {
      solveWorkerDisabled = true
      try {
        worker.terminate()
      } catch {}
      solveWorker = null
      const pending = [...solvePending.values()]
      solvePending.clear()
      for (const entry of pending) {
        try {
          entry.resolve(planTurn(entry.state))
        } catch (err) {
          entry.reject(err)
        }
      }
    }
    solveWorker = worker
    return worker
  } catch {
    solveWorkerDisabled = true
    return null
  }
}

export async function solveTemple(state) {
  const worker = getSolveWorker()
  if (!worker) return planTurn(state)
  const id = ++solveSeq
  return new Promise((resolve, reject) => {
    solvePending.set(id, { resolve, reject, state })
    try {
      worker.postMessage({ id, state })
    } catch {
      solvePending.delete(id)
      solveWorkerDisabled = true
      try {
        worker.terminate()
      } catch {}
      solveWorker = null
      try {
        resolve(planTurn(state))
      } catch (err) {
        reject(err)
      }
    }
  })
}

let captureWorker = null
let captureWorkerDisabled = false
let captureSeq = 0
const capturePending = new Map()
let mainTemplatesPromise = null

function canvasScrambled(context) {
  context.fillStyle = 'rgb(60, 120, 180)'
  context.fillRect(0, 0, 4, 4)
  const { data } = context.getImageData(0, 0, 4, 4)
  return data.some((level, i) => Math.abs(level - [60, 120, 180, 255][i % 4]) > 12)
}

async function decodeMainThread(blob) {
  if (typeof createImageBitmap !== 'function') throw 'picture'
  const bitmap = await createImageBitmap(blob).catch(() => {
    throw 'picture'
  })
  try {
    const scale = Math.min(1, 2400 / bitmap.height, 5400 / bitmap.width)
    const w = Math.round(bitmap.width * scale)
    const h = Math.round(bitmap.height * scale)
    let surface
    if (typeof OffscreenCanvas !== 'undefined') {
      surface = new OffscreenCanvas(w, h)
    } else if (typeof document !== 'undefined' && typeof document.createElement === 'function') {
      surface = document.createElement('canvas')
      surface.width = w
      surface.height = h
    } else {
      throw 'unknown'
    }
    const context = surface.getContext('2d', { willReadFrequently: true })
    if (!context) throw 'unknown'
    if (canvasScrambled(context)) throw 'hidden'
    context.clearRect(0, 0, w, h)
    context.drawImage(bitmap, 0, 0, w, h)
    return imageData(context.getImageData(0, 0, w, h))
  } finally {
    bitmap.close?.()
  }
}

async function readAssetMainThread(path) {
  const url = new URL(path, import.meta.url)
  const response = await fetch(url).catch(() => null)
  if (!response?.ok) throw 'icons'
  return decodeMainThread(await response.blob())
}

function getMainTemplates() {
  if (!mainTemplatesPromise) {
    mainTemplatesPromise = loadTemplates(readAssetMainThread).catch((problem) => {
      mainTemplatesPromise = null
      throw problem
    })
  }
  return mainTemplatesPromise
}

async function parseScreenshotMainThread(blob) {
  try {
    const [image, templates] = await Promise.all([decodeMainThread(blob), getMainTemplates()])
    return readScreenshot(image, templates)
  } catch (problem) {
    const code = typeof problem === 'string' ? problem : 'unknown'
    return { error: code, message: CAPTURE_PROBLEMS[code] ?? CAPTURE_PROBLEMS.unknown }
  }
}

function getCaptureWorker() {
  if (captureWorkerDisabled || typeof Worker === 'undefined' || typeof OffscreenCanvas === 'undefined') {
    return null
  }
  if (captureWorker) return captureWorker
  try {
    const worker = new Worker(new URL('./capture-worker.mjs', import.meta.url), { type: 'module' })
    worker.onmessage = ({ data }) => {
      if (data && typeof data === 'object' && 'id' in data) {
        const entry = capturePending.get(data.id)
        if (!entry) return
        capturePending.delete(data.id)
        if (data.error) {
          entry.resolve({
            error: data.error,
            message: CAPTURE_PROBLEMS[data.error] ?? CAPTURE_PROBLEMS.unknown,
          })
        } else {
          entry.resolve(data.result)
        }
      }
    }
    worker.onerror = () => {
      captureWorkerDisabled = true
      try {
        worker.terminate()
      } catch {}
      captureWorker = null
      const pending = [...capturePending.values()]
      capturePending.clear()
      for (const entry of pending) {
        parseScreenshotMainThread(entry.blob).then(entry.resolve, entry.reject)
      }
    }
    captureWorker = worker
    return worker
  } catch {
    captureWorkerDisabled = true
    return null
  }
}

export async function parseScreenshotBlob(blob) {
  if (!blob || (typeof blob !== 'object')) {
    return { error: 'picture', message: CAPTURE_PROBLEMS.picture }
  }
  if (typeof blob.size === 'number' && blob.size > 150 * 1024 * 1024) {
    return { error: 'oversized', message: CAPTURE_PROBLEMS.oversized }
  }
  const worker = getCaptureWorker()
  if (!worker) return parseScreenshotMainThread(blob)
  const id = ++captureSeq
  return new Promise((resolve, reject) => {
    capturePending.set(id, { resolve, reject, blob })
    try {
      worker.postMessage({ id, blob })
    } catch {
      capturePending.delete(id)
      captureWorkerDisabled = true
      try {
        worker.terminate()
      } catch {}
      captureWorker = null
      parseScreenshotMainThread(blob).then(resolve, reject)
    }
  })
}

export function disposeTempleWorkers() {
  if (solveWorker) {
    try {
      solveWorker.terminate()
    } catch {}
    solveWorker = null
  }
  if (captureWorker) {
    try {
      captureWorker.terminate()
    } catch {}
    captureWorker = null
  }
  failAllPending(solvePending, new Error('Temple workers disposed'))
  failAllPending(capturePending, new Error('Temple workers disposed'))
}

// ---------------------------------------------------------------------------
// Capture Application Wrapper
// ---------------------------------------------------------------------------

function rewardSummaryNote(captureData, nextState) {
  const { rewards, hidden = [], uncertain = [] } = captureData
  const encounter = nextState?.encounter
  if (!encounter) return ''
  const unread = rewards?.items?.flatMap((c, i) => (c ? [] : [i + 1])) ?? []
  if (!encounter.cards.length) return 'No offered reward cards detected. Select the cards shown in game.'
  if (!encounter.tiles.length) {
    return "Xipocado's Console detected, but 0 green slots were glowing. In game: click Continue on Doryani, click any reward card on the left so valid empty tiles glow green, then press Ctrl+V (or click those green tiles on the board)."
  }
  if (rewards?.partial) return 'Reward card list looks cropped. Check for missing cards.'
  if (unread.length) return 'Could not read reward card ' + unread.join(' and ') + '. Verify in list.'
  if (hidden.length || uncertain.length) {
    return 'Part of the board was covered (e.g. Doryani dialog). Dismiss dialogs if any glowing tiles were missed.'
  }
  return ''
}

export function applyCaptureResult(state, plan, captureData, choices = {}) {
  if (!captureData || captureData.error) {
    const code = captureData?.error ?? 'unknown'
    return {
      state,
      applied: false,
      needsReview: false,
      uncertainCount: 0,
      conflictCount: 0,
      openEncounter: false,
      encounterKind: null,
      error: code,
      summary: captureData?.message ?? CAPTURE_PROBLEMS[code] ?? CAPTURE_PROBLEMS.unknown,
    }
  }

  let base = state
  if (choices.confirmPreviousTurn) {
    const finished = confirmedTurn(state, plan)
    if (finished) base = finished
  }

  const savedBoard = base.run ? runLayout(base).board : base.board
  const conflicts = { ...(captureData.conflicts ?? {}) }
  const uncertain = Array.isArray(captureData.uncertain) ? captureData.uncertain.slice() : []
  for (const slot of Object.keys(conflicts)) {
    const i = Number(slot)
    const previous = savedBoard[i]
    if (previous && (previous.id !== 'path' || previous.converted)) delete conflicts[slot]
    else if (!uncertain.includes(i)) uncertain.push(i)
  }
  const conflictCount = Object.keys(conflicts).length

  // Console / Architect Rewards path (supports cold-paste straight from Xipocado's Console!)
  const hasRewardCards = Boolean(
    captureData.rewards && Array.isArray(captureData.rewards.items) && captureData.rewards.items.some(Boolean),
  )
  const isConsole =
    Boolean(choices.atConsole) ||
    hasRewardCards ||
    Boolean(captureData.rewards && base.phase !== 'setup' && (base.run || !uncertain.length))

  if (isConsole) {
    const readable = !captureData.hand && (captureData.rewards || captureData.lit?.length)
    const allowCold = Boolean(hasRewardCards && !base.consoleUsed)
    const next = readable ? applyRewards(openedTurn(base, plan), captureData, { allowCold }) : null
    if (next) {
      const cardCount = next.encounter?.cards?.length ?? 0
      const litCount = next.encounter?.tiles?.length ?? 0
      const note = rewardSummaryNote(captureData, next)
      return {
        state: next,
        applied: true,
        needsReview: false,
        uncertainCount: uncertain.length,
        conflictCount,
        openEncounter: true,
        encounterKind: next.encounter?.kind ?? 'console',
        note,
        summary: note || `Architect's Console detected: ${cardCount} reward card(s), ${litCount} lit tile(s).`,
      }
    }
    if (choices.atConsole || base.run) {
      const reason = captureData.hand
        ? "Screenshot shows normal room cards, not the Architect's Console."
        : !captureData.board
          ? 'No temple board found. Show the whole board with Atziri or the entrance visible.'
          : captureData.rewards && base.consoleUsed
            ? 'This console was already used for the current run.'
            : captureData.rewards
              ? 'The Architect is not connected on your board yet.'
              : 'No offered reward cards or lit tiles detected. Click a reward card in game first.'
      return {
        state: base,
        applied: false,
        needsReview: false,
        uncertainCount: uncertain.length,
        conflictCount,
        openEncounter: false,
        encounterKind: null,
        error: 'console',
        summary: reason,
      }
    }
  }

  if (!captureData.board && !captureData.hand && !captureData.inventory) {
    return {
      state: base,
      applied: false,
      needsReview: false,
      uncertainCount: 0,
      conflictCount: 0,
      openEncounter: false,
      encounterKind: null,
      error: captureData.width && captureData.width < 700 ? 'small' : 'empty',
      summary:
        captureData.width && captureData.width < 700
          ? CAPTURE_PROBLEMS.small
          : 'No temple board, cards, or medallions detected in screenshot.',
    }
  }

  const useBoard = choices.applyBoard ?? Boolean(captureData.board)
  const useHand = choices.applyHand ?? Boolean(captureData.hand && !captureData.hand.partial)
  const useInventory = choices.applyInventory ?? Boolean(captureData.inventory && !captureData.inventory.partial)

  let trayUncertain = 0
  if (useHand && captureData.hand?.items) {
    trayUncertain += captureData.hand.items.filter((x) => !x).length
  }
  if (useInventory && captureData.inventory?.items) {
    trayUncertain += captureData.inventory.items.filter((x) => !x).length
  }
  const boardUncertain = useBoard ? uncertain.length : 0
  const uncertainCount = boardUncertain + trayUncertain
  const needsReview = uncertainCount > 0 || (useBoard && conflictCount > 0)

  const patch = {}
  if (useBoard && captureData.board) {
    if (choices.forceApply && uncertain.length) {
      const skipSet = new Set(uncertain)
      patch.board = Object.fromEntries(
        Object.entries(captureData.board).filter(([k]) => !skipSet.has(Number(k))),
      )
    } else {
      patch.board = captureData.board
    }
  }
  if (useHand && captureData.hand?.items) {
    patch.hand = choices.forceApply ? captureData.hand.items.filter(Boolean) : captureData.hand.items
  }
  if (useInventory && captureData.inventory?.items) {
    patch.inventory = choices.forceApply
      ? captureData.inventory.items.filter(Boolean)
      : captureData.inventory.items
  }
  if (captureData.rewards) {
    patch.rewards = captureData.rewards
    patch.lit = captureData.lit ?? []
  }

  if (needsReview && !choices.forceApply) {
    const parts = []
    if (boardUncertain) parts.push(`${boardUncertain} tile${boardUncertain === 1 ? '' : 's'}`)
    if (trayUncertain) parts.push(`${trayUncertain} tray slot${trayUncertain === 1 ? '' : 's'}`)
    if (conflictCount) parts.push(`${conflictCount} path conflict${conflictCount === 1 ? '' : 's'}`)
    return {
      state: base,
      applied: false,
      needsReview: true,
      uncertainCount,
      conflictCount,
      openEncounter: false,
      encounterKind: null,
      conflicts,
      uncertain,
      summary: `Needs quick review: ${parts.join(', ')}.`,
    }
  }

  // Seamless post-close Temple sync:
  // When the player leaves & closes the Temple in-game, rooms collapse/regenerate and a new hand is dealt.
  // Allow pasting that fresh Console screenshot directly from ANY in-run step ('architect' / 'atziri' / 'update')
  // (or recovering from a stale open encounter) and auto-complete the run so the next turn solves immediately!
  let captureBase = base
  if (captureBase.encounter && patch.board && Array.isArray(patch.hand) && patch.hand.length > 0 && !hasRewardCards) {
    captureBase = { ...captureBase, encounter: null }
  }
  if (captureBase.run && captureBase.run.step !== 'update' && (patch.board || patch.hand)) {
    captureBase = { ...captureBase, run: { ...captureBase.run, step: 'update' } }
  }

  let next = applyCapture(captureBase, patch)
  const applied = next !== captureBase
  let autoCompletedRun = false
  let collapsedCount = 0
  if (applied && next.run && patch.board && Array.isArray(patch.hand) && patch.hand.length > 0) {
    const rl = runLayout(next)
    collapsedCount = Array.isArray(rl.changes) ? rl.changes.length : 0
    const completed = completeRun(next, rl.board)
    next = { ...next, ...completed, phase: 'plan' }
    autoCompletedRun = true
  }

  const parts = []
  if (patch.board) {
    const tilesSeen = Object.values(patch.board).filter(Boolean).length
    parts.push(`${tilesSeen} tile${tilesSeen === 1 ? '' : 's'}`)
  }
  if (patch.hand) parts.push(`${patch.hand.length} card${patch.hand.length === 1 ? '' : 's'}`)
  if (patch.inventory) parts.push(`${patch.inventory.length} medallion${patch.inventory.length === 1 ? '' : 's'}`)
  const openEncounter = Boolean(next.encounter)
  const summaryText = autoCompletedRun
    ? `Temple close synced (${collapsedCount} room change${collapsedCount === 1 ? '' : 's'}, ${patch.hand.length} new card${patch.hand.length === 1 ? '' : 's'}) — next turn ready!`
    : applied
      ? `Applied screenshot: ${parts.join(', ') || 'board updated'}.`
      : 'No valid changes applied — check for duplicate chambers or invalid cards.'
  return {
    state: next,
    applied,
    needsReview,
    uncertainCount,
    conflictCount,
    openEncounter,
    encounterKind: next.encounter?.kind ?? null,
    autoCompletedRun,
    collapsedCount,
    conflicts,
    uncertain,
    summary: summaryText,
  }
}

// ---------------------------------------------------------------------------
// Live Economy Price Formatting Helpers
// ---------------------------------------------------------------------------

function lookupRoomPrice(economy, roomId, omen) {
  if (!economy || typeof economy !== 'object') return null
  const table = economy.roomValues ?? economy.room_values ?? economy.rooms ?? null
  const entry = table?.[roomId]
  if (entry == null) return null

  const divineEx = Number(economy.divineEx ?? economy.divine_ex ?? economy.divine_rate ?? 0)
  let rawEx = 0
  let rawDiv = 0
  let itemName = ROOM_BENCH_GUIDE[roomId]?.currencyItem ?? null

  if (typeof entry === 'number' && Number.isFinite(entry)) {
    rawEx = entry
  } else if (typeof entry === 'object') {
    const exCandidate = entry.ex ?? entry.estEx ?? entry.est_ex ?? entry.exalted ?? entry.valueEx ?? entry.value_ex ?? entry.chaos ?? 0
    const divCandidate = entry.div ?? entry.estDiv ?? entry.est_div ?? entry.divine ?? entry.valueDiv ?? entry.value_div ?? 0
    rawEx = Number.isFinite(Number(exCandidate)) ? Number(exCandidate) : 0
    rawDiv = Number.isFinite(Number(divCandidate)) ? Number(divCandidate) : 0
    itemName = entry.item ?? entry.anchorItem ?? entry.anchor_item ?? entry.itemName ?? entry.item_name ?? entry.currency ?? itemName
  }

  if (!rawDiv && rawEx > 0 && divineEx > 0) rawDiv = rawEx / divineEx
  if (!rawEx && rawDiv > 0 && divineEx > 0) rawEx = rawDiv * divineEx
  if (rawEx <= 0 && rawDiv <= 0) return null

  const isRestricted = restricted.includes(roomId)
  const mult = (omen?.richesOfTheEmpire ? 1.15 : 1) * (omen?.protectedTreasures && isRestricted ? 1.5 : 1)
  const ex = rawEx * mult
  const div = rawDiv * mult

  const priceText = formatCurrencyAmount(ex, div)
  return {
    ex: Math.round(ex),
    div: Number(div.toFixed(2)),
    rawEx: Math.round(rawEx),
    rawDiv: Number(rawDiv.toFixed(2)),
    itemName,
    priceText,
    richesBoosted: Boolean(omen?.richesOfTheEmpire),
    protectedBoosted: Boolean(omen?.protectedTreasures && isRestricted),
  }
}

function formatCurrencyAmount(ex, div) {
  if (div >= 0.5) {
    const divStr = div.toFixed(2).replace(/\.00$/, '')
    return ex >= 1 ? `${divStr} Div (~${Math.round(ex)} Ex)` : `${divStr} Div`
  }
  if (ex >= 1) return `${Math.round(ex)} Ex`
  if (div > 0) return `${div.toFixed(2)} Div`
  return ''
}

// ---------------------------------------------------------------------------
// Placement Reason Explainer (Zero-Jargon)
// ---------------------------------------------------------------------------

function explainPlacement(beforeBoard, afterBoard, card, i, plan, omen) {
  const placed = afterBoard[i]
  const beforeActive = reachable(beforeBoard)
  const afterActive = reachable(afterBoard)

  // 1. Direct barracks conversion of the placed Garrison
  if (card.id === 'garrison' && placed?.id === 'legion') {
    const spy = adj[i].find((j) => beforeBoard[j]?.id === 'spymaster')
    return `Next to Spymaster ${spy !== undefined ? coord(spy) : ''} -> converts into Legion Barracks II.`.replace('  ', ' ')
  }
  if (card.id === 'garrison' && placed?.id === 'transcendent') {
    const lab = adj[i].find((j) => beforeBoard[j]?.id === 'synth')
    return `Next to Synthflesh Lab ${lab !== undefined ? coord(lab) : ''} -> converts into Transcendent Barracks II.`.replace('  ', ' ')
  }

  // 2. Placing Spymaster / Synthflesh Lab converts adjacent Garrison(s)
  const convertedNeighbors = adj[i].filter(
    (j) => beforeBoard[j] && afterBoard[j] && beforeBoard[j].id !== afterBoard[j].id,
  )
  if (convertedNeighbors.length) {
    const first = convertedNeighbors[0]
    return `Converts adjacent ${rooms[beforeBoard[first].id].name} at ${coord(first)} -> ${rooms[afterBoard[first].id].name} ${roman[afterBoard[first].t]}.`
  }

  // 3. Connects Atziri door / Royal Access / Architect
  const accessIdx = afterBoard.findIndex((c) => c?.id === 'access')
  if (accessIdx >= 0 && afterActive.has(accessIdx) && afterActive.has(atziriDoor) && (!beforeActive.has(accessIdx) || !beforeActive.has(atziriDoor))) {
    return 'Opens the path to Royal Access and Atziri at E1.'
  }
  const bossIdx = afterBoard.findIndex((c) => c?.id === 'architect')
  if (bossIdx >= 0 && !beforeActive.has(bossIdx) && afterActive.has(bossIdx)) {
    return `Connects directly to the Architect at ${coord(bossIdx)}.`
  }

  // 4. Connects a valuable reward vault or preferred biome
  const newlyConnectedRewards = [...afterActive].filter(
    (j) => !beforeActive.has(j) && j !== i && restricted.includes(afterBoard[j]?.id) && afterBoard[j].id !== 'access',
  )
  if (newlyConnectedRewards.length) {
    const bestVault = newlyConnectedRewards.sort(
      (a, b) => rewardWorth(afterBoard[b], omen) - rewardWorth(afterBoard[a], omen),
    )[0]
    return `Connects ${rooms[afterBoard[bestVault].id].name} at ${coord(bestVault)} so you can loot it this run.`
  }

  // 5. Reconnects previously cut-off rooms
  const reconnected = [...afterActive].filter(
    (j) => !beforeActive.has(j) && j !== i && !restricted.includes(afterBoard[j]?.id) && afterBoard[j]?.id !== 'architect',
  )
  if (reconnected.length) {
    return `Reconnects ${reconnected.length} cut-off room${reconnected.length === 1 ? '' : 's'} back to the entrance.`
  }

  // 6. Upgrades neighbor rooms or starts upgraded itself
  const raised = adj[i].filter((j) => beforeBoard[j] && afterBoard[j] && afterBoard[j].t > beforeBoard[j].t)
  if (raised.length) {
    const list = raised
      .slice(0, 2)
      .map((j) => `${rooms[afterBoard[j].id].name} at ${coord(j)} to Tier ${roman[afterBoard[j].t]}`)
      .join(' and ')
    return `Upgrades ${list}.`
  }
  if (placed && placed.t > (card.t ?? 1)) {
    return `Starts at Tier ${roman[placed.t]} from adjacent support rooms.`
  }

  // 7. Rush road step
  if (plan?.route?.tiles?.includes(i)) {
    const targetName = plan.route.stage === 'atziri' ? 'Atziri (E1)' : 'the Architect'
    return `Extends your fastest road toward ${targetName}.`
  }

  // 8. Edge buffer room / Path
  if (card.id === 'path') {
    const compass = formatCompassExits(card.mask)
    return `Opens a ${compass} corridor for future rooms and connections.`
  }
  if (linked(afterBoard, i).length === 1) {
    return 'Absorbs collapse losses on the outer edge while adding temple bonuses.'
  }
  return 'Strengthens your temple layout and adds room bonuses.'
}

// ---------------------------------------------------------------------------
// THE ZERO-JARGON NO-THINKING COACH ENGINE
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Xipocado's Console Per-Card Verdict Engine (Mandatory / Optional / Skip)
// ---------------------------------------------------------------------------

export function buildConsoleVerdicts(state, encPlan, economy = null) {
  const enc = state?.encounter
  if (!enc || enc.kind !== 'console') return null
  const omen = state?.omen ?? null
  const offeredCards = Array.isArray(enc.cards) ? enc.cards : []
  const markedTiles = Array.isArray(enc.tiles) ? enc.tiles : []
  const moves = Array.isArray(encPlan?.moves) ? encPlan.moves : []
  const optionalRaw = Array.isArray(encPlan?.optional) ? encPlan.optional : []
  const needsGreenSlots = markedTiles.length === 0
  const noSafeSlot = Boolean(encPlan?.noSafeSlot)

  const describeCard = (roomId) => {
    const guide = ROOM_BENCH_GUIDE[roomId]
    const price = lookupRoomPrice(economy, roomId, omen)
    return {
      roomName: rooms[roomId]?.name ?? roomId,
      itemName: price?.itemName ?? guide?.currencyItem ?? (roomId === 'access' ? "Unlocks Atziri's Chamber" : ''),
      priceEx: price?.ex ?? 0,
      priceDiv: price?.div ?? 0,
      priceText: price?.priceText ?? '',
      worth: roomId === 'access' ? 999 : rewardWorth(tile(roomId), omen),
      safeAction: guide?.safeAction ?? '',
    }
  }

  const moveByIndex = new Map()
  const mustPlace = []
  const includedOptional = []
  for (const m of moves) {
    moveByIndex.set(m.index, m)
    const rid = m.card?.id
    const meta = describeCard(rid)
    const isPick = m.optional === true
    const entry = {
      index: m.index,
      roomId: rid,
      tileIndex: m.i,
      coord: coord(m.i),
      isPick,
      ...meta,
      reason:
        rid === 'access'
          ? m.i === atziriDoor
            ? "Unlocks Atziri's Chamber directly at E1."
            : 'Best safe slot for Royal Access without exposing it early.'
          : isPick
            ? `Optional vault added to your plan${meta.itemName ? ` (${meta.itemName})` : ''}.`
            : meta.priceText
              ? `High-value reward (${meta.itemName ? meta.itemName + ' · ' : ''}${meta.priceText}) — safe to place now.`
              : `High-value reward${meta.itemName ? ` (${meta.itemName})` : ''} — safe to place now.`,
    }
    if (isPick) includedOptional.push(entry)
    else mustPlace.push(entry)
  }

  const optByIndex = new Map()
  const optionalChoices = []
  for (const m of optionalRaw) {
    if (moveByIndex.has(m.index)) continue
    optByIndex.set(m.index, m)
    const rid = m.card?.id
    const meta = describeCard(rid)
    optionalChoices.push({
      index: m.index,
      roomId: rid,
      tileIndex: m.i,
      coord: coord(m.i),
      replaces: m.replaces ?? null,
      ...meta,
      reason: m.replaces
        ? `Optional safe slot at ${coord(m.i)} (replaces ${rooms[m.replaces]?.name ?? m.replaces}).`
        : rid === 'access'
          ? `Optional Atziri key slot at ${coord(m.i)} — click "+ Place" if you want to chase Atziri.`
          : `Safe side slot at ${coord(m.i)} — optional vault${meta.itemName ? ` (${meta.itemName})` : ''}. Click "+ Place" if you want to loot it, or skip to keep your grid clean.`,
    })
  }
  optionalChoices.sort((a, b) => b.priceEx - a.priceEx || b.worth - a.worth || a.index - b.index)

  const skipCards = []
  const seenAccess = offeredCards.findIndex((c) => c?.id === 'access')
  for (let idx = 0; idx < offeredCards.length; idx++) {
    if (moveByIndex.has(idx) || optByIndex.has(idx)) continue
    const rid = offeredCards[idx]?.id
    if (!rid) continue
    const meta = describeCard(rid)
    let reason = 'Leave unplaced — no safe glowing slot left without blocking your snake or Atziri route.'
    if (needsGreenSlots) {
      reason = 'Click a reward card in game so green tiles glow, then mark those glowing tiles to score this card.'
    } else if (rid === 'access' && seenAccess >= 0 && seenAccess !== idx) {
      reason = 'Duplicate Royal Access card (only 1 Royal Access Chamber can exist on the board).'
    } else if (rid === 'access' && noSafeSlot) {
      reason = 'No safe slot for Royal Access without exposing it — mark more green slots or skip this run.'
    } else if (markedTiles.length <= moves.length) {
      reason = 'All marked glowing slots are already filled by higher-priority cards above.'
    }
    skipCards.push({
      index: idx,
      roomId: rid,
      ...meta,
      reason,
    })
  }

  return {
    mustPlace,
    includedOptional,
    optionalChoices,
    skipCards,
    noSafeSlot,
    needsGreenSlots,
    totalPlaceCount: mustPlace.length + includedOptional.length,
    allDoneNote:
      'You do NOT have to place every offered card. Leave low-value vaults unplaced if you want to keep your snake and Atziri route clean.',
  }
}

export function buildNoThinkingGuide(state, plan, economy = null) {
  const omen = state?.omen ?? null
  const rules = atlasRules(state)
  const farm = state?.farm ?? defaultFarm
  const baseBoard = state?.board ?? Array(81).fill(null)
  const runBoard = plan?.board ?? baseBoard
  const active = reachable(runBoard)
  const beforeActive = reachable(baseBoard)

  const strategy = state?.rush
    ? 'rush'
    : state?.smithies
      ? 'smithies'
      : state?.custom && layoutOf(state)
        ? 'custom'
        : state?.snake !== false
          ? 'snake'
          : 'farm'
  const strategyLabels = {
    rush: 'Rush Boss',
    smithies: 'Smithy Farm',
    custom: 'Custom Layout',
    snake: 'Snake Chain',
    farm: 'Open Farm',
  }

  // --- Summary stats & stat deltas ---
  const beforeForecast = forecast(baseBoard, farm, beforeActive)
  const afterForecast = forecast(runBoard, farm, active)
  const beforeTotals = displayedTotals(baseBoard, beforeActive, rules)
  const afterTotals = displayedTotals(runBoard, active, rules)
  const statOrder = [
    'packs',
    'rare',
    'rarity',
    'rareMods',
    'rareEffect',
    'chestRarity',
    'rareChests',
    'magic',
    'uniqueEffect',
    'humanoidEffect',
    'constructEffect',
    'normalEffect',
    'gold',
    'experience',
    'spyEffect',
    'golemEffect',
    'thaumEffect',
  ]
  const keyBonuses = statOrder
    .map((key) => {
      const before = beforeTotals[key] ?? 0
      const after = afterTotals[key] ?? 0
      return { key, label: labels[key] ?? key, before, after, delta: after - before }
    })
    .filter((entry) => entry.before > 0 || entry.after > 0)

  const customCells = layoutOf(state)
  const guideNote = customCells ? layoutGuide(runBoard, customCells) : snakeGuide(runBoard, state)

  const summaryStats = {
    currentRooms: afterForecast.count,
    beforeRooms: beforeForecast.count,
    targetRooms: farm.target,
    stage: afterForecast.stage,
    runsEstimate: afterForecast.runs,
    mapsEstimate: afterForecast.maps,
    strategy,
    strategyLabel: strategyLabels[strategy],
    guideNote,
    keyBonuses,
  }

  // --- Phase 1: Console Steps ---
  const consoleSteps = []
  let stepNum = 0
  const pushStep = (step) => {
    stepNum += 1
    consoleSteps.push({
      num: stepNum,
      kind: step.kind,
      title: step.title,
      detail: step.detail,
      tileIndex: step.tileIndex ?? null,
      coord: step.tileIndex != null ? coord(step.tileIndex) : null,
      roomId: step.roomId ?? null,
      roomName: step.roomId && rooms[step.roomId] ? rooms[step.roomId].name : null,
      medallionId: step.medallionId ?? null,
      plainMedallion: step.plainMedallion ?? null,
      mask: step.mask ?? null,
      exits: step.exits ?? null,
      badgeTone: step.badgeTone ?? 'teal',
    })
  }

  const roomMeds = plan ? roomMedallions(state, plan) : []
  const waystone = plan ? waystonePlan(state, plan) : { use: 0, reason: '' }
  const spare = spareMedallion(state, plan)

  if (plan) {
    // 1. Pre-entry room medallions (Estazunti on Architect, Hayoxi on unwanted vault)
    for (const action of roomMeds) {
      if (action.item === 'extra') {
        pushStep({
          kind: 'medallion-room',
          tileIndex: action.i,
          roomId: 'architect',
          medallionId: 'extra',
          plainMedallion: PLAIN_MEDALLION_MAP.extra.label,
          badgeTone: 'gold',
          title: `Apply Extra Architect Reward (Estazunti) on ${coord(action.i)}`,
          detail: `Use Estazunti on the Architect at ${coord(action.i)} BEFORE opening the temple for +1 console reward slot.`,
        })
      } else if (action.item === 'reward') {
        const currentId = runBoard[action.i]?.id
        const rName = currentId && rooms[currentId] ? rooms[currentId].name : 'Reward Room'
        pushStep({
          kind: 'medallion-room',
          tileIndex: action.i,
          roomId: currentId ?? null,
          medallionId: 'reward',
          plainMedallion: PLAIN_MEDALLION_MAP.reward.label,
          badgeTone: 'accent',
          title: `Reroll ${rName} at ${coord(action.i)} (Hayoxi)`,
          detail: `Use Reroll Reward Vault (Hayoxi) on ${coord(action.i)} before entering to try for a better vault.`,
        })
      }
    }

    // 2. Uromoti + numbered room placements (1..N)
    let workBoard = baseBoard.slice()
    for (const move of plan.moves ?? []) {
      const card = plan.cards?.[move.index]
      if (!card) continue
      const nextWork = place(workBoard, move.i, card, rules.cap)
      const reason = explainPlacement(workBoard, nextWork, card, move.i, plan, omen)
      const isUromoti = Boolean(card.source)
      const isPath = card.id === 'path'
      const compass = isPath ? formatCompassExits(card.mask) : ''
      const labelName = isPath ? `Path (${compass})` : rooms[card.id]?.name ?? card.id
      const title = isUromoti
        ? `Use Bonus Room (${labelName} · Uromoti) at ${coord(move.i)}`
        : `Place ${labelName} at ${coord(move.i)}`
      pushStep({
        kind: isUromoti ? 'uromoti' : 'place',
        tileIndex: move.i,
        roomId: nextWork[move.i]?.id ?? card.id,
        medallionId: isUromoti ? `add:${card.id}` : null,
        plainMedallion: isUromoti ? formatMedallionPlain(`add:${card.id}`) : null,
        mask: isPath ? card.mask : null,
        exits: isPath ? compass : null,
        badgeTone: isUromoti ? 'gold' : 'teal',
        title,
        detail: isPath ? `In-game console exits: ${compass} (Grid Up=NE, Right=SE, Down=SW, Left=NW). ${reason}` : reason,
      })
      workBoard = nextWork
    }

    // 3. Puhuarte reroll trigger (stops here until player enters redrawn cards!)
    if (plan.reroll) {
      const skippedCount = plan.skipped?.length ?? 0
      pushStep({
        kind: 'reroll',
        medallionId: 'reroll',
        plainMedallion: PLAIN_MEDALLION_MAP.reroll.label,
        badgeTone: 'warn',
        title: `Use Reroll Hand (Puhuarte) on ${skippedCount} unplaced card${skippedCount === 1 ? '' : 's'}`,
        detail:
          'Click Puhuarte now to redraw your remaining normal cards, then scan or enter the new cards before opening the temple.',
      })
    } else {
      // 4. Quipolatl upgrades
      const upgrades = (plan.spend ?? []).filter((s) => state.inventory?.[s.n] === 'upgrade')
      for (const s of upgrades) {
        const beforeRoom = workBoard[s.i]
        const afterRoom = runBoard[s.i]
        const rId = afterRoom?.id ?? beforeRoom?.id
        const rName = rId && rooms[rId] ? rooms[rId].name : 'Room'
        const fromTier = beforeRoom?.t ?? Math.max(1, (afterRoom?.t ?? 2) - 1)
        const toTier = afterRoom?.t ?? fromTier + 1
        pushStep({
          kind: 'upgrade',
          tileIndex: s.i,
          roomId: rId ?? null,
          medallionId: 'upgrade',
          plainMedallion: PLAIN_MEDALLION_MAP.upgrade.label,
          badgeTone: 'gold',
          title: `Upgrade ${rName} ${roman[fromTier]} -> ${roman[toTier]} at ${coord(s.i)}`,
          detail: `Use Upgrade +1 Tier (Quipolatl) on ${rName} at ${coord(s.i)} before opening.`,
        })
      }

      // 5. Juatalotli locks
      const locks = (plan.spend ?? []).filter((s) => state.inventory?.[s.n] === 'lock')
      for (const s of locks) {
        const room = runBoard[s.i]
        const rName = room && rooms[room.id] ? rooms[room.id].name : 'Room'
        pushStep({
          kind: 'lock',
          tileIndex: s.i,
          roomId: room?.id ?? null,
          medallionId: 'lock',
          plainMedallion: PLAIN_MEDALLION_MAP.lock.label,
          badgeTone: 'teal',
          title: `Protect ${rName} at ${coord(s.i)} from collapsing`,
          detail: `Use Protect Room (Juatalotli) on ${coord(s.i)} so it cannot destabilise this run.`,
        })
      }

      // 6. Zantipi Waystone modifiers
      if (waystone.use > 0) {
        const ws = waystoneSettings(state.waystones)
        pushStep({
          kind: 'waystone',
          medallionId: 'waystone',
          plainMedallion: PLAIN_MEDALLION_MAP.waystone.label,
          badgeTone: 'accent',
          title: `Add +${waystone.use} Waystone Mod${waystone.use > 1 ? 's' : ''} (Zantipi)`,
          detail: `Raises active Waystone mods from ${ws.active} to ${ws.active + waystone.use} (target ${ws.target || ws.active + waystone.use}).`,
        })
      }

      // 7. Bag cleanup when 6/6 full
      if (spare) {
        pushStep({
          kind: 'discard',
          medallionId: spare.item,
          plainMedallion: formatMedallionPlain(spare.item),
          badgeTone: 'muted',
          title: `Drop spare ${formatMedallionPlain(spare.item)} (Bag 6/6 Full)`,
          detail: `${spare.reason} — free 1 medallion slot so you can loot upgrades inside the temple.`,
        })
      }

      // 8. Final step: Open Temple OR Skip Hand
      const hadConsoleAction =
        (plan.moves?.length ?? 0) > 0 ||
        (plan.spend?.length ?? 0) > 0 ||
        roomMeds.length > 0 ||
        waystone.use > 0
      if (!hadConsoleAction && (state.hand?.length ?? 0) > 0) {
        pushStep({
          kind: 'skip-hand',
          badgeTone: 'muted',
          title: 'Skip Hand (Ctrl+Click Run Temple)',
          detail:
            'None of these cards improve your board. Hold Ctrl and click Run Temple in game to enter without placing cards.',
        })
      } else {
        pushStep({
          kind: 'open-temple',
          badgeTone: 'green',
          title: 'Click Open Temple in game',
          detail: 'Enter the temple and follow the Inside-Temple Boss & Loot Checklist below.',
        })
      }
    }
  }

  // --- Phase 2: Inside Temple Guide ---
  const nextRun = beginRun(runBoard, state)
  const doorsNeeded = doorsNeed(runBoard)
  const bossIdx = architect(runBoard)
  const accessIdx = runBoard.findIndex((c) => c?.id === 'access')
  const atRisk = royalAtRisk(runBoard, active)

  let bossVerdict
  if (atRisk) {
    bossVerdict = {
      tone: 'warn',
      step: 'atziri',
      bossCoord: accessIdx >= 0 ? coord(accessIdx) : null,
      doorsNeeded,
      title: 'WARNING: Royal Access Connected Without Atziri Door (E1)',
      reason: `Royal Access at ${coord(accessIdx)} will collapse without unlocking Atziri unless you connect E1 before opening.`,
    }
  } else if (nextRun.step === 'atziri') {
    if (doorsNeeded > 0) {
      bossVerdict = {
        tone: 'warn',
        step: 'atziri',
        bossCoord: 'E1',
        doorsNeeded,
        title: `ATZIRI DOOR LOCKED — Need ${doorsNeeded} More Room${doorsNeeded > 1 ? 's' : ''}`,
        reason: `Boss doors require clearing 50% of temple rooms before entering. Connect ${doorsNeeded} more non-path room(s) before Royal Access.`,
      }
    } else if (skipFight(runBoard, state, 'atziri')) {
      bossVerdict = {
        tone: 'safe',
        step: 'atziri',
        bossCoord: 'E1',
        doorsNeeded: 0,
        title: 'SKIP ATZIRI — Keep Your Farm Temple Alive',
        reason: 'Defeating Atziri resets the temple. Clear your rooms and leave without entering E1.',
      }
    } else {
      bossVerdict = {
        tone: 'fight',
        step: 'atziri',
        bossCoord: 'E1',
        doorsNeeded: 0,
        title: 'KILL ATZIRI at E1',
        reason: `Complete the Royal Access ritual at ${coord(accessIdx)}, then enter Atziri's Chamber at E1 (50% room clear door rule satisfied).`,
      }
    }
  } else if (nextRun.step === 'architect') {
    if (doorsNeeded > 0) {
      bossVerdict = {
        tone: 'warn',
        step: 'architect',
        bossCoord: bossIdx >= 0 ? coord(bossIdx) : null,
        doorsNeeded,
        title: `ARCHITECT DOOR LOCKED — Need ${doorsNeeded} More Room${doorsNeeded > 1 ? 's' : ''}`,
        reason: `Boss doors require clearing 50% of rooms outside the Architect's door. Add ${doorsNeeded} more room(s) before fighting.`,
      }
    } else if (skipFight(runBoard, state, 'architect')) {
      bossVerdict = {
        tone: 'safe',
        step: 'architect',
        bossCoord: bossIdx >= 0 ? coord(bossIdx) : null,
        doorsNeeded: 0,
        title: `SKIP ARCHITECT at ${coord(bossIdx)}`,
        reason: 'Keep the Architect alive to anchor your chain and avoid resetting high-value rooms. Clear rooms and exit.',
      }
    } else {
      const estNote = runBoard[bossIdx]?.extra ? ' Estazunti active (+1 extra reward slot).' : ''
      bossVerdict = {
        tone: 'fight',
        step: 'architect',
        bossCoord: bossIdx >= 0 ? coord(bossIdx) : null,
        doorsNeeded: 0,
        title: `KILL ARCHITECT at ${coord(bossIdx)}`,
        reason: `Defeat the Architect at ${coord(bossIdx)} to unlock Xipocado's Console and pick restricted reward rooms.${estNote}`,
      }
    }
  } else {
    bossVerdict = {
      tone: 'safe',
      step: 'update',
      bossCoord: bossIdx >= 0 ? coord(bossIdx) : null,
      doorsNeeded: 0,
      title: 'NO BOSS FIGHT — Clear Rooms & Loot Safely',
      reason:
        bossIdx >= 0
          ? `Architect at ${coord(bossIdx)} is not connected yet. Clear all reachable rooms, loot forges/vaults, and exit.`
          : 'Clear reachable rooms, pick up target medallions, and exit safely.',
    }
  }

  // Must-loot rooms & Do-Not-Touch destabilising devices
  const mustLoot = []
  const doNotTouch = []

  for (const i of active) {
    const c = runBoard[i]
    if (!c) continue
    const guide = ROOM_BENCH_GUIDE[c.id]
    const price = lookupRoomPrice(economy, c.id, omen)
    const boostNotes = []
    if (omen?.richesOfTheEmpire) boostNotes.push('Riches of the Empire x1.15')
    if (omen?.protectedTreasures && restricted.includes(c.id)) boostNotes.push('Protected Treasures x1.5')
    const boostSuffix = boostNotes.length ? ` [${boostNotes.join(' · ')}]` : ''

    // Restricted reward vaults & preferred biome
    if (restricted.includes(c.id) && c.id !== 'access') {
      const isBiome = biomes.includes(c.id)
      const isPreferredBiome = isBiome && omen?.preferredBiome === c.id
      if (!isBiome || isPreferredBiome || c.wanted) {
        mustLoot.push({
          tileIndex: i,
          coord: coord(i),
          roomId: c.id,
          roomName: rooms[c.id].name,
          tier: c.t,
          kind: isBiome ? 'biome' : 'vault',
          action: isBiome
            ? `Active Terraforming Biome (${c.id}) — clear temple for ${c.id} biome drops.${boostSuffix}`
            : `${guide?.safeAction ?? 'Loot reward room (clears after run).'}${boostSuffix}`,
          itemName: price?.itemName ?? guide?.currencyItem ?? null,
          priceEx: price?.ex ?? 0,
          priceDiv: price?.div ?? 0,
          priceText: price?.priceText ?? '',
          richesBoosted: Boolean(omen?.richesOfTheEmpire),
          protectedBoosted: Boolean(omen?.protectedTreasures),
        })
      }
    }

    // T3/T4 Smithy Masterwork Forge (SAFE Vaal Infuser!)
    if (c.id === 'smithy' && c.t >= 3) {
      mustLoot.push({
        tileIndex: i,
        coord: coord(i),
        roomId: 'smithy',
        roomName: `Smithy ${roman[c.t]}`,
        tier: c.t,
        kind: 'forge',
        action:
          (c.t === 4
            ? 'Take free Vaal Infuser from Masterwork Forge + kill T4 Boss safely (does not destabilise room).'
            : 'Take free Vaal Infuser from Masterwork Forge (SAFE — does not destabilise room).') +
          (omen?.richesOfTheEmpire ? ' [Riches of the Empire x1.15]' : ''),
        itemName: price?.itemName ?? 'Vaal Infuser',
        priceEx: price?.ex ?? 0,
        priceDiv: price?.div ?? 0,
        priceText: price?.priceText ?? '',
        richesBoosted: Boolean(omen?.richesOfTheEmpire),
        protectedBoosted: false,
      })
    }

    // T4 Alchemy Lab Boss (SAFE extra Soul Cores — explicitly distinct from Soul Core Infuser!)
    if (c.id === 'alchemy' && c.t === 4) {
      mustLoot.push({
        tileIndex: i,
        coord: coord(i),
        roomId: 'alchemy',
        roomName: 'Alchemy Lab IV',
        tier: 4,
        kind: 'boss-safe',
        action: 'Kill T4 Alchemy Lab boss safely for extra Soul Cores (DO NOT click the Soul Core Infuser bench!).',
        itemName: 'Extra Soul Cores',
        priceEx: 0,
        priceDiv: 0,
        priceText: '',
        richesBoosted: Boolean(omen?.richesOfTheEmpire),
        protectedBoosted: false,
      })
    }

    // T3/T4 Flesh Surgeon (SAFE Transcendent Limb!)
    if (c.id === 'surgeon' && c.t >= 3) {
      mustLoot.push({
        tileIndex: i,
        coord: coord(i),
        roomId: 'surgeon',
        roomName: `Flesh Surgeon ${roman[c.t]}`,
        tier: c.t,
        kind: 'bench-safe',
        action:
          c.t === 4
            ? 'Use Transcendent Limb bench (2 mods) — SAFE, does not destabilise room.'
            : 'Use Transcendent Limb bench (1 mod) — SAFE, does not destabilise room.',
        itemName: 'Transcendent Limb',
        priceEx: 0,
        priceDiv: 0,
        priceText: '',
        richesBoosted: false,
        protectedBoosted: false,
      })
    }

    // Do-Not-Touch Destabilising Devices
    const devName = device(c)
    if (devName) {
      const cashoutName = price?.itemName ?? guide?.currencyItem ?? null
      const cashoutText = price?.priceText
        ? `Cash-out value if clicked: ${cashoutName ? cashoutName + ' · ' : ''}${price.priceText}${omen?.richesOfTheEmpire ? ' (Riches x1.15)' : ''}`
        : cashoutName
          ? `Cash-out bench produces: ${cashoutName}`
          : ''
      const lockNote = c.locked ? ' (Protected by Juatalotli this run — can survive 1 destabilisation.)' : ''
      doNotTouch.push({
        tileIndex: i,
        coord: coord(i),
        roomId: c.id,
        roomName: rooms[c.id].max > 1 ? `${rooms[c.id].name} ${roman[c.t]}` : rooms[c.id].name,
        tier: c.t,
        deviceName: guide?.device ?? devName,
        warning: `${guide?.dangerAction ?? `DO NOT click ${devName} — destabilises the room.`}${lockNote}`,
        cashoutItem: cashoutName,
        cashoutEx: price?.ex ?? 0,
        cashoutDiv: price?.div ?? 0,
        cashoutText,
        locked: Boolean(c.locked),
      })
    }
  }

  mustLoot.sort((a, b) => b.priceEx - a.priceEx || (a.kind === 'vault' ? -1 : 1))
  doNotTouch.sort((a, b) => b.cashoutEx - a.cashoutEx)

  // Medallion wishes & discard
  const wishInputPlan = plan ?? { board: runBoard, spend: [], settled: true }
  const pickUpMedallions = wishes(state, wishInputPlan).map(({ item, reason }) => {
    const [kind, roomId] = item.split(':')
    return {
      item,
      kind,
      roomId: roomId ?? null,
      plainLabel: formatMedallionPlain(item),
      vaaliName: PLAIN_MEDALLION_MAP[kind]?.vaaliName ?? kind,
      reason,
      iconUrl: medallionIconUrl(item),
    }
  })

  const discardMedallion = spare
    ? {
        item: spare.item,
        n: spare.n,
        plainLabel: formatMedallionPlain(spare.item),
        vaaliName: PLAIN_MEDALLION_MAP[spare.item.split(':')[0]]?.vaaliName ?? spare.item,
        reason: spare.reason,
        iconUrl: medallionIconUrl(spare.item),
      }
    : null

  // Exposed Spymaster risk
  const spymasterRisk = vulnerableSpies(runBoard, active, rules.cap).map((i) => ({
    tileIndex: i,
    coord: coord(i),
    tier: runBoard[i].t,
    warning: `Spymaster ${roman[runBoard[i].t]} at ${coord(i)} is exposed and at risk of collapsing (2+ Spymasters connected). Protect with Juatalotli or connect another neighbor.`,
  }))

  // --- Headline, Subline, Phase ---
  let phase = 'console'
  let headline = 'Follow the Temple Console Steps'
  let subline = 'Place recommended cards in order, then open the temple.'

  if (state?.phase === 'setup') {
    phase = 'setup'
    headline = 'Scan or Set Up Your Current Temple Board'
    subline = 'Paste a screenshot (Ctrl+V) of the Temple Console or place your rooms to begin.'
  } else if (state?.encounter?.kind === 'console') {
    phase = 'encounter'
    headline = "Xipocado's Console Open — Pick Restricted Rewards"
    subline = 'Paste a screenshot of the offered reward cards and lit tiles (or mark them manually) for best picks.'
  } else if (state?.encounter?.kind === 'altar') {
    phase = 'encounter'
    headline = 'Sacrificial Altar — Pick a Safe Room to Sacrifice'
    subline = 'Select eligible rooms to upgrade your Sacrificial Chamber without breaking your chain.'
  } else if (state?.run) {
    phase = 'update'
    headline = 'Run Complete — Confirm Collapsed Rooms'
    subline = 'Paste your post-run screenshot (Ctrl+V) or click rooms that disappeared to sync the board.'
  } else if (!plan) {
    phase = 'console'
    headline = 'Enter Your Hand & Medallions to Solve Turn ' + (state?.turn ?? 1)
    subline = 'Paste a Temple Console screenshot (Ctrl+V) or add your room cards manually.'
  } else if (plan.reroll) {
    phase = 'reroll'
    const nPlace = plan.moves?.length ?? 0
    headline = nPlace
      ? `Place ${nPlace} Room${nPlace > 1 ? 's' : ''}, Then Reroll Hand (Puhuarte)`
      : 'Reroll Your Hand Now (Puhuarte)'
    subline = 'Do not open the temple yet — redraw unplaced cards first and scan/enter the new hand.'
  } else {
    const actionable = consoleSteps.filter((s) => s.kind !== 'open-temple' && s.kind !== 'skip-hand')
    if (!actionable.length && (state.hand?.length ?? 0) > 0) {
      phase = 'run'
      headline = 'Skip Hand — Ctrl+Click Run Temple'
      subline = 'No cards in this hand improve your board. Enter the temple and follow the Boss & Loot checklist.'
    } else {
      phase = 'console'
      headline = `Do ${consoleSteps.length} Quick Step${consoleSteps.length === 1 ? '' : 's'} at the Temple Console`
      subline = `${bossVerdict.title} · ${mustLoot.length} loot target${mustLoot.length === 1 ? '' : 's'} · ${doNotTouch.length} bench warning${doNotTouch.length === 1 ? '' : 's'}.`
    }
  }

  return {
    phase,
    headline,
    subline,
    consoleSteps,
    insideTemple: {
      bossVerdict,
      mustLoot,
      doNotTouch,
      pickUpMedallions,
      discardMedallion,
      spymasterRisk,
    },
    summaryStats,
  }
}
