import { coord, adj, linked, reachable, connects, needsConnection, pathAnchor } from './connections.mjs'
import { rooms, restricted } from './rooms.mjs'
import { layoutCells, supportsGenerator } from './layouts.mjs'
import { isMatch, layoutStatus } from './target.mjs'

const longChainLength = 32
function depths(board) {
  if (!board[76]) return new Map()
  const depth = new Map([[76, 0]])
  for (const [i, d] of depth) for (const j of linked(board, i)) if (!depth.has(j)) depth.set(j, d + 1)
  return depth
}
function existingChain(board, depth, boss) {
  const path = new Set()
  let tip = depth.has(boss) ? boss : 76
  if (!depth.has(boss) || depth.get(boss) < longChainLength)
    for (const [i, d] of depth) if (d > depth.get(tip)) tip = i
  for (let i = tip; depth.get(i) > 0; i = linked(board, i).find((j) => depth.get(j) === depth.get(i) - 1))
    path.add(i)
  return path
}
function hasRoomChain(board, depth, boss) {
  if (!depth.has(boss) || depth.get(boss) < longChainLength) return false
  let balance = 0
  for (const i of existingChain(board, depth, boss)) {
    if (board[i].id === 'path') balance--
    else if (needsConnection(board[i])) balance++
  }
  return balance > 0
}
function supply(ids) {
  const counts = {}
  for (const id of ids) counts[id] = (counts[id] ?? 0) + 1
  return counts
}
export function bridgeReserve(chain) {
  if (!chain || chain.adaptive || chain.anchored) return {}
  const { route, forges, edge, bridge } = chain.plan
  const missing = (tiles) => supply(tiles.filter((i) => !chain.core.has(i)).map((i) => route.get(i)))
  if (!forges) return missing(bridge)
  const { smithy = 0, golem = 0 } = missing(edge)
  return { smithy: Math.min(2, smithy), golem: Math.min(2, golem) }
}
function connectRoad(board, active, target, { route, road, landing }) {
  const queue = new Map([[target, []]])
  for (const [i, trail] of queue) {
    if (active.has(i) && pathAnchor(board[i])) return new Set(trail)
    if (board[i] && i !== target) continue
    for (const j of adj[i])
      if (!queue.has(j) && (!route.has(j) || road.includes(j)) && (!landing.has(j) || landing.has(target)))
        queue.set(j, [...trail, i])
  }
  return new Set()
}

function spareRooms(board, active, spine) {
  let count = 0
  for (const i of active) {
    const c = board[i]
    if (
      i !== 76 &&
      !spine.has(i) &&
      !c.locked &&
      !restricted.includes(c.id) &&
      !['architect', 'spymaster', 'vault'].includes(c.id) &&
      linked(board, i).length === 1
    )
      count++
  }
  return count
}

function holdsOtherChain(board, { route }) {
  let right = 0
  let wrong = 0
  let beside = 0
  let lost = 0
  board.forEach((c, i) => {
    if (c?.converted && route.has(i)) lost++
    if (!needsConnection(c) || c.id === 'path') return
    if (!route.has(i)) beside++
    else if (isMatch(route.get(i), c)) right++
    else wrong++
  })
  if (lost > 2 && 4 * lost >= right) return true
  if (wrong > 0) return right < wrong + beside
  return beside > 4 && beside > 4 * right
}

function leavesForges(board, active, boss, longest, anchored, { plan, core, blocked }) {
  const { at, anchor, road } = plan
  const paths = board.filter((c, i) => i !== 76 && c?.id === 'path' && !road.includes(i)).length
  const connected = [...active].filter((i) => needsConnection(board[i]) && board[i].id !== 'path').length
  const underway = core.has(at.B1) && (core.has(at.C1) || active.has(at.B2))
  const rebuilding = blocked.some((i) => board[i].id === 'path') && (paths > connected || underway)
  const taken = (i) =>
    i !== boss && (!rebuilding || board[i].id !== 'path') && !restricted.includes(board[i].id)
  return (
    (anchored && boss !== anchor) ||
    blocked.some(taken) ||
    (longest >= 15 && core.size < longest / 2 && !active.has(at.B1)) ||
    board.some((c, i) => c?.id === 'sacrifice' && i !== at.D6)
  )
}

