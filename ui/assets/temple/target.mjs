import { adj, coord, reachable } from './connections.mjs'

export const entrance = 76
const symbols = [
  null,
  'path',
  'garrison',
  'commander',
  'armoury',
  'smithy',
  'spymaster',
  'synth',
  'surgeon',
  'golem',
  'alchemy',
  'thaumaturge',
  'corruption',
  'sacrifice',
  'generator',
  'vault',
  'architect',
]
const digits = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz'
const prefix = 'TS1'
export const parts = symbols.slice(1)
export const spots = Array.from({ length: 81 }, (_, i) => i).filter((i) => i !== entrance)

export const blank = () => Array.from({ length: 81 }, (_, i) => (i === entrance ? 'path' : null))
export const baseRoom = (id) => (id === 'legion' || id === 'transcendent' ? 'garrison' : id)
export const roomsIn = (cells) => spots.filter((i) => cells[i] && cells[i] !== 'architect')

function checksum(values) {
  return values.reduce((sum, value, n) => (sum * 31 + value * (n + 7)) % 3833, 17)
}
function toText(value, width = 1) {
  let text = ''
  for (let rest = BigInt(value); rest > 0n; rest /= 62n) text = digits[Number(rest % 62n)] + text
  return text.padStart(width, '0')
}

export function encodeLayout(cells) {
  const values = spots.map((i) => symbols.indexOf(cells[i] ?? null))
  const total = values.reduceRight((sum, value) => sum * 17n + BigInt(value), 0n)
  return prefix + toText(checksum(values), 2) + toText(total)
}

function fromText(code) {
  if (code.length < 6 || code.length > 61) return null
  let total = 0n
  for (const c of code.slice(5)) total = total * 62n + BigInt(digits.indexOf(c))
  const values = spots.map(() => {
    const value = Number(total % 17n)
    total /= 17n
    return value
  })
  if (total || toText(checksum(values), 2) !== code.slice(3, 5)) return null
  const cells = blank()
  spots.forEach((i, n) => (cells[i] = symbols[values[n]]))
  return cells
}

const invisible = /[\u00ad\u200b-\u200f\u202a-\u202e\u2060-\u2064\ufeff]/g
export function readCode(text) {
  const message = (typeof text === 'string' ? text : '').slice(0, 4000).replace(invisible, '')
  const found = [...message.matchAll(/(?:^|[^0-9A-Za-z])(TS1[0-9A-Za-z]*(?:[\s>]+[0-9A-Za-z]+){0,7})/g)]
  if (!found.length) return { error: 'That isn’t a layout code. Codes start with TS1.' }
  for (const [, words] of found) {
    let code = ''
    for (const word of words.split(/[\s>]+/)) {
      const cells = fromText((code += word))
      if (cells) return roomsIn(cells).length ? { cells } : { error: 'That layout is empty. Add some rooms first.' }
    }
  }
  return { error: 'That code is incomplete or has a typo. Copy it again.' }
}

export const layoutOf = ({ custom, layout, rush, smithies }) =>
  (custom && layout && !rush && !smithies && readCode(layout).cells) || null

export const isMatch = (id, c) => !!c && baseRoom(c.id) === id && !c.converted

export function layoutStatus(board, cells) {
  const boss = board.findIndex((c) => c?.id === 'architect')
  const home = cells.indexOf('architect')
  const wanted = roomsIn(cells)
  const missing = wanted.filter((i) => !board[i])
  const blocked = wanted.filter((i) => board[i] && !isMatch(cells[i], board[i]))
  const active = reachable(board)
  const works = (i) => active.has(i) && isMatch(cells[i], board[i])
  const done = wanted.filter(works).length
  const landing = new Set()
  if (home >= 0 && boss !== home) {
    for (let i = 0; i < 81; i++)
      if (Math.abs((i % 9) - (home % 9)) < 2 && Math.abs(Math.floor(i / 9) - Math.floor(home / 9)) < 2) landing.add(i)
    for (const i of adj[entrance]) landing.delete(i)
    landing.add(home)
  }
  const open = wanted.filter((i) => !landing.has(i))
  const settled = open.filter(works).length
  const moveBoss = boss >= 0 && boss !== home && (!!cells[boss] || (home >= 0 && settled >= open.length * 0.8))
  return { wanted, missing, blocked, done, total: wanted.length, boss, home, landing, moveBoss }
}

export function layoutSupply(board, cells) {
  const counts = {}
  for (const i of layoutStatus(board, cells).missing) counts[cells[i]] = (counts[cells[i]] ?? 0) + 1
  return counts
}

export function layoutGuide(board, cells) {
  const { done, total, blocked, home, boss, moveBoss } = layoutStatus(board, cells)
  if (done === total && (home < 0 || boss === home))
    return { label: 'Layout complete', detail: 'Keep adding side rooms. They take the losses, so your layout doesn’t.' }
  if (moveBoss)
    return {
      label: home >= 0 ? 'Move the Architect to ' + coord(home) : 'Move the Architect off ' + coord(boss),
      detail: 'Defeat him when you can reach him. He may land anywhere with open space, so check where he goes.',
    }
  const taken = blocked.filter((i) => board[i].id !== 'path' || board[i].converted)
  if (!taken.length) return null
  const tiles = taken.slice(0, 4).map(coord).join(', ') + (taken.length > 4 ? ' and more' : '')
  return {
    label: taken.length === 1 ? 'One layout tile is taken' : taken.length + ' layout tiles are taken',
    detail: 'Your layout can’t use what’s on ' + tiles + '. It can fill the space once that clears.',
  }
}
