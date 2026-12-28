import { rooms } from './rooms.mjs'
import { adj, connects, coord, linked, pathAnchor, reachable } from './connections.mjs'
import { eligible, place, start, tile } from './engine.mjs'
import { baseRoom, entrance, parts, readCode, roomsIn, spots } from './target.mjs'

export { blank, encodeLayout, parts, roomsIn } from './target.mjs'

export function decodeLayout(text) {
  const { cells, error } = readCode(text)
  return error ? { error } : (layoutError(cells) ?? { cells })
}

function outline(cells) {
  const board = cells.map((id) => (id && id !== 'architect' ? tile(id) : null))
  for (let i = 0; i < 81; i++) {
    if (cells[i] !== 'garrison') continue
    const beside = (...ids) => adj[i].some((j) => ids.includes(cells[j]))
    if (beside('synth')) board[i] = tile('transcendent', 2)
    else if (beside('spymaster')) board[i] = tile('legion', 2)
    else if (beside(...rooms.garrison.upgrades)) board[i] = tile('garrison', 2)
  }
  return board
}

export function layoutBoard(cells, cap = 3) {
  let board = start()
  for (const i of buildOrder(cells) ?? roomsIn(cells)) board = place(board, i, tile(cells[i]), cap)
  const boss = cells.indexOf('architect')
  if (boss >= 0) board[boss] = tile('architect')
  return board
}

function survey(cells) {
  const board = outline(cells)
  const active = reachable(board)
  const road = new Set()
  const queue = [...active].filter((i) => pathAnchor(board[i]))
  for (const i of queue)
    for (const j of adj[i])
      if ((!cells[j] || cells[j] === 'architect') && !road.has(j)) {
        road.add(j)
        queue.push(j)
      }
  return { cells, board, active, road }
}

function partners(id) {
  if (id === 'generator') return 'a Path'
  const near = [...rooms[id].links, ...parts.filter((other) => rooms[other].links.includes(id))]
  const names = [...new Set(near.map(baseRoom))].map((other) => rooms[other].name)
  return ['a Path', ...names.slice(0, -1)].join(', ') + (names.length ? ' or ' + names.at(-1) : '')
}

function obstacle({ cells, board, active, road }, i, id) {
  const { name } = rooms[id]
  if (id === 'sacrifice' && cells.includes(id)) return 'A temple can only have one Sacrificial Chamber.'
  const near = adj[i].filter((j) => active.has(j))
  if (!near.length) return 'Build out from the entrance.'
  const card = tile(id)
  if (!near.some((j) => connects(card, board[j], i, j)))
    return name + ' doesn’t connect to ' + rooms[board[near[0]].id].name + '. It goes beside ' + partners(id) + '.'
  const fits =
    eligible(board, i, card, near, active) ||
    adj[i].some((j) => {
      if (!road.has(j)) return false
      const assisted = board.slice()
      assisted[j] = tile('path')
      return eligible(assisted, i, card, [...near, j], active)
    })
  if (!fits) return id === 'path' ? 'Paths only branch off other Paths.' : 'The game won’t allow ' + name + ' at ' + coord(i) + '.'
  const connected = reachable(place(board, i, card))
  for (const j of [...active, i])
    if (!connected.has(j)) return 'That would cut off ' + coord(j) + '.'
  return null
}

const withoutArchitect = (cells) => cells.map((id) => (id === 'architect' ? null : id))

export function openTiles(cells, id) {
  if (id === 'architect') return new Set(spots.filter((i) => !cells[i]))
  const scene = survey(cells)
  const open = new Set()
  for (const i of scene.active)
    for (const j of adj[i]) if (!cells[j] && !open.has(j) && !obstacle(scene, j, id)) open.add(j)
  return open
}

export function putRoom(cells, i, id) {
  if (i === entrance) return { error: 'The entrance stays where it is.' }
  if (cells[i] === id) return { cells }
  const next = id === 'architect' ? withoutArchitect(cells) : cells.slice()
  const occupied = next[i]
  if (!occupied && id !== 'architect') {
    const error = obstacle(survey(next), i, id)
    next[i] = id
    if (error && buildOrder(next))
      return { error: rooms[id].name + ' only fits at ' + coord(i) + ' before its neighbors. Remove one first.' }
    if (error) return { error }
  }
  if (occupied && id === 'architect') return { error: 'Pick an empty tile for the Architect.' }
  next[i] = id
  if (occupied) {
    const { error } = layoutError(next) ?? {}
    if (error) return { error: rooms[id].name + ' doesn’t fit at ' + coord(i) + '.' }
  }
  return { cells: next }
}

export function takeRoom(cells, i) {
  if (i === entrance || !cells[i]) return { cells, dropped: [] }
  const next = cells.slice()
  next[i] = null
  if (cells[i] === 'architect') return { cells: next, dropped: [] }
  const active = reachable(outline(next))
  const dropped = roomsIn(next).filter((j) => !active.has(j))
  for (const j of dropped) next[j] = null
  return { cells: next, dropped }
}

export function buildOrder(cells) {
  const raisers = rooms.garrison.upgrades
  for (const last of [[], raisers, ['garrison'], ['garrison', ...raisers]]) {
    const order = takeApart(cells, last)
    if (order) return order
  }
  return null
}

function takeApart(cells, first) {
  const left = cells.slice()
  const order = []
  for (let count = roomsIn(left).length; count > 0; count--) {
    const depth = new Set([entrance])
    const board = outline(left)
    for (const i of depth) for (const j of linked(board, i)) depth.add(j)
    if (depth.size !== count + 1) return null
    const inward = [...depth].reverse()
    const next = [...inward.filter((i) => first.includes(left[i])), ...inward].find((i) => {
      if (i === entrance) return false
      const id = left[i]
      left[i] = null
      const scene = survey(left)
      const removable = scene.active.size === count && !obstacle(scene, i, id)
      if (!removable) left[i] = id
      return removable
    })
    if (next === undefined) return null
    order.push(next)
  }
  return order.reverse()
}

export function layoutError(cells) {
  for (const id of ['sacrifice', 'architect'])
    if (cells.filter((c) => c === id).length > 1) return { error: 'That layout has two of ' + rooms[id].name + '.' }
  if (buildOrder(cells)) return null
  const without = (i) => cells.map((id, j) => (j === i ? null : id))
  const lab = roomsIn(cells).find((i) => cells[i] === 'synth' && buildOrder(without(i)))
  const reason = lab === undefined ? '' : ' Check the Synthflesh Lab at ' + coord(lab) + '.'
  return { error: 'That layout can’t be built in game.' + reason }
}