export function profileFor(board, active, farm, boss, layout) {
  const { plan, core, blocked } = layout
  const { at, anchor, forges, route, road } = plan
  const depth = depths(board)
  const recent = farm.history?.slice(-3) ?? []
  const anchored = hasRoomChain(board, depth, boss)
  const adaptive = forges
    ? leavesForges(board, active, boss, Math.max(...depth.values()), anchored, layout)
    : holdsOtherChain(board, plan)
  const inTheWay = forges
    ? road.includes(boss) || route.has(boss) || plan.edge.filter((i) => core.has(i) && active.has(i)).length >= 15
    : adj[76].includes(boss) || (route.has(boss) && !plan.inner.includes(boss))
  const relocating = !adaptive && !anchored && boss !== -1 && boss !== anchor && inTheWay
  const retire = forges && [...plan.edge, at.F5, at.H6, at.C6, at.F6].every((i) => core.has(i))
  const helper = new Set(forges && !retire ? road : [])
  const toBoss = forges && relocating && !active.has(boss) ? connectRoad(board, active, boss, plan) : new Set()
  const spine = adaptive ? existingChain(board, depth, boss) : core
  const loss =
    recent.length === 3 ? recent.reduce((n, s) => n + Math.max(0, s.sent - s.kept), 0) / 3 : active.size / 8
  return {
    plan,
    boss,
    core: spine,
    depth,
    anchored,
    adaptive,
    relocating,
    helper,
    toBoss,
    retire,
    pathBlocks: blocked.filter((i) => board[i].id === 'path'),
    strayPaths: board.filter((c, i) => i !== 76 && c?.id === 'path' && !road.includes(i)).length,
    repair: repairDistances(board, active, helper),
    loss,
    need: Math.max(0, Math.ceil(loss) - spareRooms(board, active, spine)),
    stalled: recent.length === 3 && recent.every((s) => s.kept <= s.before),
  }
}

export function reservedSlot(p, i) {
  return p && (p.helper.has(i) || (!p.adaptive && (p.plan.landing.has(i) || p.plan.route.has(i))))
}

export function obsoletePath(p, i) {
  return p?.retire && !p.adaptive && p.plan.road.includes(i)
}

export function describeChain(p, board) {
  if (!p) return null
  const { anchor, at, forges, innerRoad } = p.plan
  if (p.repair.size)
    return {
      label: 'Reconnect the chain',
      detail: 'Reconnect the rooms cut off from the entrance to get their bonuses back.',
    }
  if (p.anchored)
    return {
      label: 'Keep the Architect alive',
      detail:
        'Clear the chain and skip the boss. ' +
        (p.need
          ? 'Add spare side rooms to help protect the chain.'
          : 'Keep spare branches for the next run.'),
    }
  if (p.adaptive)
    return {
      label: 'Keep building on your chain',
      detail: 'Build from an open end. Avoid connecting the chain back to itself.',
    }
  if (p.relocating)
    return {
      label: 'Move the Architect',
      detail: forges
        ? `Keep ${coord(anchor)} and its neighbors open. Defeat the Architect when you can, then check where he lands.`
        : 'He stands in the way. Defeat him while there’s little to lose, then check where he lands.',
    }
  if (forges) {
    if (p.pathBlocks.length)
      return {
        label: 'Leave ' + coord(p.pathBlocks[0]) + ' open if it clears',
        detail: 'A Path blocks the chain. Keep it on the board until it disappears in game. Check any Sacrifice Room card for a safe cut.',
      }
    if (!p.core.has(at.F8))
      return {
        label: 'Build toward ' + coord(at.F8),
        detail: `Use a Path at E8 with an exit toward ${coord(at.F8)}. Place a Generator there to start the chain.`,
      }
    if (!p.retire)
      return {
        label: 'Extend the Smithy chain',
        detail:
          'Use temporary Paths up the center and along row 2. Alternate Smithies and Golem Works around the edge.',
      }
    if (innerRoad.some((i) => board[i]?.id === 'path'))
      return {
        label: 'Leave lost Paths empty',
        detail: 'Keep E8. Mark only the Paths you actually lose. Fill the gaps with rooms as they open.',
      }
    return {
      label: 'Build toward ' + coord(anchor),
      detail: 'Finish the inner chain. Keep the Architect alive once connected.',
    }
  }
  const { done, total } = layoutStatus(board, layoutCells(p.plan))
  if (done < total)
    return {
      label: `Build your Snake · ${done} of ${total}`,
      detail:
        'Rooms that fit go on the route, and spare Paths open the way to the next ones. Side rooms take some of the losses.',
    }
  if (p.boss === anchor)
    return {
      label: 'Keep the Architect alive',
      detail: 'A shortcut crosses the chain. Leave the gap open if the shortcut clears.',
    }
  return {
    label: 'Snake complete',
    detail: 'Keep adding side rooms. They take the losses, so the chain doesn’t.',
  }
}

