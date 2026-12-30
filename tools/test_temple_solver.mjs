import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

import {
  PLAIN_MEDALLION_MAP,
  ROOM_BENCH_GUIDE,
  applyCaptureResult,
  applyEncounter,
  beginRun,
  biomes,
  blank,
  bossRoute,
  buildConsoleVerdicts,
  buildNoThinkingGuide,
  buildOrder,
  canRerollReward,
  canUseConsole,
  coord,
  createOmenConfig,
  demoState,
  doorsNeed,
  editTile,
  encodeLayout,
  encounterPlan,
  farmValue,
  forecast,
  initialState,
  juatalotliSources,
  layoutBoard,
  medallionIconUrl,
  medallionRooms,
  medallions,
  newEncounter,
  offered,
  openTiles,
  pathName,
  paths,
  planEncounter,
  planTurnSync,
  putRoom,
  readCode,
  recordPlan,
  recordRoomMedallion,
  restoreState,
  restricted,
  rewardValue,
  rewardWorth,
  roman,
  roomMedallions,
  rooms,
  runLayout,
  solveTemple,
  spareMedallion,
  submitHand,
  takeRoom,
  tile,
  tileIconUrl,
  wishes,
} from '../ui/assets/temple/bridge.mjs'
import { initial as upstreamInitial, restore as upstreamRestore } from '../ui/assets/temple/state.mjs'
import { defaultFarm, reachable, valuableFarm } from '../ui/assets/temple/engine.mjs'
import { artwork, medallionArt } from '../ui/assets/temple/icons.mjs'

const __dirname = path.dirname(fileURLToPath(import.meta.url))
const repoRoot = path.resolve(__dirname, '..')
const templeDir = path.join(repoRoot, 'ui', 'assets', 'temple')

const at = (cell) => 'ABCDEFGHI'.indexOf(cell[0]) + 9 * (Number(cell[1]) - 1)

function makeBoard(spec) {
  const board = initialState().board
  for (const token of spec.trim().split(/\s+/)) {
    if (!token) continue
    const [cell, id, t = '1', mask = '15'] = token.split(':')
    board[at(cell)] = tile(id, Number(t), Number(mask))
  }
  return board
}

const sampleEconomy = {
  divineEx: 240,
  roomValues: {
    extraction: { ex: 571, div: 2.38, item: 'Orb of Extraction' },
    corruption: { ex: 451, div: 1.88, item: "Architect's Orb" },
    sacrifice: { ex: 271, div: 1.13, item: 'Vaal Cultivation Orb' },
    alchemy: { ex: 202, div: 0.84, item: 'Core Destabiliser' },
    thaumaturge: { ex: 122, div: 0.51, item: 'Crystallised Corruption' },
    smithy: { ex: 48, div: 0.2, item: 'Vaal Infuser' },
    reward: { ex: 120, div: 0.5, item: "Kishara's Currency" },
    gems: { ex: 168, div: 0.7, item: 'Lineage Support Gem' },
    augments: { ex: 144, div: 0.6, item: 'Perfect Rune Cache' },
  },
  economyWeights: {
    extraction: 58,
    corruption: 46,
    sacrifice: 28,
    alchemy: 22,
    thaumaturge: 14,
    tablets: 8,
    smithy: 1.0,
    gems: 28,
    augments: 20,
    reward: 32,
  },
}

// ---------------------------------------------------------------------------
// 1. Core Solver, Blueprint, State Round-Trip & Asset Integrity
// ---------------------------------------------------------------------------

test('core solver: demoState, planTurnSync, solveTemple fallback, and state restore round-trip', async () => {
  const state = demoState({
    preferredBiome: 'Forest',
    richesOfTheEmpire: true,
    protectedTreasures: true,
    economyWeights: sampleEconomy.economyWeights,
  })
  state.phase = 'plan'

  const syncPlan = planTurnSync(state)
  const asyncPlan = await solveTemple(state)
  assert.deepEqual(asyncPlan, syncPlan)
  assert.ok(syncPlan.moves.length >= 1, 'demo hand should produce at least 1 placement')
  assert.equal(syncPlan.board.length, 81)

  // State JSON round-trip preserves state.omen cleanly
  const restored = restoreState(JSON.stringify(state))
  assert.deepEqual(restored.omen, state.omen)

  // Upstream state without omen keeps omen undefined (100% backward compatible)
  const legacy = upstreamRestore(JSON.stringify(upstreamInitial()))
  assert.equal(legacy.omen, undefined)
})

test('core layout builder: encodeLayout, readCode, putRoom, takeRoom, buildOrder, layoutBoard', () => {
  let cells = blank()
  const seq = [
    ['E8', 'path'],
    ['D8', 'garrison'],
    ['C8', 'commander'],
    ['F8', 'smithy'],
    ['G8', 'golem'],
  ]
  for (const [cell, id] of seq) {
    const allowed = openTiles(cells, id)
    assert.ok(allowed.has(at(cell)), `${id} should be allowed at ${cell}`)
    const res = putRoom(cells, at(cell), id)
    assert.ok(!res.error, res.error)
    cells = res.cells
  }
  const order = buildOrder(cells)
  assert.ok(Array.isArray(order) && order.length === seq.length)
  const code = encodeLayout(cells)
  assert.match(code, /^TS1/)
  const decoded = readCode(code)
  assert.deepEqual(decoded.cells, cells)

  const board = layoutBoard(cells, 4)
  assert.equal(board[at('F8')].id, 'smithy')
  assert.equal(board[at('F8')].t, 2, 'Smithy adjacent to Golem Works upgrades to Tier II')

  const removed = takeRoom(cells, at('D8'))
  assert.ok(removed.dropped.includes(at('C8')), 'removing D8 drops dependent C8')
})

