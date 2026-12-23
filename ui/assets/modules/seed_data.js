/* ==========================================================================
   Omen — Seed Data & Static Reference Tables (PoE 2)
   ========================================================================== */
(() => {
  "use strict";
  window.OmenModules = window.OmenModules || {};

  const VENDOR_REGEX = `"movement speed|attack speed|adds.*(phys|light)"`;
  const COOP_ARCHETYPES = {
    minion_witch: {
      label: "Minion Witch (Sceptres/Foci/Wands)",
      desc: "Highlight Rattling Sceptres (all rarities) + Rare Sceptres, Foci & Wands",
      match: (ic, raw) => /sceptre|focus|foci|wand/i.test(ic) || /\+\d+.*minion skills/i.test(raw)
    },
    bow_ranger: {
      label: "Bow Ranger (Bows/Quivers)",
      desc: "Highlight Rare Bows & Quivers",
      match: (ic) => (/\bbows?\b|quiver/i.test(ic) && !/crossbow/i.test(ic))
    },
    caster: {
      label: "Caster (Wands/Staves/Foci)",
      desc: "Highlight Rare Wands, Staves & Foci",
      match: (ic, raw) => (/wand|\bstaff|\bstaves|focus|foci/i.test(ic) && !/quarterstaff|warstaff/i.test(ic)) || /\+\d+.*spell skills|\d+%\s+more\s+spell\s+damage/i.test(raw)
    },
    melee: {
      label: "Melee (Maces/Swords/Staves)",
      desc: "Highlight Rare Maces, Swords, Quarterstaves & Spears",
      match: (ic) => /mace|sword|quarterstaff|warstaff|spear|axe/i.test(ic)
    },
    crossbow_merc: {
      label: "Crossbow Merc (Crossbows)",
      desc: "Highlight Rare Crossbows & Alloy/Intricate bases",
      match: (ic) => /crossbow/i.test(ic)
    }
  };
  function normalizeCoopArchetypeKey(raw) {
    const k = String(raw || "").trim().toLowerCase();
    if (k === "crossbow" || k === "crossbow_merc" || k === "mercenary" || k === "merc") return "crossbow_merc";
    if (COOP_ARCHETYPES[k]) return k;
    return "minion_witch";
  }
  const TOWN_ZONES = [
    "clearfell encampment", "ardura caravan", "ziggurat encampment",
    "kingsmarch", "the hideaway", "hideout", "ziggurat refuge"
  ];
  const GEAR_SLOTS = [
    { key: "Weapon", label: "Weapon 1" }, { key: "Weapon2", label: "Weapon 2" },
    { key: "Helm", label: "Helmet" }, { key: "BodyArmour", label: "Body Armour" },
    { key: "Gloves", label: "Gloves" }, { key: "Boots", label: "Boots" },
    { key: "Amulet", label: "Amulet" }, { key: "Ring1", label: "Ring 1" },
    { key: "Ring2", label: "Ring 2" }, { key: "Ring3", label: "Ring 3" },
    { key: "Belt", label: "Belt" }, { key: "Flask1", label: "Flask 1" },
    { key: "Flask2", label: "Flask 2" }, { key: "Charms", label: "Charm 1" },
    { key: "Charm2", label: "Charm 2" }, { key: "Charm3", label: "Charm 3" },
    { key: "Charm4", label: "Charm 4" }, { key: "Charm5", label: "Charm 5" },
    { key: "Charm6", label: "Charm 6" }
  ];
  const POE2_GEM_OVERRIDES = {
    SkillGemShockburstRounds: "Galvanic Rounds",
    SkillGemGalvanicShards: "Shockburst Shards",
    SkillGemVoltaicMark: "Voltaic Mark",
    SkillGemAttrition: "Attrition",
    SkillGemChargeInfusion: "Charge Regulation",
    SkillGemHeraldOfThunder: "Herald of Thunder",
    SkillGemAscendancyVirtuousBarrier: "Virtuous Barrier",
    SupportGemMartialTempo: "Rapid Attacks I",
    SupportGemMartialTempoTwo: "Rapid Attacks II",
    SupportGemScattershot: "Multishot I",
    SupportGemDoubleBarrel: "Double Barrel I",
    SupportGemDoubleBarrelThree: "Double Barrel III",
    SupportGemPrimalArmament: "Elemental Armament I",
    SupportGemPrimalArmamentTwo: "Elemental Armament II",
    SupportGemPrimalArmamentThree: "Elemental Confluence",
    SupportGemElementalFocus: "Elemental Focus",
    SupportGemElementalPenetration: "Elemental Penetration",
    SupportGemMagnifiedEffect: "Magnified Area I",
    SupportGemMagnifiedEffectTwo: "Magnified Area II",
    SupportGemStripAway: "Potent Exposure",
    SupportGemEternalMark: "Eternal Mark",
    SupportGemReprieve: "Reprieve",
    SupportGemOverpower: "Stun I",
    SupportGemBludgeon: "Knockback",
    SupportGemExecute: "Execute I",
    SupportGemExecuteTwo: "Execute II",
    SupportGemAmmoConservation: "Ammo Conservation I",
    SupportGemAmmoConservationTwo: "Ammo Conservation II",
    SupportGemFreshClip: "Fresh Clip",
    SupportGemFreshClipTwo: "Rapid Clip",
    SupportGemMobility: "Mobility",
    SupportGemFork: "Fork",
    SupportGemStoicism: "Stoicism I",
    SupportGemStoicismTwo: "Stoicism II",
    SupportGemInnervate: "Innervate",
    SupportGemLightningInfusion: "Lightning Attunement",
    SupportGemFireInfusion: "Fire Attunement",
    SupportGemProlongedElectrocution: "Prolonged Electrocution",
    SupportGemMarkOfSiphoning: "Mark of Siphoning I",
    SupportGemMarkOfSiphoningTwo: "Mark of Siphoning II",
    SupportGemPersistence: "Prolonged Duration I",
    SupportGemPersistenceTwo: "Prolonged Duration II",
    SupportGemSecondWind: "Second Wind I",
    SupportGemSecondWindTwo: "Second Wind II",
    SupportGemIngenuity: "Cooldown Recovery I",
    SupportGemIngenuityTwo: "Cooldown Recovery II",
    SupportGemProfusion: "Charge Profusion I",
    SupportGemProfusionTwo: "Charge Profusion II",
    SupportGemWarmBlooded: "Warm Blooded",
    SupportGemPrecision: "Precision I",
    SupportGemPrecisionTwo: "Precision II",
    SupportGemCannibalism: "Cannibalism I",
    SupportGemCannibalismTwo: "Cannibalism II",
    SupportGemBlind: "Surprise Attack",
    SupportGemMaim: "Maim",
    SupportGemTwofold: "Heightened Charges",
    SupportGemCullingStrike: "Culling Strike I",
    SupportGemHerbalismTwo: "Herbalism II",
    SupportGemClarity: "Clarity I",
    SupportGemClarityTwo: "Clarity II",
    SupportGemVitalityTwo: "Vitality II",
    SupportGemCloseCombat: "Close Combat I",
    SupportGemCloseCombatTwo: "Close Combat II",
    SupportGemChainTwo: "Chain II",
    SupportGemPierceTwo: "Pierce II",
    SupportGemPin: "Pin",
    SupportGemInspiration: "Efficiency I",
    SupportGemInspirationTwo: "Efficiency II"
  };

  const ZONE_GPS = [
    { key: "clearfell", name: "Clearfell (Act 1)", goal: "Kill Beira (+10% Cold Res) → exit to Grelwood.", next: "The Grelwood", boss: "Beira (Cold)", counter: "Dodge ice pools; +10% permanent Cold Res." },
    { key: "the grelwood", name: "The Grelwood (Act 1)", goal: "Talk to Una at Tree of Souls → Red Vale & Grim Tangle.", next: "Red Vale / Grim Tangle", boss: "Brambleghast", counter: "Kite melee swings." },
    { key: "the red vale", name: "The Red Vale (Act 1)", goal: "3 Obelisks of Rust → kill Rust King for Runed Spikes.", next: "Grelwood → Cemetery", boss: "The Rust King (Phys/Bleed)", counter: "Strafe spinning blades." },
    { key: "cemetery of the eternals", name: "Cemetery of the Eternals (Act 1)", goal: "Clear Mausoleum & Tomb → return to Lachlann.", next: "Hunting Grounds", boss: "Lachlann (Cold/Phys)", counter: "Sapphire Ring / Thawing Charm helps." },
    { key: "mausoleum of the praetor", name: "Mausoleum of the Praetor (Act 1)", goal: "Kill Draven + Blood Basin for Varric's Reforging Bench.", next: "Tomb of the Consort", boss: "Draven (Phys/Fire)", counter: "Unlocks the Reforging Bench in town." },
    { key: "hunting grounds", name: "Hunting Grounds (Act 1)", goal: "Kill Crowbell (+2 Weapon Set Pts) & enter Freythorn.", next: "Freythorn → Ogham Farmlands", boss: "The Crowbell (Phys)", counter: "Don't skip Freythorn off the edge." },
    { key: "freythorn", name: "Freythorn (Act 1 — Must Do)", goal: "3 Ritual Altars → King in the Mists → consume Gembloom Skull (+30 Spirit).", next: "Ogham Farmlands", boss: "King in the Mists (Chaos/Phys)", counter: "Unlocks +30 permanent Spirit for your first persistent buff." },
    { key: "ogham farmlands", name: "Ogham Farmlands (Act 1)", goal: "Find Una's Lute → return to Una (+2 Weapon Set Pts).", next: "Ogham Village", boss: "Vargir", counter: "Check town vendors on level-up for weapon & boot upgrades." },
    { key: "ogham village", name: "Ogham Village (Act 1)", goal: "Renly's Smithing Tools (Salvage Bench) → kill Executioner.", next: "Manor Ramparts", boss: "The Executioner (Fire/Phys)", counter: "Roll through vertical slam; Ruby Ring helps." },
    { key: "ogham manor", name: "Ogham Manor (Act 1 Finale)", goal: "Floor 1: Candlemass (+20 Life) → Count Geonor.", next: "Act 2: Vastiri Outskirts", boss: "Count Geonor (Heavy Cold)", counter: "Equip Sapphire Ring + Thawing Charm; stay in fog circle." },
    { key: "vastiri outskirts", name: "Vastiri Outskirts (Act 2)", goal: "Kill Rathbreaker on cliff edge → Ardura Caravan.", next: "Ardura Caravan", boss: "Rathbreaker (Phys)", counter: "Stay off the cliff spear edge." },
    { key: "traitor's passage", name: "Traitor's Passage (Act 2)", goal: "Kill Balbala → drops Barya for 1st Ascendancy (Trial of the Sekhemas).", next: "Halani Gates", boss: "Balbala (Poison/Chaos)", counter: "Run Trial of the Sekhemas at Lvl 22–26 for your 1st Ascendancy (2/8 pts)." },
    { key: "keth", name: "Keth (Act 2)", goal: "Kill Kabala (+2 Pts) & loot Kabala Clan Relic.", next: "Valley of the Titans", boss: "Kabala (Chaos/Poison)", counter: "Clear packs for the Clan Relic drop." },
    { key: "valley of the titans", name: "Valley of the Titans (Act 2)", goal: "Place BOTH Clan Relics in Altar (+1 Charm Slot).", next: "Titan Grotto", boss: "Zalmarath (Fire/Phys)", counter: "Pick Kabala (+30% Charm Charges) or Sun (+15% Mana Rec from Flasks)." },
    { key: "deshar", name: "Deshar (Act 2)", goal: "Loot Final Letter at tower base → Shambrin (+2 Pts).", next: "Spires of Deshar", boss: "Watchful Twins", counter: "Check outer tower bases." },
    { key: "spires of deshar", name: "The Spires of Deshar (Act 2)", goal: "Sisters of Garukhan Shrine (+10% Lightning Res) → Tor Gul.", next: "The Dreadnought", boss: "Tor Gul (Fire/Phys)", counter: "Grab +10% Light Res before Jamanra." },
    { key: "dreadnought", name: "The Dreadnought (Act 2 Finale)", goal: "Defeat Jamanra, the Abomination.", next: "Act 3: Sandswept Marsh", boss: "Jamanra (Heavy Lightning)", counter: "Equip Topaz Ring; hide behind Asala's shield in sandstorm." },
    { key: "sandswept marsh", name: "Sandswept Marsh (Act 3)", goal: "Hanging Tree → guaranteed Lesser Jeweller's Orb (4-Link your main skill).", next: "Ziggurat → Jungle Ruins", boss: "Rootdredge (Phys/Poison)", counter: "Upgrade your main damage skill to a 4-Link right away." },
    { key: "jungle ruins", name: "Jungle Ruins (Act 3)", goal: "Kill Mighty Silverfist (+2 Pts).", next: "Venom Crypts / Barrens", boss: "Silverfist (Heavy Phys)", counter: "Roll sideways on pillar slam." },
    { key: "venom crypts", name: "The Venom Crypts (Act 3)", goal: "Corpse-snake Venom → Servi (permanent Venom Draught).", next: "Infested Barrens", boss: "Poison packs", counter: "Pick Stun Threshold, Mana Regen, or All Attributes." },
    { key: "chimeral wetlands", name: "Chimeral Wetlands (Act 3)", goal: "Kill Xyclucian → Chimeral Ultimatum (2nd Ascendancy, 4/8 pts).", next: "Jiquani's Machinarium", boss: "Xyclucian (Tri-Ele)", counter: "Run Trial of Chaos for Ascendancy points 3 & 4." },
    { key: "jiquani's machinarium", name: "Jiquani's Machinarium (Act 3)", goal: "Soul Cores + kill Blackjaw (+10% Fire Res).", next: "Jiquani's Sanctum", boss: "Blackjaw (Heavy Fire)", counter: "Ruby Ring; roll behind triple flame cleave." },
    { key: "azak bog", name: "The Azak Bog (Act 3 — Must Do)", goal: "Kill Ignagduk → consume Gemrot Skull (+30 Spirit = 60 total).", next: "Matlan Waterways", boss: "Ignagduk (Heavy Fire)", counter: "Unlocks +30 permanent Spirit (60 total) for a 2nd Spirit buff or Meta gem." },
    { key: "utzaal", name: "Utzaal (Act 3)", goal: "Defeat Viper Napuatzi → Aggorat.", next: "Aggorat", boss: "Viper Napuatzi (Heavy Chaos)", counter: "Amethyst Ring/Charm + Move Speed for spear wall." },
    { key: "aggorat", name: "Aggorat (Act 3)", goal: "Sacrificial Heart → Blood Sacrifice Altar (+2 Pts).", next: "The Black Chambers", boss: "Vaal Goliaths", counter: "Do Blood Sacrifice before finishing Act 3." },
    { key: "black chambers", name: "The Black Chambers (Act 3 Finale)", goal: "Defeat Doryani → Act 4 Kingsmarch.", next: "Act 4: Kingsmarch", boss: "Doryani (Fire/Light/Phys)", counter: "Cap Fire/Lightning Res; dodge rotating laser beams." },
    { key: "singing caverns", name: "Singing Caverns (Act 4)", goal: "Ange's Hostile Takeover → Diamora → free Shoreline Hideout.", next: "Isle of Kin", boss: "Diamora (Cold/Phys)", counter: "Unlocks account-wide Hideout." },
    { key: "isle of kin", name: "Isle of Kin (Act 4)", goal: "Blind Beast (+10% Light Res) + 2nd Lesser Jeweller's + Blank Greater Rune.", next: "Whakapanu Island", boss: "Blind Beast (Phys/Light)", counter: "Upgrade a 2nd skill to 4-Link + socket a Greater Rune." },
    { key: "eye of hinekora", name: "Eye of Hinekora (Act 4)", goal: "Navali's Rest (+5% Max Mana) → Halls of the Dead.", next: "Halls of the Dead", boss: "Trial Guardians", counter: "Click the first Navali before leaving." },
    { key: "halls of the dead", name: "Halls of the Dead (Act 4)", goal: "3 Ancestral Tattoos + Yama The White (+2 Pts).", next: "Journey's End", boss: "Yama (Cold/Phys)", counter: "Tattoos can be respecced anytime." },
    { key: "the cisterns", name: "The Cisterns (Act 5)", goal: "Waterwheel Roach Nests → Mysterious Vial (+5% Max Life).", next: "Undercroft", boss: "Swarm Rares", counter: "Push all 3 Ele Res to 75%." },
    { key: "undercroft", name: "Undercroft (Act 5)", goal: "Talk to Rafe in Makeshift Prison (unlocks Blighted Crypt & Den).", next: "Plaza of Patrons", boss: "Lumerius later", counter: "Don't miss Rafe (+40 Spirit lead)." },
    { key: "blighted crypt", name: "Blighted Crypt (Act 5 — Must Do)", goal: "Heart of the Blight → Gemcrust Skull (+40 Spirit = 100 total).", next: "Den of Pleasure", boss: "Blighted Revulsion (Chaos)", counter: "Completes +100 permanent campaign Spirit (enough for 100-Sp Meta/Archmage or multiple buffs)." },
    { key: "oriana's dream", name: "Oriana's Dream (Act 6)", goal: "Kill Oriana → wait ~30s for +2 Skill Book drop.", next: "Nexus of Nightmare", boss: "Oriana (Ele/Phys)", counter: "Don't portal out early." },
    { key: "nexus of nightmare", name: "Nexus of Nightmare (Act 6 Finale)", goal: "Defeat The Beast → +2 Skill Book (24/24) → Endgame Atlas.", next: "Ziggurat Refuge", boss: "The Beast (All Elements)", counter: "Cap 75% Fire/Cold/Lightning Res before entering Maps." }
  ];

  const DEFAULT_STAGES = [
    { min: 1, max: 13, act: "Act 1 · Opener (Lvl 1–13)", loop: "Start via the RIGHT MercStart Projectile Wing (Remorseless!). Freeze packs with Permafrost Bolts, shatter bosses with Fragmentation Rounds + Frost Bomb until Rapid Shot unlocks at Level 14." },
    { min: 14, max: 30, act: "Act 1–2 · Minigun Online (Lvl 14–30)", loop: "Hold Rapid Shot for full-auto clear (no overheat in 1.0!). At Lvl 22 add Voltaic Mark (W) + Galvanic Rounds (Q, Electrocute + Innervate) for +30% Extra Lightning boss burst! Ascend Gemling (Gem Studded) in Act 2 Sekhemas." },
    { min: 31, max: 45, act: "Act 3 · 5L Rapid Shot Bossing (Lvl 31–45)", loop: "Clear & boss with 5L Rapid Shot: Voltaic Mark (W) → Galvanic Rounds (Q: Shock+Electrocute) → Emergency Reload (R at Lvl 41) → Rapid Shot! Keep using Rapid Shot on bosses until Shockburst Shards is 5L + 20%Q + WS2." },
    { min: 46, max: 64, act: "Act 4–6 · Human Rhoa Push (Lvl 46–64)", loop: "At 100 Campaign Spirit run Herald (30) + Wind Dancer (30) + Clarity II (20) + Cannibalism I (15) = 95/100 Sp! Stay on 5L Rapid Shot for bosses until Shockburst is 5L + 20%Q + WS2. Switch to 120-Sp Overdrive ONLY once gear gives 120+ Spirit!" },
    { min: 65, max: 100, act: "Endgame · Human Rhoa Atlas (Lvl 65+)", loop: "Swap to point-blank 5L+ 20%Q Shockburst Shards (WS2) on bosses! Lock exact 10R=10G=10B triple-tie (Gem Studded + Main-Tree Gem Enthusiast), Deflection Rating gear, Intricate Crossbow + of Unencumbrance, Belmund's Bandolier & Grace of the Ancestors (+10% AS) anoint!" }
  ];

  const ACTS = [
    { act: "Act 1", items: [
      { id: "a1_beira", zone: "Clearfell", matchZones: ["clearfell"], task: "Kill Beira of the Rotten Pack", reward: "+10% Cold Resistance" },
      { id: "a1_renly", zone: "Ogham Village", matchZones: ["ogham village"], task: "Return Smithing Tools to Renly", reward: "Unlock Salvage Bench" },
      { id: "a1_varric", zone: "Mausoleum → Blood Basin", matchZones: ["mausoleum of the praetor", "blood basin"], task: "Bring Hammer to Varric", reward: "Unlock Reforging Bench" },
      { id: "a1_crowbell", zone: "Hunting Grounds", matchZones: ["hunting grounds"], task: "Kill The Crowbell", reward: "+2 Weapon Set Points" },
      { id: "a1_freythorn", zone: "Freythorn", matchZones: ["freythorn"], task: "Kill King in the Mists → consume Skull", reward: "+30 Permanent Spirit" },
      { id: "a1_lute", zone: "Ogham Farmlands", matchZones: ["ogham farmlands"], task: "Return Una's Lute", reward: "+2 Weapon Set Points" },
      { id: "a1_candle", zone: "Ogham Manor", matchZones: ["ogham manor"], task: "Kill Candlemass → consume Essence", reward: "+20 Permanent Max Life" }
    ]},
    { act: "Act 2", items: [
      { id: "a2_kabala", zone: "Keth", matchZones: ["keth"], task: "Kill Kabala → read Book", reward: "+2 Weapon Set Points" },
      { id: "a2_relics", zone: "Valley of the Titans", matchZones: ["valley of the titans"], task: "Place BOTH Clan Relics in Altar", reward: "+1 Charm Slot + Buff" },
      { id: "a2_asc1", zone: "Trial of the Sekhemas", matchZones: ["trial of the sekhemas"], task: "Balbala's Barya → 1st Ascendancy", reward: "1st Ascendancy (2/8)" },
      { id: "a2_letter", zone: "Deshar", matchZones: ["deshar"], task: "Final Letter → Shambrin", reward: "+2 Weapon Set Points" },
      { id: "a2_spires", zone: "Spires of Deshar", matchZones: ["spires of deshar"], task: "Sisters of Garukhan Shrine", reward: "+10% Lightning Resistance" }
    ]},
    { act: "Act 3", items: [
      { id: "a3_jeweller", zone: "Sandswept Marsh", matchZones: ["sandswept marsh"], task: "Loot The Hanging Tree", reward: "Guaranteed Lesser Jeweller's (4-Link)" },
      { id: "a3_silverfist", zone: "Jungle Ruins", matchZones: ["jungle ruins"], task: "Kill Mighty Silverfist", reward: "+2 Weapon Set Points" },
      { id: "a3_venom", zone: "Venom Crypts", matchZones: ["venom crypts"], task: "Corpse-snake Venom → Servi", reward: "Permanent Venom Draught" },
      { id: "a3_blackjaw", zone: "Jiquani's Machinarium", matchZones: ["jiquani's machinarium"], task: "Kill Blackjaw → Flame Core", reward: "+10% Fire Resistance" },
      { id: "a3_asc2", zone: "Temple of Chaos", matchZones: ["temple of chaos", "chimeral wetlands"], task: "4-Round Chimeral Ultimatum", reward: "2nd Ascendancy (4/8)" },
      { id: "a3_ignagduk", zone: "Azak Bog", matchZones: ["azak bog"], task: "Kill Ignagduk → Gemrot Skull", reward: "+30 Permanent Spirit (60 Total)" },
      { id: "a3_heart", zone: "Aggorat", matchZones: ["aggorat"], task: "Sacrificial Heart → Blood Altar", reward: "+2 Weapon Set Points" }
    ]},
    { act: "Act 4", items: [
      { id: "a4_hideout", zone: "Singing Caverns", matchZones: ["singing caverns"], task: "Hostile Takeover (Ange)", reward: "Free Shoreline Hideout" },
      { id: "a4_kin", zone: "Isle of Kin", matchZones: ["isle of kin"], task: "Blind Beast + Greater Rune of Alacrity", reward: "+10% Lightning Res + Greater Rune" },
      { id: "a4_shark", zone: "Whakapanu Island", matchZones: ["whakapanu island"], task: "Shark Fin → Kaimana", reward: "Permanent Karui Lesson" },
      { id: "a4_prison", zone: "Abandoned Prison", matchZones: ["abandoned prison"], task: "Goddess of Justice statue", reward: "+30% Flask Recovery" },
      { id: "a4_navali", zone: "Eye of Hinekora", matchZones: ["eye of hinekora"], task: "Pay respects at Navali's Rest", reward: "+5% Permanent Max Mana" },
      { id: "a4_tattoos", zone: "Halls of the Dead", matchZones: ["halls of the dead"], task: "3 Ancestral Tests + Yama", reward: "3× Tattoos + 2 Weapon Set Pts" },
      { id: "a4_omni", zone: "Journey's End", matchZones: ["journey's end", "kedge bay"], task: "Kill Omniphobia → Tujen", reward: "+2 Weapon Set Points" }
    ]},
    { act: "Act 5", items: [
      { id: "a5_vial", zone: "The Cisterns", matchZones: ["cisterns"], task: "Waterwheel → Mysterious Vial", reward: "+5% Permanent Max Life" },
      { id: "a5_rafe", zone: "Undercroft", matchZones: ["undercroft"], task: "Talk to Rafe in Makeshift Prison", reward: "Unlocks Blighted Crypt & Den" },
      { id: "a5_thrax", zone: "Grand Arena", matchZones: ["grand arena"], task: "Kill Thrax → Book", reward: "+2 Weapon Set Points" },
      { id: "a5_skull", zone: "Blighted Crypt", matchZones: ["blighted crypt"], task: "Heart of the Blight → Gemcrust Skull", reward: "+40 Permanent Spirit (100 Total)" },
      { id: "a5_armando", zone: "Den of Pleasure", matchZones: ["den of pleasure"], task: "Kill Armando → Book", reward: "+2 Weapon Set Points" }
    ]},
    { act: "Act 6", items: [
      { id: "a6_oriana", zone: "Oriana's Dream", matchZones: ["oriana's dream"], task: "Kill Oriana (wait 30s for Book)", reward: "+2 Weapon Set Points" },
      { id: "a6_beast", zone: "Nexus of Nightmare", matchZones: ["nexus of nightmare"], task: "Kill The Beast → Final Book", reward: "+2 Weapon Set Points (24/24)" },
      { id: "a6_asc3", zone: "Endgame 3-Floor Sekhemas", matchZones: [], task: "Lvl 60–74 Djinn Barya", reward: "3rd Ascendancy (6/8)" },
      { id: "a6_asc4", zone: "Endgame 4-Floor Sekhemas", matchZones: [], task: "Lvl 75+ Djinn Barya", reward: "4th Ascendancy (8/8)" }
    ]}
  ];

  const NEUTRAL_WAYSTONE_FALLBACK_REGEX = `!"less rec|elemental weak|penetrat|temporal cha"`;

  const DEFAULT_MAIN_TREE_STEPS = [
    { idx: 1, start: 1, end: 5, dir: "→ Go right-down", title: "MercStart Projectile Wing & Remorseless", lvl: "Lvl 1+", hasAttr: false,
      benefit: "+51% Projectile Damage, +30% Stun Buildup & +5 Str/Dex right from Level 1!",
      hint: "Take the RIGHT Projectile exit from Mercenary Start through Remorseless (NEVER the empty left defence exit!)." },
    { idx: 2, start: 6, end: 13, dir: "↓ Center spine", title: "Specialised Shots & Ricochet", lvl: "Lvl 1+", hasAttr: true,
      benefit: "+20% Crossbow Dmg, +15% Bolt Speed, +15% Proj Dmg & terrain Chain",
      hint: "Step down from Remorseless onto the center spine into Specialised Shots and Ricochet. Put your first 7 Attribute nodes into +5 Strength!" },
    { idx: 3, start: 14, end: 21, dir: "↓↙ Speed & Defence", title: "Adrenaline Rush & Backup Plan", lvl: "Lvl 1+", hasAttr: true,
      benefit: "+8% Attack Speed & +4% Move Speed on Kill + 20% Arm/Eva (+40% reactive)",
      hint: "Drop down into Adrenaline Rush for clear speed, then branch left into Backup Plan for campaign tankiness." },
    { idx: 4, start: 22, end: 28, dir: "↘ High-Value Projectile", title: "Careful Aim (Blazing Arms Dropped!)", lvl: "Lvl 15+", hasAttr: true,
      benefit: "+50% wheel Projectile Damage & 100% Boss Hit Chance — reaches Human Rhoa 3 pts earlier!",
      hint: "Skip Blazing Arms (weak Fire/Flammability filler) and head straight into the Careful Aim projectile wheel. Put remaining Attribute nodes into +5 Dexterity (and keep >=50 Int for 10B support capacity!)." },
    { idx: 5, start: 29, end: 34, dir: "→ Lower-right Reload", title: "Rapid Reload", lvl: "Lvl 15+", hasAttr: true,
      benefit: "+70% total Crossbow Reload Speed on wheel",
      hint: "Head right below Adrenaline Rush along the lower highway into Rapid Reload." },
    { idx: 6, start: 35, end: 45, dir: "↓ Bottom Crossbow", title: "Reusable Ammo & Full Salvo", lvl: "Lvl 15+", hasAttr: true,
      benefit: "30% free bolts + Full Salvo (+25% Crossbow Dmg per ammo type fired!)",
      hint: "Follow the bottom highway into Reusable Ammunition, then loop up into Full Salvo (+50–75% Dmg!)." },
    { idx: 7, start: 46, end: 48, dir: "↘ Jewel & Instant Reload", title: "Jewel Socket #1 & Efficient Loading", lvl: "Lvl 15+", hasAttr: false,
      benefit: "Jewel Socket #1 + 30% chance for INSTANT reload",
      hint: "Open Jewel Socket #1 (Attack/Reload Speed or 2% Mana on Kill Emerald!) and finish Efficient Loading." },
    { idx: 8, start: 49, end: 58, dir: "↗ Human Rhoa Core", title: "Blur, Catlike Agility, 2× AS & Afterimage", lvl: "Lvl 35–51", hasAttr: true,
      benefit: "+6% AS, +4% MS, -8% firing move penalty & +60% Eva on Hit (+47% eHP!)",
      hint: "Bridge up-right from Remorseless into Blur & Catlike Agility, grab BOTH 1-pt +3% Attack Speed nodes by MercStart, and finish Afterimage!" },
    { idx: 9, start: 59, end: 72, dir: "→ Far-right Ranger", title: "Freedom of Movement, Escape Velocity, Vile Wounds & Honed Instincts", lvl: "Lvl 52+", hasAttr: true,
      benefit: "-5% firing penalty, +3% MS, +50% Eva, +33% Ailment Hit Dmg & Honed Instincts (+6.3% DPS, +6% AS!)",
      hint: "Continue right through Ranger for Freedom of Movement, Escape Velocity, Vile Wounds, and immediately take the 2-pt Honed Instincts cluster (+3.16% DPS/pt & unlocks 2-pt Clean Shot shortcut!)." },
    { idx: 10, start: 73, end: 80, dir: "↗↘ #1 & #2 PoB2 Spikes", title: "Precision Salvo & Deflection + Brinerot Ferocity", lvl: "Lvl 58+", hasAttr: false,
      benefit: "+16% Attack Speed (+15.1% DPS!), +24% Evasion as Deflection Rating (+17.5% eHP!) & +8% Light Res!",
      hint: "Grab Precision Salvo (+10.8% DPS, promoted early to Lv 58!), then bridge right off Rapid Reload through 3× Deflection + Brinerot Ferocity (PoB2 #1 power node — replaces attributes60!)." },
    { idx: 11, start: 81, end: 95, dir: "↙↘ Overdrive & Ele Pen", title: "Combat Prowess & Forces of Nature", lvl: "Lvl 58+", hasAttr: true,
      benefit: "+12% Skill Speed on Frenzy consume (120+ Spirit) + 15% Elemental Penetration vs Act 6 / Map Bosses!",
      hint: "Take the lower-left bridge into Combat Prowess once at 120+ Spirit (ALSO unlocks WS1 Mass Hysteria!), and finish Forces of Nature past the Deflection bridge." },
    { idx: 12, start: 96, end: 103, dir: "↓↘ Triple-Tie & Moving Acc", title: "Gem Enthusiast (Main Tree!) & Unexpected Finesse", lvl: "Lvl 65+", hasAttr: false,
      benefit: "+5% Move Speed, +5% Max Life & +5% Max Mana on BOTH sets (10R=10G=10B!) + +20% Moving Atk Dmg/Acc",
      hint: "Move Gem Enthusiast onto Main Tree for 100% uptime on both sets (Crystallised Immunities dropped because it conflicts with Gem Studded ties!) and finish Unexpected Finesse (cancels Spray and Pray!)." }
  ];

  const DEFAULT_ASC_TREE_STEPS = [
    { idx: 1, start: 1, end: 2, dir: "→ Act 2 Trial", title: "Gem Studded (Triple-Tie 10R=10G=10B!)", lvl: "Lvl 22–26", hasAttr: false,
      benefit: "Early: Green highest (-40% Move Penalty). Endgame 10R=10G=10B Triple-Tie activates ALL 3: Crit-Damage Immunity [R] + 40% LESS Move Penalty [G] + 30% LESS Skill Cost [B]!",
      hint: "Beat Trial of the Sekhemas, pick Gemling Legionnaire, and go right. Gem Studded uses == max so an exact 3-way tie turns ON every bonus!" },
    { idx: 2, start: 3, end: 4, dir: "↗ Act 3 Trial", title: "Integrated Efficiency", lvl: "Lvl 38+", hasAttr: false,
      benefit: "+6% Skill Speed (APS & Reload!) per Green support, +20% inc Dmg per Red support",
      hint: "Beat 4-round Temple of Chaos and continue up-right." },
    { idx: 3, start: 5, end: 6, dir: "← 3rd Trial", title: "Essence of Virtue", lvl: "Lvl 55+", hasAttr: false,
      benefit: "Run Virtuous Barrier BARE (0 Spirit) for Life/Eva/Arm Motes (do NOT put Clarity/Vitality in it!)",
      hint: "Beat 3-Floor Sekhemas and take the left branch (required graph prerequisite for Trial 4!)." },
    { idx: 4, start: 7, end: 8, dir: "↖ 4th Trial", title: "Advanced Thaumaturgy", lvl: "Lvl 70+", hasAttr: false,
      benefit: "20%Q Rapid Shot gains +20–26% MORE AS, 20%Q Galvanic +30–39% Shock Mag, 20%Q Emergency Reload +10–13% MORE, 20%Q Voltaic Mark +10–13% Extra Light!",
      hint: "Beat 4-Floor Sekhemas once your main gems are 20% Quality (temporarily pick Implanted Gems -> Motoric Implants +2 Dex Skills before 20%Q)." }
  ];

  const DEFAULT_LEVEL_UPGRADE_ROADMAP = [
    {
      minLvl: 14, maxLvl: 19, label: "Lvl 14", title: "Minigun Online (Tier 5 Uncut Gems · 30 Spirit)",
      items: [
        { id: "up_14_rapid", kind: "skill", head: "Cut Rapid Shot (Tier 5 · RMB · Set I)", note: "Link: Rapid Attacks I (T1 G) + Elemental Armament I (T1 R) + Ammo Conservation I (T2 G, swap to Fresh Clip at Lvl 20!). NEVER use Streamlined Rounds (-50% LESS Dmg) or Momentum (0% on non-channel Rapid Shot)!" },
        { id: "up_14_galv", kind: "skill", head: "Cut Galvanic Rounds (Tier 5 · Q · Set II)", note: "Link: Innervate (T1 G — +25% Added Lightning buff for 5s on Shock!). Retire Permafrost/Frag/Frost Bomb." },
        { id: "up_14_hot", kind: "spirit", head: "Turn ON Herald of Thunder (30/30 Spirit — Act 1 Freythorn)", note: "Link: Lightning Attunement (T1 G · 0 Spirit!). Add Clarity I (+10 Sp) only once gear gives +10 Spirit." }
      ]
    },
    {
      minLvl: 20, maxLvl: 30, label: "Lvl 20–22", title: "Voltaic Mark Burst + 1st Ascendancy (30 Spirit)",
      items: [
        { id: "up_20_fc", kind: "support", head: "Rapid Shot: Swap Ammo Conservation I → Fresh Clip (T2 R · 0% Mana)", note: "Covers your full 100-bolt clip for 8s after reloading! Never pair Ammo Conservation + Fresh Clip together (-7% DPS anti-synergy)." },
        { id: "up_22_vm", kind: "skill", head: "Cut Voltaic Mark (Tier 7 · W/T) + Electrocute (T2 G on Galvanic)", note: "Link Voltaic Mark: Mark of Siphoning I (T1 B · +8% Phys Mana Leech!) + Prolonged Duration I (T1 R). Boss Electrocute grants +30% Gain as Extra Lightning for 10s (+35% MORE Boss DPS)!" },
        { id: "up_22_asc1", kind: "asc", head: "Trial of the Sekhemas → Gemling: Gem Studded (2/8)", note: "Keep Green supports highest for 40% LESS firing Move Penalty!" }
      ]
    },
    {
      minLvl: 31, maxLvl: 34, label: "Lvl 31", title: "5L Rapid Shot Bossing + Wind Dancer (60/60 Spirit!)",
      items: [
        { id: "up_31_shockburst", kind: "skill", head: "Cut Shockburst Shards (Tier 9 · E · Level in background + 20%Q FIRST!)", note: "Keep using 5L Rapid Shot on bosses (Voltaic Mark → Galvanic → Emergency Reload → Rapid Shot) until Shockburst Shards is 5L + 20%Q + WS2! NEVER put Fresh Clip on 1-bolt Shockburst." },
        { id: "up_31_wind", kind: "spirit", head: "Turn ON Wind Dancer (30 Sp → 60/60 Spirit via Act 3 Azak Bog!)", note: "Link Pin (T1 G · 0 Sp). Only add Surprise Attack (110% mult = +3 Sp!) once you have ≥3 Spirit headroom — socketing it at 0 headroom disables Wind Dancer!" },
        { id: "up_31_4link", kind: "gear", head: "Act 3 Sandswept Marsh: Free Lesser Jeweller's (4-Link)", note: "4-Link #1 Rapid Shot (carries bosses through Lv 64!), #2 Shockburst Shards. Hunt Alloy Crossbow (-10–15% firing penalty!) & lock it to Sets I & II." }
      ]
    },
    {
      minLvl: 35, maxLvl: 44, label: "Lvl 35–41", title: "2nd Ascendancy + Emergency Reload + Mana Sustain",
      items: [
        { id: "up_35_sustain", kind: "support", head: "Only add Clarity I (+10 Sp) / Cannibalism I (+15 Sp) when Spirit headroom allows!", note: "Upgrade Voltaic Mark → Prolonged Duration II (T3 R). 5-Link Rapid Shot FIRST (Greater Jeweller's → Mobility T3 G, or swap Ele Armament → Efficiency I/II if burning mana faster than boss recovery)." },
        { id: "up_38_asc2", kind: "asc", head: "Act 3 Temple of Chaos → Integrated Efficiency (4/8)", note: "+6% Skill Speed (APS & Reload!) per Green support + 20% inc Dmg per Red support!" },
        { id: "up_41_reload", kind: "skill", head: "Cut Emergency Reload (Tier 11 · R) + Cooldown Recovery I (T3 G · 0 Sp)", note: "Lv 31–64 Boss loop: Voltaic Mark (W) → Galvanic (Q) → Emergency Reload (R) → 5L Rapid Shot! (Switch to Shockburst on bosses once 5L + 20%Q + WS2. Second Wind is illegal on Instant skills.)" }
      ]
    },
    {
      minLvl: 45, maxLvl: 54, label: "Lvl 45–51", title: "Act 4–5 Human Rhoa Power Spike (95–100 Spirit)",
      items: [
        { id: "up_45_t4", kind: "support", head: "Upgrade Rapid Shot → Rapid Attacks II (T4 G) · Galvanic → Lightning Exposure (T4 G)", note: "Boss Mana Sustain: On Pure-Ele Crossbows (where Phys Mana Leech is tiny!), combine 95/100 Spirit (Herald + Wind Dancer + Clarity II + Cannibalism I) + Efficiency I/II (-30/-40% Cost) + work toward 10R=10G=10B Gem Studded triple-tie (Crit Immunity + -30% Skill Cost!)." },
        { id: "up_45_anoint", kind: "gear", head: "Budget 1.0 Anoint: All Natural (Fear + Fear + Greed) & Chase Belt: Belmund's Bandolier", note: "All Natural gives +5.7% DPS & +4.7% eHP (+5% All Ele Res + 30% Ele Dmg — zero -5% AS penalty!). Hunt Deflection Rating on Gloves/Boots/Helm (+9.8% eHP/slot) and ilvl 55+ Crossbow suffix 'of Unencumbrance'." }
      ]
    },
    {
      minLvl: 55, maxLvl: 64, label: "Lvl 55–58", title: "3rd Ascendancy + 120–126 Spirit Overdrive!",
      items: [
        { id: "up_55_asc3", kind: "asc", head: "3-Floor Sekhemas → Essence of Virtue (6/8) — Run Virtuous Barrier BARE (0 Spirit)!", note: "Do NOT socket Clarity/Vitality in Virtuous Barrier (they still cost Spirit!). Lock 10R=10G=10B supports across all skills (Rapid 2R/3G, Shockburst 2R/3G, Galvanic 3G/2B, Voltaic Mark 2R/3B, Reload 1R/1G/1B, Herald 2R/3B, Wind Dancer 1R/1B) for Crit-Damage Immunity, -40% Move Penalty & -30% Skill Cost!" },
        { id: "up_58_charge", kind: "spirit", head: "100-Sp Sustain (95/100) → At 120+ Spirit Turn ON Combat Frenzy (30) + Charge Regulation (30 bare)!", note: "Stay on Herald + Wind Dancer + Clarity II (+20) + Cannibalism I (+15) = 95/100 until gear reaches 120+ Spirit! At 120+ Spirit, turn ON Combat Frenzy + Charge Regulation together (swap Clarity II/Cannibalism I -> 0-Sp Elemental Penetration/Execute II on Herald to keep 10R=10G=10B!)." }
      ]
    },
    {
      minLvl: 65, maxLvl: 100, label: "Lvl 65+", title: "Endgame Human Rhoa BIS, Trial 4 & Grace of the Ancestors",
      items: [
        { id: "up_65_t5", kind: "support", head: "Endgame T5 Upgrades: Shockburst → Close Combat II (T5 G) + Elemental Confluence (T5 R) + Double Barrel III (T5 R · +33% Boss DPS!)", note: "Also Potent Exposure (B) on Galvanic, Eternal Mark + Efficiency II + Reprieve on Voltaic Mark, Efficiency II + Reprieve on Emergency Reload, Ele Armament II + Ele Focus + Magnified Area II on Herald, Stun I + Magnified Area II on Wind Dancer -> exact 10R=10G=10B for Gem Studded + Main-Tree Gem Enthusiast!" },,
        { id: "up_70_end", kind: "gear", head: "20%Q Rapid Shot + 4th Trial (Advanced Thaumaturgy) + Intricate Crossbow + Deflection Gear + Grace of the Ancestors Anoint", note: "Grace of the Ancestors (Melancholy+Envy+Fear = +10.8% DPS, +10% AS — drops -5% AS Crushing Verdict trap! Boss Alt: Marked for Sickness). Stack Deflection Rating on Helm/Gloves/Boots (+9.8% eHP/slot), Idol of Sirrius in GLOVES (+8% AS), Alacrity in WEAPON, Stag Idol in HELMET!" }
      ]
    }
  ];

  window.OmenModules.seedData = {
    VENDOR_REGEX,
    COOP_ARCHETYPES,
    normalizeCoopArchetypeKey,
    TOWN_ZONES,
    GEAR_SLOTS,
    POE2_GEM_OVERRIDES,
    ZONE_GPS,
    DEFAULT_STAGES,
    ACTS,
    NEUTRAL_WAYSTONE_FALLBACK_REGEX,
    DEFAULT_MAIN_TREE_STEPS,
    DEFAULT_ASC_TREE_STEPS,
    DEFAULT_LEVEL_UPGRADE_ROADMAP
  };
})();
