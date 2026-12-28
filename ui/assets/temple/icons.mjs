import { direction, linked } from './connections.mjs'
import { biomes, rooms } from './rooms.mjs'
const drawings = {
  camera: 'M3 6h4l2-3h6l2 3h4a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1ZM16 13a4 4 0 1 1-8 0 4 4 0 1 1 8 0',
  clipboard: 'M8 5H5v16h14V5h-3M8 3h8v5H8zM9 12h6M9 16h4',
  upload: 'M12 16V3M6 9l6-6 6 6M3 15v6h18v-6',
  undo: 'M8 4 3 9l5 5M3 9h10a7 7 0 0 1 0 14h-3',
  redo: 'm16 4 5 5-5 5m5-5H11a7 7 0 0 0 0 14h3',
  reset: 'M3 4v6h6M4 9a9 9 0 1 1 0 7',
  guide: 'M12 6Q6 3 2 5v15q4-2 10 1 6-3 10-1V5q-4-2-10 1v15',
  menu: 'M3 6h18M3 12h18M3 18h18',
  close: 'm5 5 14 14M5 19 19 5',
  check: 'm4 12 5 5 11-11',
  next: 'M4 12h16m-7-7 7 7-7 7',
  back: 'M20 12H4m7-7-7 7 7 7',
  lock: 'M6 10h12v11H6zM8 10V7a4 4 0 0 1 8 0v3m-4 5v2',
  edit: 'm4 15-1 6 6-1L21 8l-5-5Zm9-9 5 5',
  erase: 'm3 13 10-10 8 8-10 10H9Zm5-5 8 8m-6 5h11',
  stats: 'M4 20V9m8 11V3m8 17v-7',
  plus: 'M12 5v14M5 12h14',
  minus: 'M5 12h14',
  medal: 'm6 2 6 8 6-8M4 2l5 8m11-8-5 8m3 5a6 6 0 1 1-12 0 6 6 0 1 1 12 0Zm-6-2v4m-2-2h4',
  down: 'm6 9 6 6 6-6',
  spark: 'm12 2 2.5 7.5L22 12l-7.5 2.5L12 22l-2.5-7.5L2 12l7.5-2.5z',
  example: 'M3 3h7v7H3zm11 0h7v7h-7zM3 14h7v7H3zm11 0h7v7h-7z',
  info: 'M12 11v6m0-10v.4M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0',
  search: 'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 6 6',
  layout: 'M12 2 22 12 12 22 2 12ZM7 7l10 10M17 7 7 17',
  copy: 'M8 8h12v13H8zM4 16V3h12',
}
export function icon(k) {
  return `<svg class="icon" aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="${drawings[k]}"/></svg>`
}

export const artwork = {
  ...Object.fromEntries(biomes.map((biome) => [biome, 'IconBiome' + biome])),
  gems: 'IconRewardGem',
  augments: 'IconRewardSocketable',
  tablets: 'IconRewardTablet',
  uniques: 'IconRewardUnique',
  extraction: 'IconRewardExtract',
  garrison: 'IconGarrison',
  armoury: 'IconArmoury',
  commander: 'IconCommander',
  spymaster: 'IconViperSpymaster',
  smithy: 'IconSmithy',
  alchemy: 'IconAlchemyLab',
  legion: 'IconViperLegionBarracks',
  transcendent: 'IconTranscendentBarracks',
  synth: 'IconSynthflesh',
  surgeon: 'IconFleshSurgeon',
  golem: 'IconGolemWorks',
  thaumaturge: 'IconThaumaturge',
  corruption: 'IconCorruption',
  sacrifice: 'IconSacrificialChamber',
  generator: 'IconGenerator',
  vault: 'IconVault',
  architect: 'IconArchitect',
  access: 'IconAccessChamber',
  reward: 'IconRewardCurrency',
  sacrificial: 'SacrificeRoom',
  atziri: 'IconAtziri',
}
export const medallionArt = {
  lock: 'MedallionPreventDeletionOfRoom',
  upgrade: 'MedallionLevelUpRoom',
  reroll: 'MedallionRerollRemainingRewardRoom',
  add: 'MedallionBonusRoom',
  extra: 'MedallionExtraRewardRoom',
  reward: 'MedallionRerollRewardRoom',
  waystone: 'MedallionRandomWaystoneModifier',
}
function image(file) {
  return `<img alt="" draggable="false" class="glyph" src="./assets/${file}.webp">`
}
export function medal(item) {
  return image(medallionArt[item.split(':')[0]])
}
export function glyph(id, mask = 15) {
  if (id !== 'path') return image(artwork[id])
  const arms = ['ne', 'se', 'sw', 'nw']
    .map((dir, bit) => (mask & (1 << bit) ? `<i class="${dir}"></i>` : ''))
    .join('')
  return `<span aria-hidden="true" class="glyph passage">${arms}</span>`
}

export const roman = ['', 'I', 'II', 'III', 'IV']
export function tileArt(board, i, mask = board[i].mask) {
  const { id, t } = board[i]
  const near = linked(board, i)
  const exits = near.reduce((all, j) => all | direction(i, j), mask)
  const joins = near.filter((j) => j > i).map((j) => `<i class="link ${j === i + 1 ? 'east' : 'south'}"></i>`)
  const tier = rooms[id].max > 1 ? `<small aria-hidden="true">${roman[t]}</small>` : ''
  return joins.join('') + glyph(id, exits) + tier
}