test('core strategies: Rush, Snake, Smithies, and Encounters execute cleanly', () => {
  // Rush toward Architect
  const rushBoard = makeBoard('E8:path E7:path E6:path E4:architect')
  const rushState = {
    ...initialState(),
    rush: true,
    phase: 'review',
    board: rushBoard,
    hand: [tile('path', 1, 5)],
  }
  const rPlan = planTurnSync(rushState)
  assert.equal(rPlan.route.ready, true)
  assert.equal(rPlan.moves[0].i, at('E5'))

  // Smithies farm raises T2 Smithy to T3 with Quipolatl
  const smithyBoard = makeBoard('E8:path E7:path D8:smithy:2 D7:golem A1:architect')
  const smithyState = {
    ...initialState(),
    atlasReady: true,
    smithies: true,
    phase: 'review',
    board: smithyBoard,
    hand: [],
    inventory: ['upgrade'],
  }
  const sPlan = planTurnSync(smithyState)
  assert.equal(sPlan.board[at('D8')].t, 3)
  assert.deepEqual(sPlan.spend, [{ i: at('D8'), n: 0 }])

  // Altar encounter sacrifices low-value Synthflesh Lab to upgrade Sacrificial Chamber
  const altarBoard = makeBoard('E8:path D8:sacrifice:1 F8:synth:1')
  const altarState = {
    ...initialState(),
    phase: 'plan',
    board: altarBoard,
    encounter: { ...newEncounter('altar', true), tiles: [at('F8')] },
  }
  const aPlan = planEncounter(altarState)
  assert.equal(aPlan.moves.length, 1)
  assert.equal(aPlan.board[at('D8')].t, 2)
  const afterAltar = applyEncounter(altarState, aPlan.board)
  assert.equal(afterAltar.encounter, null)
  assert.equal(afterAltar.board[at('D8')].t, 2)
})

test('bundled assets: all 39 webp icons exist on disk and URL helpers resolve cleanly', () => {
  const assetsDir = path.join(templeDir, 'assets')
  const diskFiles = fs.readdirSync(assetsDir).filter((f) => f.endsWith('.webp'))
  assert.equal(diskFiles.length, 39, 'expected exactly 39 .webp icons')

  for (const [id, file] of Object.entries(artwork)) {
    const url = tileIconUrl(id)
    assert.ok(url && url.endsWith(`/assets/${file}.webp`), `bad tileIconUrl for ${id}: ${url}`)
    assert.ok(fs.existsSync(path.join(assetsDir, `${file}.webp`)), `missing file ${file}.webp`)
  }
  for (const [id, file] of Object.entries(medallionArt)) {
    const url = medallionIconUrl(id)
    assert.ok(url && url.endsWith(`/assets/${file}.webp`), `bad medallionIconUrl for ${id}: ${url}`)
    assert.ok(fs.existsSync(path.join(assetsDir, `${file}.webp`)), `missing file ${file}.webp`)
  }
  assert.equal(medallionIconUrl('add:smithy'), medallionIconUrl('add'))
})

// ---------------------------------------------------------------------------
// 2. Upgrade 1: Biome Scoring & Hayoxi Protection
// ---------------------------------------------------------------------------

test('Upgrade 1: preferredBiome (Forest) gets positive score, wins Console picks, and is protected from Hayoxi', () => {
  const forest = tile('Forest')
  const desert = tile('Desert')

  // Upstream baseline (no omen): Forest worth 0 and rerollable by Hayoxi
  assert.equal(rewardWorth(forest), 0)
  assert.equal(canRerollReward(forest), true)

  // Omen preferredBiome = Forest
  const omen = createOmenConfig({ preferredBiome: 'Forest' })
  assert.equal(rewardWorth(forest, omen), 42)
  assert.ok(rewardWorth(forest, omen) > rewardWorth(tile('reward'), omen), 'Forest (42) beats generic Currency Vault (32)')
  assert.equal(rewardWorth(desert, omen), 0, 'non-preferred biome stays 0')

  // Hayoxi protection: Forest NEVER rerolled, Desert still rerollable
  assert.equal(canRerollReward(forest, omen), false)
  assert.equal(canRerollReward(desert, omen), true)

  // roomMedallions skips Forest and targets Desert instead (or returns [] if only Forest exists)
  const onlyForestBoard = makeBoard('E8:path D8:Forest')
  const onlyForestState = {
    ...initialState({ preferredBiome: 'Forest' }),
    phase: 'review',
    board: onlyForestBoard,
    inventory: ['reward'],
  }
  const onlyForestPlan = { board: onlyForestBoard, spend: [], cards: [], moves: [], reroll: false }
  assert.deepEqual(roomMedallions(onlyForestState, onlyForestPlan), [])

  // Without omen, upstream Hayoxi WOULD reroll Forest
  const noOmenState = { ...upstreamInitial(), phase: 'review', board: onlyForestBoard, inventory: ['reward'] }
  assert.deepEqual(roomMedallions(noOmenState, onlyForestPlan), [{ item: 'reward', i: at('D8') }])

  // Xipocado's Console actively picks Forest ahead of Currency Vault when only 1 lit slot exists
  const consoleBoard = makeBoard('E8:architect')
  const consoleEvent = {
    ...newEncounter('console', true),
    cards: [{ id: 'reward' }, { id: 'Forest' }, { id: 'Desert' }],
    tiles: [at('D8')],
    review: true,
  }
  const upstreamConsole = encounterPlan(consoleBoard, consoleEvent, true, false)
  assert.equal(upstreamConsole.moves[0].card.id, 'reward', 'upstream picks Currency Vault and ignores Forest')

  const omenConsole = encounterPlan(consoleBoard, consoleEvent, true, false, { cap: 4, fullAtlas: true, omen })
  assert.equal(omenConsole.moves.length, 1)
  assert.equal(omenConsole.moves[0].card.id, 'Forest', 'Omen picks preferredBiome Forest ahead of Currency Vault')
})

// ---------------------------------------------------------------------------
// 3. Upgrade 2: Live Economy-Aware Valuation + Riches / Protected Multipliers
// ---------------------------------------------------------------------------

