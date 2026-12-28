import { imageData, bestMatch, readLayout } from './capture-match.mjs'
import {
  evenLight,
  locateBoard,
  pathConflicts,
  raisedByMedallion,
  readGround,
  readLit,
  readStone,
  readTier,
} from './capture-board.mjs'
import { readTrays } from './capture-trays.mjs'

function readOnce(image, templates) {
  const geometry = locateBoard(image, templates, bestMatch)
  const layout = readLayout(image, geometry, templates, readGround, readTier, raisedByMedallion)
  return { ...layout, ...readTrays(image, geometry, templates, bestMatch), geometry }
}

function fullerTray(second, first) {
  const known = (tray) => tray?.items.filter(Boolean).length ?? 0
  return known(first) > known(second) ? first : second
}

function readCorrected(image, first, templates) {
  const stone = first.geometry && readStone(image, first.geometry)
  const open = first.uncertain.length
  if (!stone || (!stone.off && open <= 5)) return null
  const corrected = imageData(evenLight(image, stone))
  const second = readOnce(corrected, templates)
  if (!second.geometry || second.uncertain.length > (stone.off ? open + 3 : open - 1)) return null
  const [hand, rewards, inventory] = ['hand', 'rewards', 'inventory'].map((key) => fullerTray(second[key], first[key]))
  const cards = fullerTray(rewards, hand)
  return [corrected, { ...second, hand: cards === hand ? hand : null, rewards: cards === hand ? null : rewards, inventory }]
}

export function readScreenshot(source, templates) {
  const first = readOnce(source, templates)
  const [image, result] = readCorrected(source, first, templates) ?? [source, first]
  const { geometry, board, uncertain, hand, rewards } = result
  const lit = board ? readLit(image, geometry, board, rewards?.items.map((c) => c?.id)) : []
  if (rewards) for (const i of lit) board[i] = null
  return {
    ...result,
    lit,
    uncertain: rewards ? uncertain.filter((i) => !lit.includes(i)) : uncertain,
    conflicts: pathConflicts(image, geometry, board, hand),
    width: source.w,
    height: source.h,
  }
}