function repairDistances(board, active, helper) {
  const distances = new Map()
  for (let i = 0; i < board.length; i++) {
    const c = board[i]
    if (!needsConnection(c) || active.has(i) || distances.has(i)) continue
    if (c.id === 'path' && !helper.has(i)) continue
    for (const j of reachable(board, i)) if (needsConnection(board[j])) distances.set(j, 0)
  }
  for (const [i, d] of distances) {
    for (const j of adj[i]) if (!board[j] && !distances.has(j)) distances.set(j, d + 1)
  }
  return distances
}

function forgeFit(p, b, active, i, card, { links, join, repair, end }) {
  const { at, route, road, landing, innerRoad } = p.plan
  const { anchored, helper, toBoss, relocating } = p
  const { id, source } = card
  if (route.get(i) === id) {
    if (id === 'path' && !supportsGenerator(p.plan, card)) return -Infinity
    if (join) return 170
    if (innerRoad.includes(i) && !p.retire) return -Infinity
    if ((i === at.C1 && !b[at.A1]) || (i === at.G1 && !b[at.I1])) return -Infinity
    if (i === at.I8 && b.some((c) => c?.id === 'spymaster')) return -Infinity
    if (i === at.D3 && !b[at.D2]) return -Infinity
    return i === at.F8 ? 140 : 105
  }
  if (id === 'path' && helper.has(i)) return 85
  if (!anchored && road.includes(i) && !join) return -Infinity
  if (helper.has(i) || toBoss.has(i)) {
    if (id === 'path') return 109
    if (!join && !repair) return -Infinity
  }
  if (route.has(i) && !join && !toBoss.has(i)) return -Infinity
  if (relocating && landing.has(i) && !toBoss.has(i) && !join && !landing.has(p.boss)) return -Infinity
  if (!anchored && landing.has(i) && !toBoss.has(i) && !repair) return -Infinity
  if (((id === 'spymaster' && !b[at.I8]) || (id === 'sacrifice' && !b[at.D6])) && !join) return -Infinity
  if (toBoss.has(i)) return 75
  if (repair) return null
  if (source && !p.stalled) return -Infinity
  if (id === 'path' && p.retire && road.includes(i)) return -Infinity
  if (links.length > 1 && links.some((j) => p.core.has(j))) return -90
  if (p.stalled && p.need && id !== 'path' && !anchored) return 12
  if (id === 'path' && ![58, 49].includes(i)) return p.need && end ? -7 : -32
  return anchored && !p.need ? -55 : null
}

export function snakeFit(p, b, active, card, i, end, near, join) {
  if (!p) return 0
  if (i === 76) return 135
  const { adaptive, anchored } = p
  const links = near.filter((j) => connects(card, b[j], i, j))
  if (anchored && links.includes(p.boss) && !p.plan.route.has(i)) return -Infinity
  const depth = Math.max(0, ...links.map((j) => p.depth.get(j) ?? 0))
  const gap = p.repair.get(i)
  const repair = join
    ? 65
    : gap > 1 && near.every((j) => (p.repair.get(j) ?? Infinity) > gap)
      ? Math.max(0, 25 - 4 * gap)
      : 0
  if (adaptive && join && p.plan.route.get(i) === card.id) return 105 + repair
  if (!adaptive) {
    const fit = forgeFit(p, b, active, i, card, { links, join, repair, end })
    if (fit !== null) return fit
  }
  if (repair) return repair
  if (anchored && p.need && links.length === 1 && !end && !['path', 'vault'].includes(card.id)) return 25
  if (adaptive) {
    if (links.length > 1 && depth > 8 && links.some((j) => p.depth.get(j) < depth - 2)) return -25
    return end && card.id !== 'path' ? Math.min(3, depth / 5) : 0
  }
  if (end) return 3 + Math.min(15, depth)
  return links.length > 1 ? -10 : 0
}

export function extendChain(p, board, active) {
  if (!p || !active.has(p.boss)) return p
  if (p.anchored) {
    const need = Math.max(0, Math.ceil(p.loss) - spareRooms(board, active, p.core))
    return need === p.need ? p : { ...p, need }
  }
  const depth = depths(board)
  if (!hasRoomChain(board, depth, p.boss)) return p
  return { ...p, depth, anchored: true, restored: depth.get(p.boss) }
}

export function preservesChain(p, board) {
  return !p?.anchored || depths(board).get(p.boss) >= p.depth.get(p.boss)
}