test('Upgrade 2: live economy weights value Extraction Chamber & Jiquani Vault and apply Riches/Protected multipliers', () => {
  const extraction = tile('extraction')
  const augments = tile('augments')
  const tablets = tile('tablets')

  // Upstream baseline: Extraction & Augments hardcoded to 0
  assert.equal(rewardWorth(extraction), 0)
  assert.equal(rewardWorth(augments), 0)

  // With live economyWeights
  const omenEcon = createOmenConfig({ economyWeights: sampleEconomy.economyWeights })
  assert.equal(rewardWorth(extraction, omenEcon), 58)
  assert.equal(rewardWorth(augments, omenEcon), 20)
  assert.equal(rewardWorth(tablets, omenEcon), 8)
  assert.ok(rewardWorth(extraction, omenEcon) > rewardWorth(tile('reward'), omenEcon))

  // Extraction Chamber is protected from Hayoxi reroll when economy values it high
  assert.equal(canRerollReward(extraction, omenEcon), false)
  assert.equal(canRerollReward(tablets, omenEcon), true, 'low-value tablets (8) remain rerollable')

  // Riches of the Empire (x1.15) and Protected Treasures (x1.5 on restricted vaults)
  const omenBoosted = createOmenConfig({
    economyWeights: sampleEconomy.economyWeights,
    richesOfTheEmpire: true,
    protectedTreasures: true,
  })
  assert.ok(
    Math.abs(rewardWorth(extraction, omenBoosted) - 58 * 1.15 * 1.5) < 1e-6,
    'extraction should scale by 1.15 * 1.5',
  )

  // Xipocado's Console actively picks Extraction Chamber & Augments Vault, prioritizing Extraction
  const board = makeBoard('E8:architect')
  const event = {
    ...newEncounter('console', true),
    cards: [{ id: 'uniques' }, { id: 'augments' }, { id: 'extraction' }],
    tiles: [at('D8'), at('F8')],
    review: true,
  }
  const upstreamPick = encounterPlan(board, event, true, false)
  assert.equal(upstreamPick.moves.length, 0, 'upstream auto-picks none of uniques/augments/extraction')

  const omenPick = encounterPlan(board, event, true, false, { cap: 4, fullAtlas: true, omen: omenEcon })
  assert.deepEqual(
    omenPick.moves.map((m) => m.card.id),
    ['extraction', 'augments'],
    'Omen auto-picks Extraction first, then Augments',
  )

  // FarmValue modestly boosts T3/T4 Corruption, Sacrifice, Alchemy, Thaumaturge crafting benches
  const benchBoard = makeBoard('E8:path D8:corruption:3 F8:sacrifice:3 E7:thaumaturge:3')
  const active = new Set([at('E9'), at('E8'), at('D8'), at('F8'), at('E7')])
  const baseFarm = farmValue(benchBoard, active, { fullAtlas: true, cap: 4 })
  const econFarm = farmValue(benchBoard, active, { fullAtlas: true, cap: 4, omen: omenEcon })
  const richesFarm = farmValue(benchBoard, active, { fullAtlas: true, cap: 4, omen: omenBoosted })
  const expectedDelta = (46 + 28 + 14) * 0.25
  assert.ok(Math.abs(econFarm - baseFarm - expectedDelta) < 1e-6, 'bench rooms scale by economy weights')
  assert.ok(
    Math.abs(richesFarm - baseFarm - expectedDelta * 1.15) < 1e-6,
    'Riches of the Empire scales bench bonuses by 1.15',
  )
})

// ---------------------------------------------------------------------------
// 4. Upgrade 3: Verified 1.0.1 Juatalotli Drop-Source Fix
// ---------------------------------------------------------------------------

test('Upgrade 3: Juatalotli surfaces in wishes() for Spymaster and T3/T4 drop-source rooms without boss fight', () => {
  // Board with connected Spymaster T1 and distant Architect (no boss fight!)
  const spyBoard = makeBoard('E8:path D8:spymaster:1 A1:architect')
  const legacyState = { ...upstreamInitial(), atlasReady: true, phase: 'review', board: spyBoard }
  const legacyWishes = wishes(legacyState, planTurnSync(legacyState))
  assert.ok(!legacyWishes.some((w) => w.item === 'lock'), 'upstream suppresses Juatalotli without boss fight')

  const omenSpyState = { ...initialState(), atlasReady: true, phase: 'review', board: spyBoard }
  const omenSpyWishes = wishes(omenSpyState, planTurnSync(omenSpyState))
  const lockWish = omenSpyWishes.find((w) => w.item === 'lock')
  assert.ok(lockWish, 'Omen surfaces Juatalotli when Spymaster is connected')
  assert.match(lockWish.reason, /Spymaster/)

  // Board with T3 Smithy (and NO boss fight, NO Spymaster)
  const smithyBoard = makeBoard('E8:path D8:smithy:3 A1:architect')
  const omenSmithyState = {
    ...initialState(),
    atlasReady: true,
    phase: 'review',
    board: smithyBoard,
    inventory: ['reroll'],
  }
  const smithyWishes = wishes(omenSmithyState, planTurnSync(omenSmithyState))
  const smithyLock = smithyWishes.find((w) => w.item === 'lock')
  assert.ok(smithyLock, 'Omen surfaces Juatalotli for connected T3 Smithy')
  assert.match(smithyLock.reason, /T3 Smithy/)

  // T2 Smithy does NOT qualify as a Juatalotli drop source
  const t2SmithyBoard = makeBoard('E8:path D8:smithy:2 A1:architect')
  assert.equal(juatalotliSources(t2SmithyBoard).length, 0)

  // All verified T3/T4 rooms qualify
  for (const id of ['smithy', 'legion', 'surgeon', 'alchemy', 'thaumaturge', 'sacrifice']) {
    const b = makeBoard(`E8:path D8:${id}:3`)
    assert.equal(juatalotliSources(b).length, 1, `${id} T3 must be a verified Juatalotli drop source`)
  }

  // Explicitly disabling juatalotliDropFix restores upstream suppression
  const disabledState = {
    ...initialState({ juatalotliDropFix: false }),
    atlasReady: true,
    phase: 'review',
    board: spyBoard,
  }
  const disabledWishes = wishes(disabledState, planTurnSync(disabledState))
  assert.ok(!disabledWishes.some((w) => w.item === 'lock'))
})

// ---------------------------------------------------------------------------
// 5. Upgrade 4: Accurate 1.0.1 Room Bench Descriptions
// ---------------------------------------------------------------------------

test('Upgrade 4: Alchemy Lab and Flesh Surgeon descriptions match verified PoE 2 1.0.1 mechanics', () => {
  assert.match(rooms.alchemy.description, /T4 boss drops extra Soul Cores safely/)
  assert.match(rooms.alchemy.description, /Soul Core Infuser destabilises/)
  assert.match(rooms.surgeon.description, /T3 grants 1 Transcendent Limb mod \(T4 grants 2\)/)
  assert.match(rooms.surgeon.description, /does not destabilise room/)
})

// ---------------------------------------------------------------------------
// 6. Zero-Jargon No-Thinking Coach Engine (buildNoThinkingGuide)
// ---------------------------------------------------------------------------

test('buildNoThinkingGuide: Phase 1 consoleSteps + Phase 2 insideTemple DOs/DON Ts + live prices', () => {
  // Build a properly connected board with:
  // - E8:path, E7:path, E6:path spine
  // - Spymaster at D8 (so Garrison placed beside it converts into Legion Barracks II)
  // - T4 Alchemy Lab at F8 (T4 boss SAFE vs Soul Core Infuser DO NOT TOUCH)
  // - T3 Corruption Chamber at D7 (connected via E7:path -> Architect's Orb 1.88 Div DO NOT TOUCH)
  // - Extraction Chamber at F7 (connected via E7:path -> Orb of Extraction 2.38 Div MUST LOOT)
  // - T3 Smithy at D6 (connected via E6:path -> Masterwork Forge SAFE Vaal Infuser)
  // - Treasure Vault at F6 (connected via E6:path -> central chest DO NOT TOUCH)
  // - T3 Flesh Surgeon at E5 (connected via E6:path -> SAFE Transcendent Limb bench)
  // - Architect at A1 (not connected)
  const board = makeBoard(
    'E8:path E7:path E6:path D8:spymaster:1 F8:alchemy:4 D7:corruption:3 F7:extraction:1 D6:smithy:3 F6:vault:1 E5:surgeon:3 A1:architect',
  )
  const state = {
    ...initialState({
      preferredBiome: 'Forest',
      richesOfTheEmpire: true,
      protectedTreasures: true,
      economyWeights: sampleEconomy.economyWeights,
    }),
    atlasReady: true,
    snake: false,
    phase: 'review',
    board,
    hand: [tile('garrison'), tile('path', 1, 5)],
    inventory: ['upgrade', 'lock', 'waystone'],
    waystones: { active: 2, target: 4, remaining: 10 },
  }
  const plan = planTurnSync(state)
  const guide = buildNoThinkingGuide(state, plan, sampleEconomy)

  // Phase 1 checks
  assert.equal(guide.phase, 'console')
  assert.ok(guide.headline.length > 5)
  assert.ok(guide.consoleSteps.length >= 2)
  assert.equal(guide.consoleSteps[0].num, 1)
  assert.equal(guide.consoleSteps.at(-1).kind, 'open-temple')
  assert.match(guide.consoleSteps.at(-1).title, /Open Temple/)

  // Verify Garrison conversion reason appears when placed beside Spymaster
  const legionStep = guide.consoleSteps.find((s) => s.kind === 'place' && s.roomId === 'legion')
  assert.ok(legionStep, 'Garrison placed beside Spymaster should convert to Legion Barracks')
  assert.match(legionStep.detail, /converts into Legion Barracks/)

  // Verify Zantipi Waystone step appeared
  const wsStep = guide.consoleSteps.find((s) => s.kind === 'waystone')
  assert.ok(wsStep, 'should emit Zantipi waystone step')
  assert.match(wsStep.title, /\+1 Waystone Mod/)

  // Phase 2 checks: Boss Verdict
  assert.equal(guide.insideTemple.bossVerdict.tone, 'safe')
  assert.match(guide.insideTemple.bossVerdict.title, /NO BOSS FIGHT/)

  // Phase 2 checks: Must Loot
  const extractionLoot = guide.insideTemple.mustLoot.find((x) => x.roomId === 'extraction')
  assert.ok(extractionLoot, 'Extraction Chamber must be in mustLoot')
  assert.ok(extractionLoot.priceDiv > 3.5, 'Extraction Chamber price reflects Riches x1.15 * Protected x1.5')
  assert.match(extractionLoot.priceText, /Div/)
  assert.equal(extractionLoot.richesBoosted, true)
  assert.equal(extractionLoot.protectedBoosted, true)

  const smithyLoot = guide.insideTemple.mustLoot.find((x) => x.roomId === 'smithy')
  assert.ok(smithyLoot, 'T3 Smithy Masterwork Forge must be in mustLoot')
  assert.match(smithyLoot.action, /Vaal Infuser/)
  assert.match(smithyLoot.action, /SAFE/)

  const alchemyBossLoot = guide.insideTemple.mustLoot.find((x) => x.roomId === 'alchemy')
  assert.ok(alchemyBossLoot, 'T4 Alchemy Lab boss must be listed as safe in mustLoot')
  assert.match(alchemyBossLoot.action, /Kill T4 Alchemy Lab boss safely/)

  const surgeonLoot = guide.insideTemple.mustLoot.find((x) => x.roomId === 'surgeon')
  assert.ok(surgeonLoot, 'T3 Flesh Surgeon bench must be listed as safe in mustLoot')
  assert.match(surgeonLoot.action, /SAFE/)

  // Phase 2 checks: Do Not Touch
  const alchemyWarn = guide.insideTemple.doNotTouch.find((x) => x.roomId === 'alchemy')
  assert.ok(alchemyWarn, 'T4 Alchemy Lab Soul Core Infuser must be in doNotTouch')
  assert.match(alchemyWarn.warning, /Soul Core Infuser/)
  assert.match(alchemyWarn.cashoutText, /Core Destabiliser/)

  const corruptionWarn = guide.insideTemple.doNotTouch.find((x) => x.roomId === 'corruption')
  assert.ok(corruptionWarn, 'T3 Corruption Chamber must be in doNotTouch')
  assert.match(corruptionWarn.cashoutText, /Architect's Orb/)
  assert.match(corruptionWarn.cashoutText, /Div/)

  const vaultWarn = guide.insideTemple.doNotTouch.find((x) => x.roomId === 'vault')
  assert.ok(vaultWarn, 'Treasure Vault central chest must be in doNotTouch')

  // Medallion wishes translated with PLAIN_MEDALLION_MAP
  assert.ok(guide.insideTemple.pickUpMedallions.length >= 1)
  for (const m of guide.insideTemple.pickUpMedallions) {
    assert.ok(m.plainLabel && m.reason && m.iconUrl)
  }

  // Summary stats
  assert.ok(guide.summaryStats.currentRooms >= 5)
  assert.equal(guide.summaryStats.targetRooms, 50)
  assert.ok(guide.summaryStats.keyBonuses.length > 0)
})

test('buildNoThinkingGuide: reroll, skip-hand, Atziri kill, and Spymaster risk verdicts', () => {
  // 1. Atziri Kill verdict in Rush
  const atziriBoard = makeBoard(
    'E8:path E7:path E6:path E5:path E4:path E3:path E2:path E1:access D8:garrison F8:armoury',
  )
  const atziriState = { ...initialState(), rush: true, phase: 'review', board: atziriBoard, hand: [] }
  const atziriGuide = buildNoThinkingGuide(atziriState, planTurnSync(atziriState), sampleEconomy)
  assert.equal(atziriGuide.insideTemple.bossVerdict.tone, 'fight')
  assert.match(atziriGuide.insideTemple.bossVerdict.title, /KILL ATZIRI at E1/)

  // 2. Royal Access without E1 warning
  const riskBoard = makeBoard('E8:path D8:access')
  const riskState = { ...initialState(), rush: true, phase: 'review', board: riskBoard, hand: [] }
  const riskGuide = buildNoThinkingGuide(riskState, null, sampleEconomy)
  assert.equal(riskGuide.insideTemple.bossVerdict.tone, 'warn')
  assert.match(riskGuide.insideTemple.bossVerdict.title, /Royal Access Connected Without Atziri Door/)

  // 3. Exposed Spymaster risk when 2 Spymasters are connected
  const spyRiskBoard = makeBoard('E8:path D8:spymaster:1 F8:spymaster:1')
  const spyRiskState = { ...initialState(), phase: 'review', board: spyRiskBoard, hand: [] }
  const spyRiskGuide = buildNoThinkingGuide(spyRiskState, null, sampleEconomy)
  assert.ok(spyRiskGuide.insideTemple.spymasterRisk.length >= 1)
  assert.match(spyRiskGuide.insideTemple.spymasterRisk[0].warning, /Spymaster/)

  // 4. Skip-hand step when plan places nothing and has hand cards
  const skipState = { ...initialState(), phase: 'review', board: atziriBoard, hand: [tile('synth')] }
  const emptyPlan = { board: atziriBoard, cards: [tile('synth')], moves: [], spend: [], skipped: [0], reroll: false }
  const skipGuide = buildNoThinkingGuide(skipState, emptyPlan, sampleEconomy)
  assert.equal(skipGuide.consoleSteps[0].kind, 'skip-hand')
  assert.match(skipGuide.consoleSteps[0].title, /Ctrl\+Click Run Temple/)

  // 5. Reroll step when plan.reroll is true
  const rerollPlan = { board: atziriBoard, cards: [tile('synth')], moves: [], spend: [], skipped: [0], reroll: true }
  const rerollGuide = buildNoThinkingGuide(
    { ...skipState, inventory: ['reroll'] },
    rerollPlan,
    sampleEconomy,
  )
  assert.equal(rerollGuide.phase, 'reroll')
  assert.equal(rerollGuide.consoleSteps[0].kind, 'reroll')
  assert.match(rerollGuide.consoleSteps[0].title, /Puhuarte/)
})

// ---------------------------------------------------------------------------
// 7. applyCaptureResult wrapper
// ---------------------------------------------------------------------------

test('applyCaptureResult: handles clean capture, uncertain review gating, and console rewards', () => {
  const state = initialState()
  const cleanCapture = {
    board: { [at('E9')]: tile('path', 1, 15), [at('E8')]: tile('path', 1, 15), [at('D8')]: tile('garrison', 1) },
    hand: { items: [tile('armoury'), tile('path', 1, 5)], partial: false },
    inventory: { items: ['lock', 'upgrade'], partial: false },
    uncertain: [],
    hidden: [],
    conflicts: {},
    lit: [],
  }
  const applied = applyCaptureResult(state, null, cleanCapture)
  assert.equal(applied.applied, true)
  assert.equal(applied.needsReview, false)
  assert.equal(applied.state.phase, 'plan')
  assert.equal(applied.state.board[at('D8')].id, 'garrison')
  assert.equal(applied.state.hand.length, 2)
  assert.deepEqual(applied.state.inventory, ['lock', 'upgrade'])

  // Uncertain tiles pause for review unless forceApply is true
  const unsureCapture = { ...cleanCapture, uncertain: [at('D8')] }
  const paused = applyCaptureResult(state, null, unsureCapture)
  assert.equal(paused.applied, false)
  assert.equal(paused.needsReview, true)
  assert.equal(paused.uncertainCount, 1)

  // Architect console capture opens encounter cleanly
  const bossState = { ...initialState(), phase: 'plan', board: makeBoard('E8:architect') }
  const consoleCapture = {
    board: { [at('E9')]: tile('path', 1, 15), [at('E8')]: tile('architect') },
    rewards: { items: [tile('extraction'), tile('Forest')], partial: false },
    lit: [at('D8'), at('F8')],
    uncertain: [],
    hidden: [],
    conflicts: {},
  }
  const consoleApplied = applyCaptureResult(bossState, null, consoleCapture, { atConsole: true })
  assert.equal(consoleApplied.applied, true)
  assert.equal(consoleApplied.openEncounter, true)
  assert.equal(consoleApplied.state.encounter.kind, 'console')
  assert.deepEqual(
    consoleApplied.state.encounter.cards.map((c) => c.id),
    ['extraction', 'Forest'],
  )
})

// ---------------------------------------------------------------------------
// 8. Invariants: ZERO Unicode Emojis & MPL-2.0 Licensing Hygiene
// ---------------------------------------------------------------------------

test('invariants: zero Unicode emojis across all ui/assets/temple/* and tools/test_temple_solver.mjs + MPL-2.0 headers', () => {
  const forbiddenEmoji = /[\u{1F300}-\u{1FAFF}\u{2600}-\u{26FF}\u{2700}-\u{27BF}\u{FE0F}\u{200D}]/u

  assert.ok(fs.existsSync(path.join(templeDir, 'LICENSE')), 'MPL-2.0 LICENSE must exist')
  assert.ok(fs.existsSync(path.join(templeDir, 'NOTICE.txt')), 'NOTICE.txt must exist')

  const filesToScan = [
    ...fs
      .readdirSync(templeDir)
      .filter((f) => f.endsWith('.mjs') || f.endsWith('.txt') || f === 'LICENSE')
      .map((f) => path.join(templeDir, f)),
    path.join(repoRoot, 'tools', 'test_temple_solver.mjs'),
  ]
  for (const filePath of filesToScan) {
    const content = fs.readFileSync(filePath, 'utf8')
    const match = content.match(forbiddenEmoji)
    assert.equal(
      match,
      null,
      `Forbidden Unicode emoji found in ${path.relative(repoRoot, filePath)}: ${match?.[0]}`,
    )
  }

  const modifiedFiles = [
    'rooms.mjs',
    'state.mjs',
    'engine.mjs',
    'encounters.mjs',
    'rush.mjs',
    'wishes.mjs',
    'route.mjs',
    'capture-worker.mjs',
    'bridge.mjs',
  ]
  for (const f of modifiedFiles) {
    const head = fs.readFileSync(path.join(templeDir, f), 'utf8').split(/\r?\n/).slice(0, 5).join('\n')
    assert.match(head, /Mozilla Public/, `${f} must include MPL-2.0 Exhibit A header`)
    assert.match(head, /https:\/\/github\.com\/HonorCodes\/a-temple-solver/, `${f} must cite upstream repo`)
  }
})

// ---------------------------------------------------------------------------
// 9. Multi-Turn Campaign Simulation (Deckbuilder Loop, Boss Rush, Room Meds)
// ---------------------------------------------------------------------------

test('multi-turn deckbuilder campaign simulation across Farm Snake, Boss Rush -> Atziri, and room medallions', async () => {
  const {
    solveTemple,
    recordPlan,
    recordRoomMedallion,
    roomMedallions,
    runLayout,
    completeRun,
    applyEncounter,
    planEncounter,
    pool,
    amendRun,
    restoreState,
    editTile,
    offered,
    paths,
    skipFight,
    canRecordExposedRun,
    recordExposedRun,
  } = await import('../ui/assets/temple/bridge.mjs')

  const makeRng = (seed) => {
    let s = seed >>> 0
    return () => {
      s = (s + 0x6d2b79f5) >>> 0
      let t = Math.imul(s ^ (s >>> 15), 1 | s)
      t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296
    }
  }
  const dealHand = (rng, n = 6) => {
    const poolRooms = offered.filter((id) => id !== 'path')
    return Array.from({ length: n }, () =>
      rng() < 0.38
        ? tile('path', 1, paths[Math.floor(rng() * paths.length)])
        : tile(poolRooms[Math.floor(rng() * poolRooms.length)]),
    )
  }

  const liveEcon = {
    divineEx: 350.8,
    roomValues: {
      extraction: { estEx: 835, estDiv: 2.38, anchorItem: 'Orb of Extraction' },
      alchemy: { estEx: 455, estDiv: 1.3, anchorItem: 'Core Destabiliser' },
      smithy: { estEx: 294, estDiv: 0.84, anchorItem: 'Vaal Infuser (4-type avg)' },
      tablets: { estEx: 53, estDiv: 0.15, anchorItem: 'Ancient Infuser' },
    },
    solverWeights: {
      extraction: 57.1,
      corruption: 46.0,
      gems: 42.0,
      reward: 32.0,
      alchemy: 31.2,
      sacrifice: 27.9,
      augments: 20.4,
      thaumaturge: 12.6,
      smithy: 1.05,
      tablets: 4.0,
    },
  }

  // 1. Multi-turn Boss Rush with Estazunti room medallion + Xipocado's Console + Architect respawn
  const rng = makeRng(202)
  let st = initialState({
    preferredBiome: 'Forest',
    richesOfTheEmpire: true,
    protectedTreasures: true,
    economyWeights: liveEcon.solverWeights,
    juatalotliDropFix: true,
  })
  st.phase = 'plan'
  st.rush = true
  st.snake = false
  st.atlasReady = true
  st.progress = true
  st.board = editTile(st.board, at('E8'), tile('path', 1, 15), 4)
  st.board = editTile(st.board, at('E7'), tile('path', 1, 15), 4)
  st.board = editTile(st.board, at('E6'), tile('garrison'), 4)
  st.board = editTile(st.board, at('E5'), tile('architect'), 4)
  st.inventory = ['extra', 'lock']

  let archKills = 0
  let sawPathStepExits = false
  for (let turn = 1; turn <= 5; turn++) {
    st.hand = turn === 1 ? [tile('path', 1, 5), ...dealHand(rng, 5)] : dealHand(rng, 6)
    let plan = await solveTemple(st)
    const guide = buildNoThinkingGuide(st, plan, liveEcon)
    assert.ok(guide.consoleSteps.length > 0, `turn ${turn} must emit consoleSteps`)
    if (guide.consoleSteps.some((s) => s.exits && s.mask != null)) sawPathStepExits = true

    // Apply Estazunti room medallion cleanly if recommended
    for (const rm of roomMedallions(st, plan)) {
      if (rm.item === 'extra') {
        const applied = recordRoomMedallion(st, plan, 'extra', rm.i)
        assert.ok(applied && applied.patch && applied.plan, 'recordRoomMedallion(extra) must succeed')
        st = { ...st, ...applied.patch }
        plan = applied.plan
      }
    }

    const patch = recordPlan(st, plan, false)
    st = { ...st, ...(patch ?? (canRecordExposedRun(st) ? recordExposedRun(st) : {})) }
    assert.ok(st.run, `turn ${turn} must enter active run`)

    if (st.run.step === 'architect' && !skipFight(st.board, st, 'architect')) {
      archKills++
      const enc = newEncounter('console', st.atlasReady)
      enc.area = '75+'
      const allowed = pool(st.board, enc)
      assert.ok(allowed.includes('extraction'), 'extraction must be in 75+ console pool')
      enc.cards = [
        ...(allowed.includes('access') ? [{ id: 'access' }] : []),
        { id: 'extraction' },
        { id: 'tablets' },
      ]
      enc.tiles = [at('D5'), at('F5'), at('E4')].filter((k) => !st.board[k])
      st = { ...st, encounter: enc }
      const ep = planEncounter(st)
      if (ep && Array.isArray(ep.board)) {
        st = { ...st, ...applyEncounter(st, ep.board) }
        const rlAfter = runLayout(st)
        if (rlAfter.needsArchitect) {
          st = { ...st, run: amendRun(st.run, st.board, at('D2'), tile('architect')) }
        }
      }
    }

    const rl = runLayout(st)
    st = { ...st, ...completeRun(st, rl.board) }
    const rt = restoreState(JSON.stringify(st))
    assert.equal(rt.board.length, 81)
    st = { ...rt, omen: st.omen }
  }
  assert.ok(archKills >= 1, 'Boss Rush simulation must defeat Architect and resolve Xipocado Console')
  assert.ok(
    rewardWorth({ id: 'tablets' }, st.omen) < 16 && rewardWorth({ id: 'extraction' }, st.omen) >= 16,
    'Live economy weights must keep cheap 0.15d tablets below Rush detour threshold and Extraction above it',
  )
  // Verify Path step exposes structured exits/mask metadata when a Path card is placed
  const pathTestSt = initialState()
  pathTestSt.phase = 'plan'
  pathTestSt.hand = [tile('path', 1, 5)]
  const pathGuide = buildNoThinkingGuide(pathTestSt, await solveTemple(pathTestSt), liveEcon)
  const pStep = pathGuide.consoleSteps.find((s) => s.exits && s.mask === 5)
  assert.ok(pStep || sawPathStepExits, 'Path placement step must expose mask & compass exits metadata')
})

test('P0/P1 regression: rewardWorth returns 0 for non-restricted rooms and valuableFarm respects rules.omen', () => {
  const omenBoosted = createOmenConfig({
    preferredBiome: 'Forest',
    richesOfTheEmpire: true,
    protectedTreasures: true,
    economyWeights: sampleEconomy.economyWeights,
  })

  // Normal T1-T4 bench rooms & dimensionless smithy multiplier MUST NOT receive vault reward scores
  for (const [id, t] of [
    ['corruption', 1],
    ['corruption', 3],
    ['sacrifice', 1],
    ['sacrifice', 3],
    ['alchemy', 1],
    ['alchemy', 4],
    ['thaumaturge', 1],
    ['thaumaturge', 3],
    ['smithy', 1],
    ['smithy', 3],
    ['garrison', 2],
    ['access', 1],
  ]) {
    assert.equal(rewardWorth(tile(id, t), omenBoosted), 0, `${id} T${t} must have rewardWorth === 0`)
  }

  // Restricted vaults and preferred biome continue scoring normally
  assert.ok(rewardWorth(tile('extraction'), omenBoosted) > 0)
  assert.ok(rewardWorth(tile('reward'), omenBoosted) > 0)
  assert.ok(rewardWorth(tile('Forest'), omenBoosted) >= 42)

  // Board with only bench/smithy rooms must have rewardValue === 0 (no double-counting in lastingValue)
  const benchOnlyBoard = makeBoard('E8:path D8:corruption:1 F8:smithy:3 E7:sacrifice:3 D7:alchemy:3')
  assert.equal(rewardValue(benchOnlyBoard, undefined, { cap: 4, fullAtlas: true, omen: omenBoosted }), 0)

  // valuableFarm must compare against rewardWorth({ id: 'reward' }, rules?.omen)
  // Build a board whose farmValue * 0.2 sits strictly between 32 (no omen) and 32 * 1.15 * 1.5 = 55.2 (boosted omen)
  const midBoard = makeBoard(
    'E8:path E7:path E6:path E5:path D8:garrison:3 C8:commander:3 F8:garrison:3 G8:armoury:3 D7:garrison:3 F7:legion:3 D6:garrison:3 F6:armoury:3 D5:alchemy:2 F5:thaumaturge:2',
  )
  const baseRules = { cap: 4, fullAtlas: true }
  const omenHighReward = createOmenConfig({
    richesOfTheEmpire: true,
    protectedTreasures: true,
    economyWeights: { reward: 80 },
  })
  const fvBase = farmValue(midBoard, reachable(midBoard), baseRules)
  assert.ok(fvBase * 0.2 >= rewardWorth({ id: 'reward' }), `expected midBoard farmValue*0.2 (${fvBase * 0.2}) >= 32`)
  assert.ok(
    fvBase * 0.2 < rewardWorth({ id: 'reward' }, omenHighReward),
    `expected midBoard farmValue*0.2 (${fvBase * 0.2}) < ${rewardWorth({ id: 'reward' }, omenHighReward)}`,
  )
  assert.equal(valuableFarm(midBoard, defaultFarm, baseRules), true)
  assert.equal(valuableFarm(midBoard, defaultFarm, { ...baseRules, omen: omenHighReward }), false)
})

test("Xipocado's Console cold-paste, optional vault picks, skip verdicts & JSON round-trip", () => {
  // 1. Cold paste straight from phase='setup' (e.g. player defeated Architect before syncing Omen,
  //    with Doryani dialog occluding bottom tiles and 0 green slots clicked yet)
  const fresh = initialState({
    economyWeights: sampleEconomy.economyWeights,
  })
  assert.equal(fresh.phase, 'setup')

  const coldBoard = {}
  coldBoard[at('E8')] = tile('path', 1, 15)
  coldBoard[at('E7')] = tile('garrison', 2)
  coldBoard[at('E6')] = tile('spymaster', 2)
  coldBoard[at('E5')] = tile('garrison', 3)
  coldBoard[at('E4')] = tile('armoury', 2)

  const coldCapture = {
    board: coldBoard,
    uncertain: [at('D8'), at('F8')], // Doryani dialog covering bottom cells
    rewards: {
      partial: false,
      items: [
        tile('access'),
        tile('gems'),
        tile('tablets'),
        tile('augments'),
        tile('augments'),
        tile('gems'),
      ],
    },
    lit: [], // User screenshotted before clicking a card so 0 green tiles glowed
    inventory: { partial: false, items: ['lock'] },
    width: 1920,
    height: 1080,
  }

  const resCold = applyCaptureResult(fresh, null, coldCapture)
  assert.equal(resCold.applied, true, 'cold paste of Xipocado Console rewards must succeed from setup')
  assert.equal(resCold.openEncounter, true)
  assert.equal(resCold.encounterKind, 'console')
  assert.match(resCold.summary, /0 green slots|glow green/i)
  assert.equal(resCold.state.encounter.coldPaste, true)
  assert.equal(resCold.state.encounter.cards.length, 6)
  assert.deepEqual(resCold.state.inventory, ['lock'])

  // Verdicts with 0 marked green tiles must clearly tell user to mark glowing slots
  const v0 = buildConsoleVerdicts(resCold.state, null, sampleEconomy)
  assert.equal(v0.needsGreenSlots, true)
  assert.equal(v0.mustPlace.length, 0)
  assert.equal(v0.skipCards.length, 6)

  // 2a. If every marked tile is directly exposed without Atziri's Door (E1), solver must warn noSafeSlot!
  const exposedSlots = {
    ...resCold.state,
    rush: true,
    encounter: {
      ...resCold.state.encounter,
      tiles: [at('E3'), at('D4'), at('F4')],
    },
  }
  const epExposed = planEncounter(exposedSlots)
  const vExposed = buildConsoleVerdicts(exposedSlots, epExposed, sampleEconomy)
  assert.equal(vExposed.noSafeSlot, true, 'all-connected slots without E1 must flag noSafeSlot for Royal Access')

  // 2b. Include a safe unexposed slot (E2) alongside side vault slots (D4, F4) -> Royal Access placed + optional vaults surfaced!
  const withSlots = {
    ...resCold.state,
    rush: true,
    encounter: {
      ...resCold.state.encounter,
      tiles: [at('E2'), at('D4'), at('F4')],
    },
  }
  const ep1 = planEncounter(withSlots)
  const v1 = buildConsoleVerdicts(withSlots, ep1, sampleEconomy)
  assert.equal(v1.needsGreenSlots, false)
  assert.equal(v1.noSafeSlot, false)
  assert.ok(v1.mustPlace.some((m) => m.roomId === 'access'), 'Royal Access must be in mustPlace')
  assert.ok(
    v1.optionalChoices.length >= 1,
    'remaining vaults with safe slots must be surfaced in optionalChoices instead of silently dropped',
  )
  // Every single offered card must be accounted for across mustPlace + includedOptional + optionalChoices + skipCards
  const accounted1 =
    v1.mustPlace.length + v1.includedOptional.length + v1.optionalChoices.length + v1.skipCards.length
  assert.equal(accounted1, withSlots.encounter.cards.length, 'every offered card must have an explicit verdict')

  // 3. Player clicks "+ Place" on first optional vault -> moves into includedOptional & persists across JSON round-trip
  const firstOpt = v1.optionalChoices[0]
  const withPick = {
    ...withSlots,
    encounter: {
      ...withSlots.encounter,
      picks: [firstOpt.index],
    },
  }
  const rt = restoreState(JSON.stringify(withPick))
  assert.equal(rt.encounter.coldPaste, true, 'coldPaste must survive JSON restore')
  assert.deepEqual(rt.encounter.picks, [firstOpt.index], 'optional picks must survive JSON restore')

  const ep2 = planEncounter(rt)
  const v2 = buildConsoleVerdicts(rt, ep2, sampleEconomy)
  assert.ok(
    v2.includedOptional.some((m) => m.index === firstOpt.index),
    'picked optional vault must appear in includedOptional',
  )
  const accounted2 =
    v2.mustPlace.length + v2.includedOptional.length + v2.optionalChoices.length + v2.skipCards.length
  assert.equal(accounted2, rt.encounter.cards.length)

  // 4. Applying encounter commits placements cleanly and exits encounter
  const afterApply = applyEncounter(rt, ep2.board)
  assert.equal(afterApply.encounter, null)
  assert.equal(afterApply.consoleUsed, true)
})

test('post-close Console screenshot auto-syncs collapses and solves next turn from any in-run step', () => {
  // Start with a reachable Architect run (run.step === 'architect')
  const boardBefore = makeBoard('E8:path D8:garrison:1 E7:architect')
  const inRunState = {
    ...initialState(),
    phase: 'plan',
    turn: 3,
    board: boardBefore,
    hand: [],
    run: beginRun(boardBefore, { consoleUsed: false, rush: false }),
  }
  assert.equal(inRunState.run.step, 'architect', 'reachable Architect starts run.step at architect')

  // Player skips Architect, leaves & closes Temple in-game -> D8 garrison collapsed, new 6-card hand dealt!
  const postCloseCapture = {
    board: {
      [at('E9')]: tile('path', 1, 15),
      [at('E8')]: tile('path', 1, 15),
      [at('D8')]: null,
      [at('E7')]: tile('architect'),
    },
    hand: {
      partial: false,
      items: [
        tile('garrison'),
        tile('smithy'),
        tile('path', 1, 5),
        tile('armoury'),
        tile('spymaster'),
        tile('alchemy'),
      ],
    },
    inventory: { partial: false, items: ['lock'] },
    uncertain: [],
    hidden: [],
    conflicts: {},
    lit: [],
    width: 1920,
    height: 1080,
  }

  const synced = applyCaptureResult(inRunState, null, postCloseCapture)
  assert.equal(synced.applied, true, 'post-close screenshot must succeed even when run.step was architect')
  assert.equal(synced.autoCompletedRun, true, 'post-close screenshot with board+hand must auto-complete the run')
  assert.equal(synced.state.run, null, 'run state must be cleared immediately so next turn solves')
  assert.equal(synced.state.phase, 'plan')
  assert.equal(synced.state.board[at('D8')], null, 'collapsed room D8 must be synced off the board')
  assert.equal(synced.state.hand.length, 6, 'fresh 6-card dealt hand must be loaded immediately')

  // Immediately solvable for the next turn with zero manual clicks!
  const nextPlan = planTurnSync(synced.state)
  assert.ok(nextPlan && Array.isArray(nextPlan.moves) && nextPlan.moves.length >= 1, 'next turn must solve immediately')
})
