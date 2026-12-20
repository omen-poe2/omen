/* ==========================================================================
   ARC Overdrive — PoE 2 Companion Frontend (Modular ES5/ES6, Zero Dependencies)
   ========================================================================== */
(() => {
  "use strict";

  const VENDOR_REGEX = `"movement speed|attack speed|adds.*(phys|light)|projectile skills"`;
  const TOWN_ZONES = [
    "clearfell encampment", "ardura caravan", "ziggurat encampment",
    "kingsmarch", "the hideaway", "hideout", "ziggurat refuge"
  ];
  const GEAR_SLOTS = [
    { key: "Weapon", label: "Crossbow" }, { key: "Helm", label: "Helmet" },
    { key: "BodyArmour", label: "Body Armour" }, { key: "Gloves", label: "Gloves" },
    { key: "Boots", label: "Boots" }, { key: "Amulet", label: "Amulet" },
    { key: "Ring1", label: "Ring 1" }, { key: "Ring2", label: "Ring 2" },
    { key: "Belt", label: "Belt" }, { key: "Charms", label: "Charms" }
  ];
  const POE2_GEM_OVERRIDES = {
    SkillGemShockburstRounds: "Galvanic Rounds (Shock Clear)",
    SkillGemGalvanicShards: "Shockburst Shards (Boss Melt)",
    SkillGemChargeInfusion: "Charge Regulation",
    SupportGemMartialTempo: "Rapid Attacks I",
    SupportGemMartialTempoTwo: "Rapid Attacks II"
  };

  const ZONE_GPS = [
    { key: "clearfell", name: "Clearfell (Act 1)", goal: "Kill Beira (+10% Cold Res) → exit to Grelwood.", next: "The Grelwood", boss: "Beira (Cold)", counter: "Dodge ice pools; +10% permanent Cold Res." },
    { key: "the grelwood", name: "The Grelwood (Act 1)", goal: "Talk to Una at Tree of Souls → Red Vale & Grim Tangle.", next: "Red Vale / Grim Tangle", boss: "Brambleghast", counter: "Kite melee swings." },
    { key: "the red vale", name: "The Red Vale (Act 1)", goal: "3 Obelisks of Rust → kill Rust King for Runed Spikes.", next: "Grelwood → Cemetery", boss: "The Rust King (Phys/Bleed)", counter: "Strafe spinning blades." },
    { key: "cemetery of the eternals", name: "Cemetery of the Eternals (Act 1)", goal: "Clear Mausoleum & Tomb → return to Lachlann.", next: "Hunting Grounds", boss: "Lachlann (Cold/Phys)", counter: "Sapphire Ring / Thawing Charm helps." },
    { key: "mausoleum of the praetor", name: "Mausoleum of the Praetor (Act 1)", goal: "Kill Draven + Blood Basin for Varric's Reforging Bench.", next: "Tomb of the Consort", boss: "Draven (Phys/Fire)", counter: "Unlocks Crimson Copper Xbow crafting." },
    { key: "hunting grounds", name: "Hunting Grounds (Act 1)", goal: "Kill Crowbell (+2 Weapon Set Pts) & enter Freythorn.", next: "Freythorn → Ogham Farmlands", boss: "The Crowbell (Phys)", counter: "Don't skip Freythorn off the edge." },
    { key: "freythorn", name: "Freythorn (Act 1 — Must Do)", goal: "3 Ritual Altars → King in the Mists → consume Gembloom Skull (+30 Spirit).", next: "Ogham Farmlands", boss: "King in the Mists (Chaos/Phys)", counter: "Unlocks +30 Spirit → turn on Herald of Thunder." },
    { key: "ogham farmlands", name: "Ogham Farmlands (Act 1)", goal: "Find Una's Lute → return to Una (+2 Weapon Set Pts).", next: "Ogham Village", boss: "Vargir", counter: "Check vendors at Lvl 14 for Rapid Shot." },
    { key: "ogham village", name: "Ogham Village (Act 1)", goal: "Renly's Smithing Tools (Salvage Bench) → kill Executioner.", next: "Manor Ramparts", boss: "The Executioner (Fire/Phys)", counter: "Roll through vertical slam; Ruby Ring helps." },
    { key: "ogham manor", name: "Ogham Manor (Act 1 Finale)", goal: "Floor 1: Candlemass (+20 Life) → Count Geonor.", next: "Act 2: Vastiri Outskirts", boss: "Count Geonor (Heavy Cold)", counter: "Equip Sapphire Ring + Thawing Charm; stay in fog circle." },
    { key: "vastiri outskirts", name: "Vastiri Outskirts (Act 2)", goal: "Kill Rathbreaker on cliff edge → Ardura Caravan.", next: "Ardura Caravan", boss: "Rathbreaker (Phys)", counter: "Stay off the cliff spear edge." },
    { key: "traitor's passage", name: "Traitor's Passage (Act 2)", goal: "Kill Balbala → drops Barya for 1st Ascendancy (Sekhemas).", next: "Halani Gates", boss: "Balbala (Poison/Chaos)", counter: "Run Sekhemas at Lvl 22–26 for Gemling." },
    { key: "keth", name: "Keth (Act 2)", goal: "Kill Kabala (+2 Pts) & loot Kabala Clan Relic.", next: "Valley of the Titans", boss: "Kabala (Chaos/Poison)", counter: "Clear packs for the Clan Relic drop." },
    { key: "valley of the titans", name: "Valley of the Titans (Act 2)", goal: "Place BOTH Clan Relics in Altar (+1 Charm Slot).", next: "Titan Grotto", boss: "Zalmarath (Fire/Phys)", counter: "Pick Kabala (+30% Charm Charges)." },
    { key: "deshar", name: "Deshar (Act 2)", goal: "Loot Final Letter at tower base → Shambrin (+2 Pts).", next: "Spires of Deshar", boss: "Watchful Twins", counter: "Check outer tower bases." },
    { key: "spires of deshar", name: "The Spires of Deshar (Act 2)", goal: "Sisters of Garukhan Shrine (+10% Lightning Res) → Tor Gul.", next: "The Dreadnought", boss: "Tor Gul (Fire/Phys)", counter: "Grab +10% Light Res before Jamanra." },
    { key: "dreadnought", name: "The Dreadnought (Act 2 Finale)", goal: "Defeat Jamanra, the Abomination.", next: "Act 3: Sandswept Marsh", boss: "Jamanra (Heavy Lightning)", counter: "Equip Topaz Ring; hide behind Asala's shield in sandstorm." },
    { key: "sandswept marsh", name: "Sandswept Marsh (Act 3)", goal: "Hanging Tree → guaranteed Lesser Jeweller's Orb (4-Link Rapid Shot).", next: "Ziggurat → Jungle Ruins", boss: "Rootdredge (Phys/Poison)", counter: "4-link Rapid Shot right away." },
    { key: "jungle ruins", name: "Jungle Ruins (Act 3)", goal: "Kill Mighty Silverfist (+2 Pts).", next: "Venom Crypts / Barrens", boss: "Silverfist (Heavy Phys)", counter: "Roll sideways on pillar slam." },
    { key: "venom crypts", name: "The Venom Crypts (Act 3)", goal: "Corpse-snake Venom → Servi (permanent Venom Draught).", next: "Infested Barrens", boss: "Poison packs", counter: "Pick Stun Threshold or Mana Regen." },
    { key: "chimeral wetlands", name: "Chimeral Wetlands (Act 3)", goal: "Kill Xyclucian → Chimeral Ultimatum (2nd Ascendancy, 4/8 pts).", next: "Jiquani's Machinarium", boss: "Xyclucian (Tri-Ele)", counter: "Grab Gemling points 3 & 4." },
    { key: "jiquani's machinarium", name: "Jiquani's Machinarium (Act 3)", goal: "Soul Cores + kill Blackjaw (+10% Fire Res).", next: "Jiquani's Sanctum", boss: "Blackjaw (Heavy Fire)", counter: "Ruby Ring; roll behind triple flame cleave." },
    { key: "azak bog", name: "The Azak Bog (Act 3 — Must Do)", goal: "Kill Ignagduk → consume Gemrot Skull (+30 Spirit = 60 total).", next: "Matlan Waterways", boss: "Ignagduk (Heavy Fire)", counter: "Turn on Wind Dancer alongside Herald of Thunder." },
    { key: "utzaal", name: "Utzaal (Act 3)", goal: "Defeat Viper Napuatzi → Aggorat.", next: "Aggorat", boss: "Viper Napuatzi (Heavy Chaos)", counter: "Amethyst Ring/Charm + Move Speed for spear wall." },
    { key: "aggorat", name: "Aggorat (Act 3)", goal: "Sacrificial Heart → Blood Sacrifice Altar (+2 Pts).", next: "The Black Chambers", boss: "Vaal Goliaths", counter: "Do Blood Sacrifice before finishing Act 3." },
    { key: "black chambers", name: "The Black Chambers (Act 3 Finale)", goal: "Defeat Doryani → Act 4 Kingsmarch.", next: "Act 4: Kingsmarch", boss: "Doryani (Fire/Light/Phys)", counter: "Galvanic → Shockburst Shards burst." },
    { key: "singing caverns", name: "Singing Caverns (Act 4)", goal: "Ange's Hostile Takeover → Diamora → free Shoreline Hideout.", next: "Isle of Kin", boss: "Diamora (Cold/Phys)", counter: "Unlocks account-wide Hideout." },
    { key: "isle of kin", name: "Isle of Kin (Act 4)", goal: "Blind Beast (+10% Light Res) + 2nd Lesser Jeweller's + Blank Greater Rune.", next: "Whakapanu Island", boss: "Blind Beast (Phys/Light)", counter: "Trade Blank Rune → Greater Rune of Alacrity." },
    { key: "eye of hinekora", name: "Eye of Hinekora (Act 4)", goal: "Navali's Rest (+5% Max Mana) → Halls of the Dead.", next: "Halls of the Dead", boss: "Trial Guardians", counter: "Click the first Navali before leaving." },
    { key: "halls of the dead", name: "Halls of the Dead (Act 4)", goal: "3 Ancestral Tattoos + Yama The White (+2 Pts).", next: "Journey's End", boss: "Yama (Cold/Phys)", counter: "Tattoos can be respecced anytime." },
    { key: "the cisterns", name: "The Cisterns (Act 5)", goal: "Waterwheel Roach Nests → Mysterious Vial (+5% Max Life).", next: "Undercroft", boss: "Swarm Rares", counter: "Push all 3 Ele Res to 75%." },
    { key: "undercroft", name: "Undercroft (Act 5)", goal: "Talk to Rafe in Makeshift Prison (unlocks Blighted Crypt & Den).", next: "Plaza of Patrons", boss: "Lumerius later", counter: "Don't miss Rafe (+40 Spirit lead)." },
    { key: "blighted crypt", name: "Blighted Crypt (Act 5 — Must Do)", goal: "Heart of the Blight → Gemcrust Skull (+40 Spirit = 100 total).", next: "Den of Pleasure", boss: "Blighted Revulsion (Chaos)", counter: "Run Herald + Wind Dancer + Combat Frenzy." },
    { key: "oriana's dream", name: "Oriana's Dream (Act 6)", goal: "Kill Oriana → wait ~30s for +2 Skill Book drop.", next: "Nexus of Nightmare", boss: "Oriana (Ele/Phys)", counter: "Don't portal out early." },
    { key: "nexus of nightmare", name: "Nexus of Nightmare (Act 6 Finale)", goal: "Defeat The Beast → +2 Skill Book (24/24) → Endgame Atlas.", next: "Ziggurat Refuge", boss: "The Beast (All Elements)", counter: "75% Ele Res + Shockburst Shards melt." }
  ];

  const STAGES = [
    { min: 1, max: 13, act: "Act 1 · Opener (Lvl 1–13)", loop: "Freeze packs with Permafrost Bolts, shatter bosses with Fragmentation Rounds + Frost Bomb. Rapid Shot unlocks at Level 14." },
    { min: 14, max: 30, act: "Act 1–2 · Minigun Online (Lvl 14–30)", loop: "Hold Rapid Shot for full-auto clear (no overheat in 1.0). Tap Galvanic Rounds to chain lightning and Shock rares/bosses. Ascend into Gemling Legionnaire in Act 2 Sekhemas (Lvl 22–26)." },
    { min: 31, max: 45, act: "Act 3 · Boss Melter (Lvl 31–45)", loop: "Clear with Rapid Shot; on bosses tap Galvanic Rounds (Shock) then unload Shockburst Shards. Add Emergency Reload at Level 41. Lock one Crossbow across Weapon Sets I & II." },
    { min: 46, max: 64, act: "Act 4–6 · Overdrive Push (Lvl 46–64)", loop: "Share your best Crossbow across Weapon Set I (Rapid Shot) and Set II (Shockburst). Hit 100 base Spirit in Act 5 to run Herald + Wind Dancer + Combat Frenzy." },
    { min: 65, max: 100, act: "Endgame · Atlas Waystones (Lvl 65+)", loop: "120 Spirit runs Herald + Wind Dancer + Combat Frenzy + Charge Regulation for permanent 0-button overdrive. Switch to Semi-Strict/Strict filter." }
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
      { id: "a2_asc1", zone: "Trial of the Sekhemas", matchZones: ["trial of the sekhemas"], task: "Balbala's Barya → Gemling Legionnaire", reward: "1st Ascendancy (2/8)" },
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

  const REGEXES = [
    { title: "1. Campaign Vendor Check (Every Level-Up)", str: VENDOR_REGEX },
    { title: "2. Crossbow Upgrade Hunter", str: `crossbow "(% increased physical|adds.*(phys|light)|attack speed|projectile skills)"` },
    { title: "3. Salvage Bench (Quality / Sockets)", str: `"quality:|sockets:"` },
    { title: "4. Safe Endgame Waystones (Lvl 65+)", str: `!"less recovery|cannot leech|temporal chains|less evasion|elemental weakness|penetrates"` },
    { title: "5. Resistance & Spirit Fixer", str: `"to (fire|cold|lightning|all elemental) resistance|\\+\\d+ to spirit"` }
  ];

  const MAIN_TREE_STEPS = [
    { idx: 1, start: 1, end: 9, dir: "← Go left", title: "Specialised Shots", lvl: "Lvl 1+", hasAttr: true,
      benefit: "+20% Crossbow Damage & +15% Bolt Speed",
      hint: "Take the left exit from Mercenary Start, curve down-left to center, then dip into Specialised Shots." },
    { idx: 2, start: 10, end: 12, dir: "↖ Branch left", title: "Backup Plan", lvl: "Lvl 1+", hasAttr: true,
      benefit: "+20% Armour & Evasion (+40% reactive defence)",
      hint: "From the mid-left highway bend, branch left and up into Backup Plan." },
    { idx: 3, start: 13, end: 16, dir: "↓ Straight down", title: "Adrenaline Rush", lvl: "Lvl 1+", hasAttr: true,
      benefit: "+8% Attack Speed & +4% Move Speed on Kill",
      hint: "Below Specialised Shots, follow the center spine straight down into Adrenaline Rush." },
    { idx: 4, start: 17, end: 22, dir: "← Far left", title: "Voracious", lvl: "Lvl 15+", hasAttr: true,
      benefit: "+15% Attack Speed while Leeching Life",
      hint: "From the Backup Plan junction, head far left into the Life Leech wheel." },
    { idx: 5, start: 23, end: 25, dir: "↗ Inner left", title: "Fortifying Blood", lvl: "Lvl 15+", hasAttr: false,
      benefit: "+15% Life Leeched & +40% Defences while Leeching",
      hint: "Quick 3-point grab right inside the left bend next to Backup Plan." },
    { idx: 6, start: 26, end: 31, dir: "→ Go right", title: "Rapid Reload", lvl: "Lvl 15+", hasAttr: true,
      benefit: "+40% Crossbow Reload Speed",
      hint: "From Adrenaline Rush, head right along the lower highway into the Reload wheel." },
    { idx: 7, start: 32, end: 43, dir: "↓ Bottom-right", title: "Reusable Ammo, Jewel & Efficient Loading", lvl: "Lvl 15+", hasAttr: true,
      benefit: "30% free bolts, Jewel Socket, +15% Reload & 30% instant reload",
      hint: "Go straight down the center spine to the bottom, turn right through Reusable Ammo → Jewel Socket → Reload → Efficient Loading." },
    { idx: 8, start: 44, end: 48, dir: "↙ Below Voracious", title: "Combat Prowess", lvl: "Lvl 35+", hasAttr: true,
      benefit: "+12% Skill Speed on Frenzy Charge consume",
      hint: "Head down-left below Voracious into the Frenzy Charge wheel." },
    { idx: 9, start: 49, end: 62, dir: "↗ Cross right", title: "Blur, Honed Instincts & Catlike Agility", lvl: "Lvl 35+", hasAttr: true,
      benefit: "+6% Attack Speed, +4% Move Speed, less firing penalty",
      hint: "Cross up-right from the upper center spine into the Ranger speed cluster." },
    { idx: 10, start: 63, end: 75, dir: "→ Far right", title: "Precision Salvo & Freedom of Movement", lvl: "Lvl 35+", hasAttr: true,
      benefit: "+6% Attack Speed, +3% Move Speed, -5% firing penalty",
      hint: "Continue far right through Ranger for attack speed, evasion, and Escape Velocity." },
    { idx: 11, start: 76, end: 82, dir: "↗ Top-right", title: "Agile Succession", lvl: "Lvl 35+", hasAttr: true,
      benefit: "+6% Attack Speed & +30% Evasion on Hit",
      hint: "Branch up-right off the Ranger highway into Agile Succession." },
    { idx: 12, start: 83, end: 90, dir: "↘ Lower-right", title: "Forces of Nature", lvl: "Lvl 35+", hasAttr: true,
      benefit: "15% Elemental Resistance Penetration",
      hint: "Continue right past Rapid Reload into the Elemental Attack wheel." },
    { idx: 13, start: 91, end: 94, dir: "↓ Left-mid", title: "Cruel Methods & Jewel Socket", lvl: "Lvl 35+", hasAttr: false,
      benefit: "+40% Armour Break + Attack/Reload Jewel Socket",
      hint: "Drop straight down below the left highway to grab Cruel Methods and your Jewel Socket." }
  ];

  const ASC_TREE_STEPS = [
    { idx: 1, start: 1, end: 2, dir: "→ Act 2 Trial", title: "Gem Studded", lvl: "Lvl 22–26", hasAttr: false,
      benefit: "40% less Move Speed Penalty while firing (keep Green supports highest)",
      hint: "Beat Trial of the Sekhemas, pick Gemling Legionnaire, and go right." },
    { idx: 2, start: 3, end: 4, dir: "↗ Act 3 Trial", title: "Integrated Efficiency", lvl: "Lvl 38+", hasAttr: false,
      benefit: "+6% Skill Speed per connected Green Support (+30% on Rapid Shot)",
      hint: "Beat 4-round Temple of Chaos and continue up-right." },
    { idx: 3, start: 5, end: 6, dir: "← 3rd Trial", title: "Essence of Virtue", lvl: "Lvl 55+", hasAttr: false,
      benefit: "Grants free 0-Spirit Virtuous Barrier defensive shield",
      hint: "Beat 3-Floor Sekhemas and take the left branch from Gemling Start." },
    { idx: 4, start: 7, end: 8, dir: "↖ 4th Trial", title: "Advanced Thaumaturgy", lvl: "Lvl 70+", hasAttr: false,
      benefit: "Gem Quality grants Rapid Shot +20%+ more Attack Speed",
      hint: "Beat 4-Floor Sekhemas and finish up-left." }
  ];

  const LEVEL_UPGRADE_ROADMAP = [
    {
      minLvl: 14, maxLvl: 17, label: "Lvl 14", title: "Minigun Online (Tier 5 Uncut Gems)",
      items: [
        { id: "up_14_rapid", kind: "skill", head: "Cut Rapid Shot (Tier 5 Uncut Gem · Right-Click)", note: "Main full-auto clear skill (never overheats in 1.0). Link: Rapid Attacks I (Green) + Ammo Conservation (Green)." },
        { id: "up_14_galv", kind: "skill", head: "Cut Galvanic Rounds (Tier 5 Uncut Gem · Q)", note: "Chains lightning & applies Shock on packs/bosses. Link: Chain II (Green). Retire Permafrost/Frag/Frost Bomb." },
        { id: "up_14_hot", kind: "spirit", head: "Turn ON Herald of Thunder (30 Spirit — Act 1 Freythorn)", note: "Link: Precision II (Green) for free Accuracy + Green support count." }
      ]
    },
    {
      minLvl: 18, maxLvl: 19, label: "Lvl 18", title: "Spirit Defence Buff",
      items: [
        { id: "up_18_wind", kind: "spirit", head: "Cut Wind Dancer (30 Spirit — active at 60 Spirit)", note: "Link: Pin (Green). Turn ON once you hit 60 Spirit (Act 3 Azak Bog skull or +30 Spirit on Chest/Amulet)." }
      ]
    },
    {
      minLvl: 20, maxLvl: 23, label: "Lvl 20–22", title: "Core Supports + 1st Ascendancy",
      items: [
        { id: "up_20_sups", kind: "support", head: "Add Momentum + Streamlined Rounds to Rapid Shot", note: "Both Green supports! Also add Pierce II (Green) to Galvanic Rounds and Blind (Green) to Wind Dancer." },
        { id: "up_22_asc1", kind: "asc", head: "Trial of the Sekhemas → Gemling: Gem Studded (2/8)", note: "Keep Green supports ≥ Red & Blue for 40% less Move Speed Penalty while firing (tie Green = Blue for -30% Mana Cost too!)." }
      ]
    },
    {
      minLvl: 24, maxLvl: 29, label: "Lvl 24–26", title: "Electrocute + Combat Frenzy",
      items: [
        { id: "up_24_elec", kind: "support", head: "Add Electrocute (Green) + Lasting Shock (Green) to Galvanic Rounds", note: "Stun-locks rares/bosses and feeds Frenzy Charges automatically." },
        { id: "up_26_frenzy", kind: "spirit", head: "Cut Combat Frenzy (30 Spirit — active at 90 Spirit)", note: "Link: Twofold (Green). Auto-generates Frenzy Charges from Electrocute & Wind Dancer Pin." }
      ]
    },
    {
      minLvl: 30, maxLvl: 34, label: "Lvl 30–31", title: "Boss Melter Unlocked (Tier 9 Uncut Gem!)",
      items: [
        { id: "up_31_shockburst", kind: "skill", head: "Cut Shockburst Shards (Tier 9 Uncut Skill Gem · Bind to E)", note: "Huge single-target boss melter! Boss combo: tap Q (Galvanic Rounds) to Shock → hold E (Shockburst Shards) point-blank." },
        { id: "up_31_sb_sups", kind: "support", head: "Link Shockburst Shards: Rapid Attacks I (G) + Fresh Clip (R) + Primal Armament II (R)", note: "If you still have 3 links, start with Rapid Attacks I + Fresh Clip, then add Primal Armament II once 4-linked." },
        { id: "up_30_exp", kind: "support", head: "Add Lightning Exposure (G) to Galvanic Rounds & Nimble Reload (G) to Rapid Shot", note: "Lightning Exposure strips boss Lightning Resistance before you unload Shockburst Shards!" },
        { id: "up_31_4link", kind: "gear", head: "Act 3 Sandswept Marsh (Hanging Tree): Free Lesser Jeweller's Orb", note: "4-link order: #1 Rapid Shot first, #2 Shockburst Shards second. Keep Green supports highest for Gem Studded!" }
      ]
    },
    {
      minLvl: 35, maxLvl: 37, label: "Lvl 35", title: "Mid-Campaign Supports & Death Rush Ring",
      items: [
        { id: "up_35_sups", kind: "support", head: "Add Nimble Reload (G) to Shockburst Shards & Culling Strike (G) to Combat Frenzy", note: "Nimble Reload keeps Fresh Clip stacked; Culling Strike adds another Green support." },
        { id: "up_35_ring", kind: "gear", head: "Optional BIS Ring unlocked: Death Rush (Emerald Ring)", note: "Grants permanent Onslaught on Kill (+20% Skill Speed + 10% Move Speed) + 5% Phys Life Leech!" }
      ]
    },
    {
      minLvl: 38, maxLvl: 44, label: "Lvl 38–41", title: "2nd Ascendancy + Emergency Reload Burst",
      items: [
        { id: "up_38_asc2", kind: "asc", head: "Act 3 Temple of Chaos (4-Round Ultimatum) → Integrated Efficiency (4/8)", note: "+6% Skill Speed per connected Green Support (+30% Skill Speed on 5-Green Rapid Shot!)." },
        { id: "up_41_reload", kind: "skill", head: "Cut Emergency Reload (Bind to R) + Second Wind (Green)", note: "Boss burst button: tap Q (Shock) → tap R (Empowered instant reload) → hold E (Shockburst Shards)!" }
      ]
    },
    {
      minLvl: 45, maxLvl: 54, label: "Lvl 45", title: "Tier II Support Gem Upgrades",
      items: [
        { id: "up_45_rapid", kind: "support", head: "Upgrade Rapid Shot supports → Rapid Attacks II (G) + Ammo Conservation II (G)", note: "Direct Tier II upgrades to your main clearing minigun." },
        { id: "up_45_extra", kind: "support", head: "Add Close Combat II (G) to Shockburst Shards & Cannibalism II (R) to Herald of Thunder", note: "Huge point-blank boss multiplier + passive Life on Kill sustain." }
      ]
    },
    {
      minLvl: 55, maxLvl: 64, label: "Lvl 55–58", title: "3rd Ascendancy + 120-Spirit Overdrive",
      items: [
        { id: "up_55_asc3", kind: "asc", head: "3-Floor Sekhemas → Essence of Virtue (6/8) + Rapid Attacks II on Shockburst", note: "Unlocks 0-Spirit Virtuous Barrier — socket free Clarity II (Blue) + Vitality II (Red) inside it!" },
        { id: "up_58_charge", kind: "spirit", head: "Cut Charge Regulation (30 Spirit — 120 Spirit total) + Herbalism II (Red)", note: "Consumes Combat Frenzy charges automatically for permanent 0-button Skill Speed + Combat Prowess!" }
      ]
    },
    {
      minLvl: 65, maxLvl: 100, label: "Lvl 65+", title: "Endgame Tier III, Weapon Lock & Falcon Technique",
      items: [
        { id: "up_65_t3", kind: "support", head: "Upgrade Shockburst → Rapid Clip (Fresh Clip II) + Elemental Confluence (Primal Armament III)", note: "Also upgrade Emergency Reload → Second Wind II and push Rapid Shot to 20% Quality (for 4th Ascendancy)." },
        { id: "up_65_lock", kind: "gear", head: "Right-Click Lock Crossbow to Sets I & II + Anoint Falcon Technique on Amulet", note: "1 Crossbow drives both Rapid Shot (Set I) and Shockburst (Set II); Falcon Technique adds +1% AS per 20 Dex!" }
      ]
    }
  ];

  // =========================================================================
  // PERSISTED STATE & RUNTIME GLOBALS
  // =========================================================================
  const STORAGE_KEY = "arc_overdrive_poe2_1_0_state_v3";
  let rawSaved = null;
  try { rawSaved = JSON.parse(localStorage.getItem(STORAGE_KEY) || "null"); } catch (_) {}
  const hasLocalAllocated = !!(rawSaved && typeof rawSaved.allocatedCount === "number");
  const hasLocalAscAllocated = !!(rawSaved && typeof rawSaved.ascAllocatedCount === "number");

  let state = {
    level: 15, checked: {}, checkedUpgrades: {}, upgradeFilter: "due", activeTab: "tree", actFilter: "ALL", hideDone: false,
    tradeBudget: "15ex", advisorView: "top",
    charName: "", currentZone: "", currentAreaLevel: null, zoneDeaths: 0,
    allocatedCount: 0, allocatedOrders: null, ascAllocatedCount: 0,
    equippedXbow: null, equippedGear: {}, lastEvaluated: null,
    zoneEnteredAt: Date.now(), townSeconds: 0, combatSeconds: 0, recentRuns: []
  };
  if (rawSaved && typeof rawSaved === "object") state = { ...state, ...rawSaved };
  if (!state.checkedUpgrades || typeof state.checkedUpgrades !== "object") state.checkedUpgrades = {};
  if (!["due", "all", "upcoming"].includes(state.upgradeFilter)) state.upgradeFilter = "due";
  if (!["any", "5ex", "15ex", "1div"].includes(state.tradeBudget)) state.tradeBudget = "15ex";
  if (!["top", "all", "uniques"].includes(state.advisorView)) state.advisorView = "top";
  if (!Array.isArray(state.allocatedOrders)) {
    const n = Math.max(0, Math.min(94, Number(state.allocatedCount) || 0));
    state.allocatedOrders = Array.from({ length: n }, (_, i) => i + 1);
  } else {
    state.allocatedOrders = [...new Set(state.allocatedOrders.map(Number).filter(x => Number.isInteger(x) && x >= 1 && x <= 94))].sort((a, b) => a - b);
    state.allocatedCount = state.allocatedOrders.length;
  }
  if (!state.equippedGear || typeof state.equippedGear !== "object") state.equippedGear = {};
  if (state.equippedXbow && !state.equippedGear.Weapon) state.equippedGear.Weapon = state.equippedXbow;

  let isLocalBridge = false;
  let API_BASE = "";
  function getTauriInvoke() {
    if (window.__TAURI__ && window.__TAURI__.core && typeof window.__TAURI__.core.invoke === "function") {
      return window.__TAURI__.core.invoke;
    }
    if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === "function") {
      return window.__TAURI_INTERNALS__.invoke;
    }
    return null;
  }
  const isTauriApp = !!(getTauriInvoke() || /tauri\.localhost/i.test(window.location.href));
  const apiUrl = (path) => `${API_BASE}${path}`;
  async function apiFetch(path, opts = {}) {
    const inv = getTauriInvoke();
    if (inv) {
      const txt = await inv("local_api", {
        method: (opts.method || "GET").toUpperCase(),
        path,
        body: opts.body != null ? String(opts.body) : null
      });
      return { ok: true, json: async () => JSON.parse(txt), text: async () => txt };
    }
    return fetch(apiUrl(path), opts);
  }
  function openExternalUrl(url) {
    if (!url) return;
    if (isTauriApp && isLocalBridge) {
      apiFetch("/api/open-url", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ url })
      }).catch(() => window.open(url, "_blank", "noopener"));
    } else {
      window.open(url, "_blank", "noopener");
    }
  }
  if (isTauriApp) {
    document.addEventListener("click", (e) => {
      const a = e.target && e.target.closest ? e.target.closest('a[target="_blank"]') : null;
      if (a && a.href && /^https?:\/\//i.test(a.href)) {
        e.preventDefault();
        openExternalUrl(a.href);
      }
    });
  }
  let scanMode = false;
  let lastItemAlertUntil = 0;
  let liveBuildData = null;
  let liveTreeData = null;
  let liveServerState = null;
  let liveStatusInfo = null;
  let selectedBuildSlot = "Weapon1";
  let latestPassiveHint = "";
  let latestStepPct = 0;
  let latestStepLabel = "";
  let autoCheckedSet = new Set();
  let dismissedBossKey = "";
  let lastEarnedRendered = null;
  let lastAllocRendered = null;
  let pobImportState = null; // { nodes: Set<string>, nodeNames: {}, level, className, ascendClassName, specTitle }
  let hoveredRoadmapStepIdx = null;
  let showTreeStatsDrawer = false;
  let showPobDiffDrawer = false;

  // =========================================================================
  // UTILITIES
  // =========================================================================
  function saveState() {
    try { localStorage.setItem(STORAGE_KEY, JSON.stringify(state)); } catch (_) {}
  }
  function escHtml(s) {
    return String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }
  function stripBuildMarkup(raw) {
    return String(raw || "").replace(/<[^>]+>/g, "").replace(/[{}]/g, "").replace(/\s+/g, " ").trim();
  }
  function formatPoE2BuildText(raw) {
    if (!raw) return "";
    let s = escHtml(raw);
    for (let i = 0; i < 6; i++) {
      const prev = s;
      s = s.replace(/&lt;rgb\((\d+,\s*\d+,\s*\d+)\)&gt;\{([^{}]*)\}/g, '<span style="color:rgb($1)">$2</span>');
      s = s.replace(/&lt;b&gt;\{([^{}]*)\}/g, "<b>$1</b>");
      s = s.replace(/&lt;l&gt;\{([^{}]*)\}/g, "<b>$1</b>");
      s = s.replace(/&lt;s&gt;\{([^{}]*)\}/g, '<span style="opacity:.88">$1</span>');
      if (s === prev) break;
    }
    return s.replace(/\r?\n/g, "<br>");
  }
  function prettyGemName(id) {
    if (!id) return "";
    let b = String(id).split("/").pop() || id;
    if (POE2_GEM_OVERRIDES[b]) return POE2_GEM_OVERRIDES[b];
    b = b.replace(/^SkillGemAscendancy/, "").replace(/^SkillGem/, "").replace(/^SupportGem/, "");
    b = b.replace(/Three$/, " III").replace(/Two$/, " II");
    return b.replace(/([a-z])([A-Z])/g, "$1 $2").trim();
  }
  function fmtSec(sec) {
    const s = Math.max(0, Math.floor(sec || 0));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const r = s % 60;
    if (h > 0) return `${h}:${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
    return `${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
  }
  function fmtBytes(bytes) {
    if (!bytes || bytes < 0) return "0 B";
    if (bytes >= 1048576) return `${(bytes / 1048576).toFixed(1)} MB`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(0)} KB`;
    return `${bytes} B`;
  }
  function shortTime(ts) {
    if (!ts) return "";
    const m = String(ts).match(/(\d{2}:\d{2}:\d{2})/);
    if (m) return m[1];
    try {
      const d = new Date(ts);
      if (!isNaN(d.getTime())) return d.toLocaleTimeString([], { hour12: false });
    } catch (_) {}
    return String(ts);
  }
  function pulseElement(el) {
    if (!el) return;
    el.classList.remove("count-pop");
    void el.offsetWidth;
    el.classList.add("count-pop");
  }
  function showToast(msg) {
    const t = document.getElementById("toast");
    if (!t) return;
    t.textContent = msg;
    t.classList.add("show");
    clearTimeout(window.__toastTimer);
    window.__toastTimer = setTimeout(() => { t.classList.remove("show"); }, 2400);
  }
  function copyText(text, customToast = null) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(() => {
        showToast(customToast || "Copied! Press Ctrl+F → Ctrl+V in PoE 2");
      }).catch(() => {});
    }
  }
  function isTownZone(z) {
    if (!z) return false;
    const zl = z.toLowerCase();
    return TOWN_ZONES.some(t => zl === t || zl.includes(t));
  }
  function zoneMatches(curLow, mz) {
    if (!curLow || !mz) return false;
    if (mz === "clearfell") return curLow === "clearfell";
    return curLow.includes(mz);
  }
  function getTotalEarnedPoints() {
    const lvlPts = Math.max(0, (state.level || 1) - 1);
    const qPts = (liveServerState && liveServerState.character && liveServerState.character.questPassivePoints)
      ? Number(liveServerState.character.questPassivePoints) : 0;
    const wsPts = (liveServerState && liveServerState.character && liveServerState.character.weaponSetPoints)
      ? Number(liveServerState.character.weaponSetPoints) : 0;
    return { lvlPts, qPts, total: lvlPts + qPts, wsPts };
  }
  function getAllocatedOrderSet() {
    if (!Array.isArray(state.allocatedOrders)) {
      const n = Math.max(0, Math.min(94, Number(state.allocatedCount) || 0));
      state.allocatedOrders = Array.from({ length: n }, (_, i) => i + 1);
    }
    return new Set(state.allocatedOrders);
  }
  function setAllocatedOrderSet(setObj) {
    state.allocatedOrders = [...setObj].map(Number).filter(x => Number.isInteger(x) && x >= 1 && x <= 94).sort((a, b) => a - b);
    state.allocatedCount = state.allocatedOrders.length;
  }
  function getAllocatedCount() {
    return getAllocatedOrderSet().size;
  }
  function buildMainGraphAdjacency() {
    const adj = {};
    if (!liveTreeData || !liveTreeData.edges) return adj;
    const valid = new Set();
    if (liveTreeData.mercStartKey) valid.add(liveTreeData.mercStartKey);
    for (const n of treeState.mainNodes) {
      if (n.build && !n.build.isAsc && n.build.weaponSet === 0) valid.add(n.key);
    }
    for (const e of liveTreeData.edges) {
      if (!valid.has(e.a) || !valid.has(e.b)) continue;
      if (!adj[e.a]) adj[e.a] = [];
      if (!adj[e.b]) adj[e.b] = [];
      adj[e.a].push(e.b);
      adj[e.b].push(e.a);
    }
    for (const k of Object.keys(adj)) {
      adj[k].sort((a, b) => {
        const na = treeState.nodeByKey[a], nb = treeState.nodeByKey[b];
        const oa = (na && na.build) ? na.build.order : 0;
        const ob = (nb && nb.build) ? nb.build.order : 0;
        return oa - ob;
      });
    }
    return adj;
  }

  function computePathToAllocateNode(targetNode) {
    if (!targetNode || !targetNode.build || targetNode.build.isAsc || targetNode.build.weaponSet !== 0) return [];
    const startKey = liveTreeData && liveTreeData.mercStartKey;
    if (!startKey) return [targetNode];
    const allocSet = getAllocatedOrderSet();
    if (allocSet.has(targetNode.build.order)) return [];

    const adj = buildMainGraphAdjacency();
    const seeds = [startKey];
    for (const n of treeState.mainNodes) {
      if (n.build && !n.build.isAsc && n.build.weaponSet === 0 && allocSet.has(n.build.order)) {
        seeds.push(n.key);
      }
    }
    const parent = {};
    const visited = new Set(seeds);
    const queue = [...seeds];
    let found = false;
    while (queue.length) {
      const cur = queue.shift();
      if (cur === targetNode.key) { found = true; break; }
      for (const nb of (adj[cur] || [])) {
        if (!visited.has(nb)) {
          visited.add(nb);
          parent[nb] = cur;
          queue.push(nb);
        }
      }
    }
    if (!found) return [targetNode];
    const path = [];
    let walk = targetNode.key;
    while (walk && parent[walk] !== undefined) {
      const nObj = treeState.nodeByKey[walk];
      if (nObj && nObj.build && !allocSet.has(nObj.build.order)) path.push(nObj);
      walk = parent[walk];
    }
    path.reverse();
    return path.length ? path : [targetNode];
  }

  function pruneDisconnectedAllocatedOrders(orderSet) {
    const startKey = liveTreeData && liveTreeData.mercStartKey;
    if (!startKey || !orderSet.size) return orderSet;
    const adj = buildMainGraphAdjacency();
    const allocKeys = new Set([startKey]);
    for (const n of treeState.mainNodes) {
      if (n.build && !n.build.isAsc && n.build.weaponSet === 0 && orderSet.has(n.build.order)) {
        allocKeys.add(n.key);
      }
    }
    const reachable = new Set([startKey]);
    const queue = [startKey];
    while (queue.length) {
      const cur = queue.shift();
      for (const nb of (adj[cur] || [])) {
        if (allocKeys.has(nb) && !reachable.has(nb)) {
          reachable.add(nb);
          queue.push(nb);
        }
      }
    }
    const kept = new Set();
    for (const n of treeState.mainNodes) {
      if (n.build && !n.build.isAsc && n.build.weaponSet === 0 && orderSet.has(n.build.order) && reachable.has(n.key)) {
        kept.add(n.build.order);
      }
    }
    return kept;
  }

  function getNextUnallocatedOrders(count) {
    const s = getAllocatedOrderSet();
    const out = [];
    for (let o = 1; o <= 94 && out.length < count; o++) {
      if (!s.has(o)) out.push(o);
    }
    return out;
  }
  function getStepCompletion(step, forMode = treeState.mode) {
    const total = step.end - step.start + 1;
    if (forMode === "asc") {
      const ascDone = state.ascAllocatedCount || 0;
      const done = Math.max(0, Math.min(total, ascDone - (step.start - 1)));
      return { done, total, complete: done >= total };
    }
    const s = getAllocatedOrderSet();
    let done = 0;
    for (let o = step.start; o <= step.end; o++) if (s.has(o)) done++;
    return { done, total, complete: done >= total };
  }
  function getActiveInstanceSeconds() {
    const inst = liveServerState && liveServerState.instance;
    if (inst && inst.zone) {
      const accum = Number(inst.accumulatedSec) || 0;
      const inSameCombatZone = state.currentZone && !isTownZone(state.currentZone) &&
        inst.zone.toLowerCase() === state.currentZone.toLowerCase();
      if (inSameCombatZone && inst.startedAtUtc) {
        const startedMs = Date.parse(inst.startedAtUtc);
        if (!isNaN(startedMs)) {
          return { sec: accum + Math.max(0, (Date.now() - startedMs) / 1000), active: true, resumed: !!inst.isSameInstance, zone: inst.zone, areaLevel: inst.areaLevel, deaths: Number(inst.deaths) || 0 };
        }
      }
      return { sec: accum, active: false, resumed: !!inst.isSameInstance, zone: inst.zone, areaLevel: inst.areaLevel, deaths: Number(inst.deaths) || 0 };
    }
    const fallbackSec = state.zoneEnteredAt ? Math.max(0, (Date.now() - state.zoneEnteredAt) / 1000) : 0;
    return { sec: fallbackSec, active: !isTownZone(state.currentZone), resumed: false, zone: state.currentZone || "", areaLevel: state.currentAreaLevel, deaths: state.zoneDeaths || 0 };
  }

  // =========================================================================
  // SKILL TREE CANVAS RENDERER, SPRING CAMERA, RIPPLES & LIVE NODE SEARCH
  // =========================================================================
  const treeState = {
    mode: "main",
    camX: 0, camY: 2200, zoom: 0.22,
    targetCamX: 0, targetCamY: 2200, targetZoom: 0.22,
    velX: 0, velY: 0, velZ: 0,
    lerping: false,
    showWeaponSets: false,
    focusedStepIdx: null,
    dragging: false, dragMoved: false,
    dragStartX: 0, dragStartY: 0, camStartX: 0, camStartY: 0,
    hoverNode: null,
    nodeByKey: {}, mainNodes: [], ascNodes: [],
    animTime: 0, lastFrameTs: 0,
    initializedCamera: false,
    ripples: [],
    searchHighlight: null
  };

  const canvas = document.getElementById("treeCanvas");
  const ctx = canvas.getContext("2d");
  const treeWrap = document.getElementById("treeWrap");

  function resizeTreeCanvas() {
    const r = treeWrap.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) return;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(r.width * dpr);
    canvas.height = Math.round(r.height * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }
  window.addEventListener("resize", () => { resizeTreeCanvas(); drawTree(); });

  function worldToScreen(wx, wy) {
    const r = treeWrap.getBoundingClientRect();
    return {
      x: (wx - treeState.camX) * treeState.zoom + r.width / 2,
      y: (wy - treeState.camY) * treeState.zoom + r.height / 2
    };
  }
  function screenToWorld(sx, sy) {
    const r = treeWrap.getBoundingClientRect();
    return {
      x: (sx - r.width / 2) / treeState.zoom + treeState.camX,
      y: (sy - r.height / 2) / treeState.zoom + treeState.camY
    };
  }
  function getActiveTreeNodes() {
    if (!liveTreeData) return [];
    return treeState.mode === "asc"
      ? liveTreeData.nodes.filter(n => n.asc === "Mercenary3")
      : liveTreeData.nodes.filter(n => !n.asc);
  }
  function getOrderedSteps() { return treeState.mode === "asc" ? ASC_TREE_STEPS : MAIN_TREE_STEPS; }
  function getCurrentActiveStep(forMode = treeState.mode) {
    const steps = forMode === "asc" ? ASC_TREE_STEPS : MAIN_TREE_STEPS;
    return steps.find(s => !getStepCompletion(s, forMode).complete) || steps[steps.length - 1];
  }
  function getStepNodes(step) {
    if (!liveTreeData || !step) return [];
    const src = treeState.mode === "asc" ? treeState.ascNodes : treeState.mainNodes;
    const list = src.filter(n => n.build && (treeState.mode === "asc" ? n.build.isAsc : (!n.build.isAsc && n.build.weaponSet === 0)) && n.build.order >= step.start && n.build.order <= step.end)
      .sort((a, b) => a.build.order - b.build.order);
    if (step.idx === 1 && treeState.mode === "main" && liveTreeData.mercStartKey && treeState.nodeByKey[liveTreeData.mercStartKey]) {
      return [treeState.nodeByKey[liveTreeData.mercStartKey], ...list];
    }
    if (step.idx === 1 && treeState.mode === "asc" && liveTreeData.gemlingStartKey && treeState.nodeByKey[liveTreeData.gemlingStartKey]) {
      return [treeState.nodeByKey[liveTreeData.gemlingStartKey], ...list];
    }
    return list;
  }

  function spawnRipple(node, color = "#34d399") {
    if (!node) return;
    treeState.ripples.push({ x: node.x, y: node.y, startTime: performance.now(), color });
    if (treeState.ripples.length > 10) treeState.ripples.shift();
    ensureAnimLoop();
  }

  function setCameraTarget(nextCamX, nextCamY, nextZoom, smooth = true) {
    if (smooth) {
      treeState.targetCamX = nextCamX;
      treeState.targetCamY = nextCamY;
      treeState.targetZoom = nextZoom;
      treeState.lerping = true;
      ensureAnimLoop();
    } else {
      treeState.camX = treeState.targetCamX = nextCamX;
      treeState.camY = treeState.targetCamY = nextCamY;
      treeState.zoom = treeState.targetZoom = nextZoom;
      treeState.velX = treeState.velY = treeState.velZ = 0;
      treeState.lerping = false;
    }
  }

  function fitNodesInView(nodes, pad = 95, smooth = true) {
    if (!nodes || !nodes.length) return;
    const r = treeWrap.getBoundingClientRect();
    if (r.width <= 10 || r.height <= 10) return;
    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
    for (const n of nodes) {
      if (n.x < minX) minX = n.x; if (n.x > maxX) maxX = n.x;
      if (n.y < minY) minY = n.y; if (n.y > maxY) maxY = n.y;
    }
    const spanX = Math.max(520, maxX - minX);
    const spanY = Math.max(520, maxY - minY);
    const availW = Math.max(220, r.width - pad * 2);
    const availH = Math.max(220, r.height - pad * 2);
    const nextZoom = Math.max(0.055, Math.min(0.46, Math.min(availW / spanX, availH / spanY)));
    setCameraTarget((minX + maxX) / 2, (minY + maxY) / 2, nextZoom, smooth);
    treeState.initializedCamera = true;
  }

  function focusStep(step, smooth = true) {
    if (!liveTreeData || !step) return;
    treeState.focusedStepIdx = step.idx;
    const sNodes = getStepNodes(step);
    if (sNodes.length) fitNodesInView(sNodes, 108, smooth);
    else fitNodesInView(getActiveTreeNodes(), 90, smooth);
    updateTreeDirective();
    drawTree();
  }

  function focusNextPassiveNode(smooth = true) {
    if (!liveTreeData) return;
    if (treeState.mode === "asc") {
      treeState.focusedStepIdx = null;
      fitNodesInView(getActiveTreeNodes(), 100, smooth);
      return;
    }
    const cur = getCurrentActiveStep("main");
    if (cur) focusStep(cur, smooth);
    else fitNodesInView(liveTreeData.nodes.filter(n => !n.asc && n.build), 80, smooth);
  }

  function fitBuildNodes(smooth = true) {
    if (!liveTreeData) return;
    treeState.focusedStepIdx = null;
    const ns = treeState.mode === "asc"
      ? getActiveTreeNodes()
      : treeState.mainNodes.filter(n => n.build && (treeState.showWeaponSets || n.build.weaponSet === 0));
    fitNodesInView(ns, 72, smooth);
    updateTreeDirective();
    drawTree();
  }

  function flyToNode(node) {
    if (!node || !liveTreeData) return;
    const isAscNode = node.asc === "Mercenary3";
    if (isAscNode && treeState.mode !== "asc") {
      treeState.mode = "asc";
      document.getElementById("viewAscBtn").classList.add("active");
      document.getElementById("viewMainBtn").classList.remove("active");
      updateTreeDirective();
    } else if (!isAscNode && treeState.mode !== "main") {
      treeState.mode = "main";
      document.getElementById("viewMainBtn").classList.add("active");
      document.getElementById("viewAscBtn").classList.remove("active");
      updateTreeDirective();
    }
    if (node.build && (node.build.weaponSet === 1 || node.build.weaponSet === 2) && !treeState.showWeaponSets) {
      treeState.showWeaponSets = true;
      const wsBtn = document.getElementById("toggleWsBtn");
      wsBtn.classList.add("btn-blue");
      wsBtn.classList.remove("btn-ghost");
      document.getElementById("wsLegendSpan").style.display = "inline";
    }
    treeState.searchHighlight = { key: node.key, until: performance.now() + 6500 };
    spawnRipple(node, "#38bdf8");
    setCameraTarget(node.x, node.y, isAscNode ? 0.28 : 0.34, true);
    drawTree();
  }

  function getNodeState(node) {
    if (node.kind === "classStart" || node.kind === "ascStart") return "start";
    if (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0) {
      const hasInPob = pobImportState.nodes.has(node.key);
      if (!node.build) return hasInPob ? "refund" : "bg";
      if (node.build.isAsc) {
        if (hasInPob) return "allocated";
        return node.build.order <= (state.ascAllocatedCount || 0) + 2 ? "next" : "planned";
      }
      if (node.build.weaponSet === 1) return hasInPob ? "allocated" : (treeState.showWeaponSets ? "ws1" : "bg");
      if (node.build.weaponSet === 2) return hasInPob ? "allocated" : (treeState.showWeaponSets ? "ws2" : "bg");
      if (hasInPob) return "allocated";
      const missingMain = treeState.mainNodes
        .filter(n => n.build && !n.build.isAsc && n.build.weaponSet === 0 && !pobImportState.nodes.has(n.key))
        .sort((a, b) => a.build.order - b.build.order);
      const nextSlice = new Set(missingMain.slice(0, 4).map(n => n.key));
      return nextSlice.has(node.key) ? "next" : "planned";
    }
    if (!node.build) return "bg";
    if (node.build.isAsc) {
      const ascDone = state.ascAllocatedCount || 0;
      if (node.build.order <= ascDone) return "allocated";
      if (node.build.order <= ascDone + 2) return "next";
      return "planned";
    }
    if (node.build.weaponSet === 1) return treeState.showWeaponSets ? "ws1" : "bg";
    if (node.build.weaponSet === 2) return treeState.showWeaponSets ? "ws2" : "bg";
    const allocSet = getAllocatedOrderSet();
    if (allocSet.has(node.build.order)) return "allocated";
    // ONLY highlight the single immediate next unallocated node as "next"; all other unallocated build nodes stay clean PoE 2 Blue "planned"!
    const nextOne = getNextUnallocatedOrders(1);
    if (nextOne.length && node.build.order === nextOne[0]) return "next";
    return "planned";
  }

  function isNodeInStep(node, step) {
    if (!step || !node || !node.build) return false;
    if (treeState.mode === "asc" && !node.build.isAsc) return false;
    if (treeState.mode === "main" && (node.build.isAsc || node.build.weaponSet !== 0)) return false;
    return node.build.order >= step.start && node.build.order <= step.end;
  }

  function isNodeInFocusedStep(node) {
    if (!treeState.focusedStepIdx || !node || !node.build) return false;
    const step = getOrderedSteps().find(s => s.idx === treeState.focusedStepIdx);
    return isNodeInStep(node, step);
  }

  function traceEdgePath(ctxObj, p1, p2, e) {
    ctxObj.moveTo(p1.x, p1.y);
    if (typeof e.cx === "number" && typeof e.cy === "number") {
      const pc = worldToScreen(e.cx, e.cy);
      const mx = (p1.x + p2.x) / 2, my = (p1.y + p2.y) / 2;
      const dx = mx - pc.x, dy = my - pc.y;
      const dLen = Math.hypot(dx, dy);
      const r1 = Math.hypot(p1.x - pc.x, p1.y - pc.y);
      if (dLen > 1 && r1 > 2 && r1 < 1200) {
        ctxObj.quadraticCurveTo(pc.x + (dx / dLen) * r1 * 1.04, pc.y + (dy / dLen) * r1 * 1.04, p2.x, p2.y);
        return;
      }
    }
    ctxObj.lineTo(p2.x, p2.y);
  }

  function drawNodeGlyph(ctxObj, x, y, r, glyph, color) {
    if (r < 5.5) return;
    ctxObj.save();
    ctxObj.strokeStyle = color;
    ctxObj.fillStyle = color;
    ctxObj.lineWidth = Math.max(1.1, r * 0.13);
    ctxObj.lineCap = "round";
    ctxObj.lineJoin = "round";
    const s = r * 0.56;
    ctxObj.beginPath();
    if (glyph === "crest") {
      ctxObj.moveTo(x - s * 0.85, y - s * 0.65); ctxObj.lineTo(x + s * 0.85, y + s * 0.65);
      ctxObj.moveTo(x + s * 0.85, y - s * 0.65); ctxObj.lineTo(x - s * 0.85, y + s * 0.65);
      ctxObj.moveTo(x, y - s * 0.9); ctxObj.lineTo(x, y + s * 0.9);
      ctxObj.stroke();
    } else if (glyph === "crossbow") {
      ctxObj.moveTo(x, y - s); ctxObj.lineTo(x, y + s);
      ctxObj.moveTo(x - s * 0.9, y - s * 0.25);
      ctxObj.quadraticCurveTo(x, y - s * 0.95, x + s * 0.9, y - s * 0.25);
      ctxObj.moveTo(x - s * 0.85, y - s * 0.25); ctxObj.lineTo(x, y + s * 0.35); ctxObj.lineTo(x + s * 0.85, y - s * 0.25);
      ctxObj.stroke();
    } else if (glyph === "leech") {
      // Crisp crimson/gold blood droplet
      ctxObj.moveTo(x, y - s * 0.92);
      ctxObj.bezierCurveTo(x + s * 0.68, y - s * 0.1, x + s * 0.68, y + s * 0.85, x, y + s * 0.85);
      ctxObj.bezierCurveTo(x - s * 0.68, y + s * 0.85, x - s * 0.68, y - s * 0.1, x, y - s * 0.92);
      ctxObj.closePath();
      ctxObj.stroke();
    } else if (glyph === "speed") {
      ctxObj.moveTo(x - s * 0.75, y - s * 0.5); ctxObj.lineTo(x - s * 0.1, y); ctxObj.lineTo(x - s * 0.75, y + s * 0.5);
      ctxObj.moveTo(x + s * 0.05, y - s * 0.5); ctxObj.lineTo(x + s * 0.75, y); ctxObj.lineTo(x + s * 0.05, y + s * 0.5);
      ctxObj.stroke();
    } else if (glyph === "boot") {
      ctxObj.moveTo(x - s * 0.45, y - s * 0.75); ctxObj.lineTo(x - s * 0.45, y + s * 0.65); ctxObj.lineTo(x + s * 0.85, y + s * 0.65);
      ctxObj.lineTo(x + s * 0.65, y + s * 0.15); ctxObj.lineTo(x + s * 0.05, y + s * 0.05); ctxObj.lineTo(x + s * 0.05, y - s * 0.75);
      ctxObj.stroke();
    } else if (glyph === "lightning") {
      ctxObj.moveTo(x + s * 0.2, y - s * 0.9); ctxObj.lineTo(x - s * 0.45, y + s * 0.05); ctxObj.lineTo(x + s * 0.08, y + s * 0.05);
      ctxObj.lineTo(x - s * 0.2, y + s * 0.9); ctxObj.lineTo(x + s * 0.48, y - s * 0.08); ctxObj.lineTo(x - s * 0.06, y - s * 0.08);
      ctxObj.stroke();
    } else if (glyph === "shield") {
      ctxObj.moveTo(x, y - s * 0.85); ctxObj.lineTo(x + s * 0.72, y - s * 0.45); ctxObj.lineTo(x + s * 0.6, y + s * 0.35);
      ctxObj.lineTo(x, y + s * 0.9); ctxObj.lineTo(x - s * 0.6, y + s * 0.35); ctxObj.lineTo(x - s * 0.72, y - s * 0.45);
      ctxObj.closePath(); ctxObj.stroke();
    } else if (glyph === "projectile") {
      ctxObj.moveTo(x - s * 0.75, y + s * 0.75); ctxObj.lineTo(x + s * 0.75, y - s * 0.75);
      ctxObj.moveTo(x + s * 0.15, y - s * 0.75); ctxObj.lineTo(x + s * 0.75, y - s * 0.75); ctxObj.lineTo(x + s * 0.75, y - s * 0.15);
      ctxObj.stroke();
    } else if (glyph === "crit" || glyph === "elemental") {
      ctxObj.moveTo(x, y - s * 0.9); ctxObj.lineTo(x + s * 0.28, y - s * 0.28); ctxObj.lineTo(x + s * 0.9, y);
      ctxObj.lineTo(x + s * 0.28, y + s * 0.28); ctxObj.lineTo(x, y + s * 0.9); ctxObj.lineTo(x - s * 0.28, y + s * 0.28);
      ctxObj.lineTo(x - s * 0.9, y); ctxObj.lineTo(x - s * 0.28, y - s * 0.28); ctxObj.closePath(); ctxObj.stroke();
    } else if (glyph === "jewel") {
      ctxObj.moveTo(x, y - s * 0.7); ctxObj.lineTo(x + s * 0.7, y); ctxObj.lineTo(x, y + s * 0.7); ctxObj.lineTo(x - s * 0.7, y);
      ctxObj.closePath(); ctxObj.stroke();
    } else {
      // Crossed blades / default notable mark
      ctxObj.moveTo(x - s * 0.65, y + s * 0.65); ctxObj.lineTo(x + s * 0.65, y - s * 0.65);
      ctxObj.moveTo(x + s * 0.65, y + s * 0.65); ctxObj.lineTo(x - s * 0.65, y - s * 0.65);
      ctxObj.stroke();
    }
    ctxObj.restore();
  }

  function drawTree() {
    const r = treeWrap.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) return;
    ctx.clearRect(0, 0, r.width, r.height);
    if (!liveTreeData) {
      ctx.fillStyle = "#736859";
      ctx.font = '500 13px "Inter", "Segoe UI", sans-serif';
      ctx.textAlign = "center";
      ctx.fillText("Loading PoE 2 Skill Tree…", r.width / 2, r.height / 2);
      return;
    }

    const nodes = getActiveTreeNodes();
    const visibleKeys = new Set(nodes.map(n => n.key));
    const pulse = 0.5 + 0.5 * Math.sin(treeState.animTime * 3.2);
    const activeStep = treeState.focusedStepIdx
      ? (getOrderedSteps().find(s => s.idx === treeState.focusedStepIdx) || getCurrentActiveStep())
      : getCurrentActiveStep();

    // Hover shortest-path preview when hovering an unallocated build node
    const hoverPathKeys = new Set();
    if (treeState.mode === "main" && treeState.hoverNode && treeState.hoverNode.build &&
        !treeState.hoverNode.build.isAsc && treeState.hoverNode.build.weaponSet === 0 &&
        !getAllocatedOrderSet().has(treeState.hoverNode.build.order)) {
      for (const pn of computePathToAllocateNode(treeState.hoverNode)) hoverPathKeys.add(pn.key);
    }

    // 0. Authentic PoE 2 Constellation Cluster Plates & Brass Orbit Rings
    const isAscMode = treeState.mode === "asc";
    if (Array.isArray(liveTreeData.groups)) {
      ctx.save();
      for (const g of liveTreeData.groups) {
        if (!!g.isAsc !== isAscMode) continue;
        const gc = worldToScreen(g.x, g.y);
        const maxRad = (g.radii && g.radii.length) ? Math.max(...g.radii) * treeState.zoom : 0;
        if (gc.x + maxRad < -80 || gc.x - maxRad > r.width + 80 || gc.y + maxRad < -80 || gc.y - maxRad > r.height + 80) continue;

        // Subtle dark stone cluster core medallion
        if (maxRad >= 14) {
          const coreR = Math.min(maxRad * 0.52, 42 * Math.max(0.5, treeState.zoom * 4.2));
          const cGrad = ctx.createRadialGradient(gc.x, gc.y, coreR * 0.1, gc.x, gc.y, coreR);
          cGrad.addColorStop(0, "rgba(42, 35, 27, 0.42)");
          cGrad.addColorStop(0.75, "rgba(22, 18, 14, 0.28)");
          cGrad.addColorStop(1, "rgba(12, 11, 10, 0)");
          ctx.fillStyle = cGrad;
          ctx.beginPath();
          ctx.arc(gc.x, gc.y, coreR, 0, Math.PI * 2);
          ctx.fill();
        }

        // Thin antique-brass orbit rings
        for (const radW of (g.radii || [])) {
          const radS = radW * treeState.zoom;
          if (radS < 12 || radS > 650) continue;
          ctx.beginPath();
          ctx.arc(gc.x, gc.y, radS, 0, Math.PI * 2);
          ctx.strokeStyle = "rgba(200, 164, 93, 0.085)";
          ctx.lineWidth = 1;
          ctx.stroke();
        }
      }
      ctx.restore();
    }

    // 1. Classify Edges
    const edgeLayers = { bg: [], planned: [], ws1: [], ws2: [], refund: [], next: [], allocated: [] };
    const flowEdges = [];
    for (const e of liveTreeData.edges) {
      if (!visibleKeys.has(e.a) || !visibleKeys.has(e.b)) continue;
      const na = treeState.nodeByKey[e.a], nb = treeState.nodeByKey[e.b];
      if (!na || !nb) continue;
      const sa = getNodeState(na), sb = getNodeState(nb);
      let layer = "bg";
      if ((sa === "refund" && (sb === "refund" || sb === "start" || sb === "allocated")) ||
          (sb === "refund" && (sa === "refund" || sa === "start" || sa === "allocated"))) layer = "refund";
      else if ((sa === "allocated" || sa === "start") && (sb === "allocated" || sb === "start")) layer = "allocated";
      else if ((sa === "next" || sb === "next") && sa !== "bg" && sb !== "bg" && sa !== "refund" && sb !== "refund" &&
        (sa === "allocated" || sb === "allocated" || (sa === "next" && sb === "next") || sa === "start" || sb === "start")) layer = "next";
      else if ((sa === "ws1" || sb === "ws1") && sa !== "bg" && sb !== "bg") layer = "ws1";
      else if ((sa === "ws2" || sb === "ws2") && sa !== "bg" && sb !== "bg") layer = "ws2";
      else if (sa !== "bg" && sb !== "bg" && sa !== "refund" && sb !== "refund") layer = "planned";
      edgeLayers[layer].push({ na, nb, e });

      const inActiveStep = (isNodeInStep(na, activeStep) || sa === "start") && isNodeInStep(nb, activeStep) ||
        (isNodeInStep(nb, activeStep) || sb === "start") && isNodeInStep(na, activeStep);
      if (layer === "next" || (layer === "planned" && inActiveStep)) {
        const ordA = sa === "start" ? 0 : (na.build ? na.build.order : 999);
        const ordB = sb === "start" ? 0 : (nb.build ? nb.build.order : 999);
        const fromN = ordA <= ordB ? na : nb;
        const toN = ordA <= ordB ? nb : na;
        flowEdges.push({ fromN, toN, e, isNext: layer === "next" });
      }
    }

    const edgeStyles = {
      bg:        { color: "rgba(135, 118, 96, 0.20)", width: 1.1 },
      planned:   { color: "rgba(96, 165, 250, 0.54)", width: 2.3, dash: [6, 5] },
      ws1:       { color: "rgba(194, 75, 75, 0.65)", width: 2.2 },
      ws2:       { color: "rgba(116, 148, 204, 0.65)", width: 2.2 },
      refund:    { color: `rgba(194, 75, 75, ${0.72 + pulse * 0.25})`, width: 3.0 },
      next:      { color: "#4ade80", width: 3.0 },
      allocated: { color: "#e5c687", width: 3.4 }
    };

    const zoomLineMul = Math.min(1.35, treeState.zoom * 4.2);
    for (const lname of ["bg", "planned", "ws1", "ws2", "refund", "next", "allocated"]) {
      const list = edgeLayers[lname];
      if (!list.length) continue;
      const st = edgeStyles[lname];
      ctx.save();
      ctx.strokeStyle = st.color;
      ctx.lineWidth = Math.max(1, st.width * zoomLineMul);
      ctx.lineCap = "round";
      if (st.dash) ctx.setLineDash(st.dash);
      ctx.beginPath();
      for (const { na, nb, e } of list) {
        traceEdgePath(ctx, worldToScreen(na.x, na.y), worldToScreen(nb.x, nb.y), e);
      }
      ctx.stroke();
      ctx.restore();
    }

    // 1b. Crisp Highlight Overlay on Active Step Guide Edges
    if (flowEdges.length) {
      ctx.save();
      ctx.lineCap = "round";
      ctx.lineWidth = Math.max(1.4, 2.2 * zoomLineMul);
      for (const isNextPass of [false, true]) {
        const subset = flowEdges.filter(f => f.isNext === isNextPass);
        if (!subset.length) continue;
        ctx.strokeStyle = isNextPass ? "rgba(74, 222, 128, 0.9)" : "rgba(125, 211, 252, 0.62)";
        ctx.beginPath();
        for (const { fromN, toN, e } of subset) {
          traceEdgePath(ctx, worldToScreen(fromN.x, fromN.y), worldToScreen(toN.x, toN.y), e);
        }
        ctx.stroke();
      }
      ctx.restore();
    }

    // 1c. Hover Auto-Path Preview (shows exact prerequisite nodes that 1 click will allocate!)
    if (hoverPathKeys.size) {
      ctx.save();
      ctx.strokeStyle = "rgba(250, 204, 21, 0.88)";
      ctx.lineWidth = Math.max(2.2, 3.2 * zoomLineMul);
      ctx.lineCap = "round";
      ctx.beginPath();
      for (const e of liveTreeData.edges) {
        if (!visibleKeys.has(e.a) || !visibleKeys.has(e.b)) continue;
        const na = treeState.nodeByKey[e.a], nb = treeState.nodeByKey[e.b];
        if (!na || !nb) continue;
        const aIn = hoverPathKeys.has(e.a);
        const bIn = hoverPathKeys.has(e.b);
        if ((aIn && bIn) ||
            (aIn && (getNodeState(nb) === "allocated" || getNodeState(nb) === "start")) ||
            (bIn && (getNodeState(na) === "allocated" || getNodeState(na) === "start"))) {
          traceEdgePath(ctx, worldToScreen(na.x, na.y), worldToScreen(nb.x, nb.y), e);
        }
      }
      ctx.stroke();
      ctx.restore();
    }

    // 2. Handcrafted Metallic Nodes & Vector Glyphs
    const scale = Math.max(0.55, Math.min(1.6, treeState.zoom * 4.5));
    const nowPerf = performance.now();
    const activeSearchKey = (treeState.searchHighlight && nowPerf < treeState.searchHighlight.until)
      ? treeState.searchHighlight.key : null;

    let calloutTargetNode = null;
    for (const n of nodes) {
      const p = worldToScreen(n.x, n.y);
      if (p.x < -70 || p.x > r.width + 70 || p.y < -70 || p.y > r.height + 70) continue;
      const st = getNodeState(n);
      const isHover = treeState.hoverNode && treeState.hoverNode.key === n.key;
      const isFocused = isNodeInFocusedStep(n);
      const isSearchTarget = activeSearchKey && activeSearchKey === n.key;

      if (st === "next") {
        const curOrd = (n.build && n.build.order) || 9999;
        const bestOrd = (calloutTargetNode && calloutTargetNode.build && calloutTargetNode.build.order) || 9999;
        if (!calloutTargetNode || curOrd < bestOrd) calloutTargetNode = n;
      }

      let baseRad = 8;
      if (n.kind === "classStart" || n.kind === "ascStart") baseRad = 22;
      else if (n.kind === "keystone") baseRad = 18.5;
      else if (n.kind === "notable") baseRad = 14.5;
      else if (n.kind === "jewel") baseRad = 13.5;
      const rad = baseRad * scale;

      ctx.save();
      if (isSearchTarget) {
        const ringR = rad + (7 + pulse * 8) * scale;
        ctx.beginPath(); ctx.arc(p.x, p.y, ringR, 0, Math.PI * 2);
        ctx.strokeStyle = `rgba(231, 201, 137, ${0.55 + pulse * 0.45})`;
        ctx.lineWidth = 2.4; ctx.stroke();
      } else if (st === "refund") {
        const halo = rad + (5 + pulse * 6) * scale;
        const grad = ctx.createRadialGradient(p.x, p.y, rad * 0.3, p.x, p.y, halo);
        grad.addColorStop(0, "rgba(194, 75, 75, 0.72)"); grad.addColorStop(1, "rgba(194, 75, 75, 0)");
        ctx.fillStyle = grad; ctx.beginPath(); ctx.arc(p.x, p.y, halo, 0, Math.PI * 2); ctx.fill();
      } else if (st === "next") {
        const halo = rad + 9 * scale;
        const grad = ctx.createRadialGradient(p.x, p.y, rad * 0.3, p.x, p.y, halo);
        grad.addColorStop(0, "rgba(74, 222, 128, 0.78)"); grad.addColorStop(1, "rgba(74, 222, 128, 0)");
        ctx.fillStyle = grad; ctx.beginPath(); ctx.arc(p.x, p.y, halo, 0, Math.PI * 2); ctx.fill();
      } else if (hoverPathKeys.has(n.key)) {
        ctx.beginPath(); ctx.arc(p.x, p.y, rad + 5.5 * scale, 0, Math.PI * 2);
        ctx.strokeStyle = "rgba(250, 204, 21, 0.9)"; ctx.lineWidth = 2.0; ctx.stroke();
      } else if (isFocused && st === "planned") {
        ctx.beginPath(); ctx.arc(p.x, p.y, rad + 4.5 * scale, 0, Math.PI * 2);
        ctx.strokeStyle = "rgba(96, 165, 250, 0.55)"; ctx.lineWidth = 1.6; ctx.stroke();
      } else if (st === "allocated" || st === "start") {
        ctx.beginPath(); ctx.arc(p.x, p.y, rad + (n.kind === "notable" ? 5 : 3) * scale, 0, Math.PI * 2);
        ctx.fillStyle = n.kind === "notable" ? "rgba(200, 164, 93, 0.24)" : "rgba(200, 164, 93, 0.16)";
        ctx.fill();
      }

      // Draw socket frame shape (beveled diamond for Jewel/Keystone, circle for Notable/Small)
      ctx.beginPath();
      if (n.kind === "jewel" || n.kind === "keystone") {
        const kr = n.kind === "keystone" ? rad * 1.08 : rad;
        ctx.moveTo(p.x, p.y - kr); ctx.lineTo(p.x + kr, p.y);
        ctx.lineTo(p.x, p.y + kr); ctx.lineTo(p.x - kr, p.y); ctx.closePath();
      } else {
        ctx.arc(p.x, p.y, rad, 0, Math.PI * 2);
      }

      let glyphCol = "#7d705d";
      if (st === "bg") {
        ctx.fillStyle = isSearchTarget ? "#282016" : "#141210";
        ctx.strokeStyle = isSearchTarget ? "#e7c989" : (isHover ? "#b6a58b" : "#3a3228");
        ctx.lineWidth = isSearchTarget ? 2.4 : (isHover ? 1.6 : 1.15);
        glyphCol = isSearchTarget ? "#e7c989" : "#6b5f4f";
      } else if (st === "start") {
        ctx.fillStyle = "#1f1a13"; ctx.strokeStyle = "#e5c687"; ctx.lineWidth = 2.6;
        glyphCol = "#e5c687";
      } else if (st === "allocated") {
        ctx.fillStyle = n.kind === "notable" ? "#3b2d18" : "#7c602e";
        ctx.strokeStyle = "#f0d494";
        ctx.lineWidth = n.kind === "notable" ? 2.4 : 1.9;
        glyphCol = "#f3dba0";
      } else if (st === "refund") {
        ctx.fillStyle = "#311414"; ctx.strokeStyle = "#d96262"; ctx.lineWidth = 2.5;
        glyphCol = "#f09999";
      } else if (st === "next") {
        ctx.fillStyle = "#143522"; ctx.strokeStyle = "#86efac"; ctx.lineWidth = 2.8;
        glyphCol = "#dcfce7";
      } else if (st === "ws1") {
        ctx.fillStyle = "#2a1515"; ctx.strokeStyle = "#c24b4b"; ctx.lineWidth = 2.0;
        glyphCol = "#e68e8e";
      } else if (st === "ws2") {
        ctx.fillStyle = "#141d2e"; ctx.strokeStyle = "#7494cc"; ctx.lineWidth = 2.0;
        glyphCol = "#a9c4f2";
      } else {
        ctx.fillStyle = n.kind === "notable" ? "#152030" : "#111924";
        ctx.strokeStyle = isHover ? "#93c5fd" : "#60a5fa";
        ctx.lineWidth = n.kind === "notable" ? 2.1 : 1.5;
        glyphCol = "#93c5fd";
      }
      ctx.fill();
      ctx.stroke();

      // Ornate notched brass outer bezel on Notables, Keystones & Class Start
      if (n.kind === "notable" || n.kind === "classStart" || n.kind === "ascStart") {
        const outerR = rad + 3.4 * scale;
        ctx.beginPath();
        ctx.arc(p.x, p.y, outerR, 0, Math.PI * 2);
        ctx.strokeStyle = st === "bg" ? "rgba(96, 82, 62, 0.4)"
          : (st === "next" ? "rgba(134, 239, 172, 0.85)" : (st === "allocated" || st === "start" ? "rgba(231, 201, 137, 0.72)" : "rgba(96, 165, 250, 0.55)"));
        ctx.lineWidth = 1.1;
        ctx.stroke();
        // 4 subtle cardinal brass notches
        if (scale >= 0.72) {
          ctx.beginPath();
          for (const ang of [0, Math.PI / 2, Math.PI, Math.PI * 1.5]) {
            ctx.moveTo(p.x + Math.cos(ang) * (rad + 1 * scale), p.y + Math.sin(ang) * (rad + 1 * scale));
            ctx.lineTo(p.x + Math.cos(ang) * (outerR + 2.2 * scale), p.y + Math.sin(ang) * (outerR + 2.2 * scale));
          }
          ctx.stroke();
        }
      }
      ctx.restore();

      // Vector glyph inside Notable / Keystone / Jewel / Start medallions
      if (n.kind === "notable" || n.kind === "keystone" || n.kind === "jewel" || n.kind === "classStart" || n.kind === "ascStart") {
        drawNodeGlyph(ctx, p.x, p.y, rad, n.glyph || "sword", glyphCol);
      } else if ((st === "next" || (isFocused && st === "planned")) && n.build) {
        ctx.fillStyle = st === "next" ? "#fff2d1" : "#d8be84";
        ctx.font = `600 ${Math.max(8.5, Math.round(9 * scale))}px "JetBrains Mono", Consolas, monospace`;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(String(n.build.order), p.x, p.y + 0.5);
      }

      const showLabel = isSearchTarget ||
        (st === "refund" && (n.kind === "notable" || n.kind === "keystone") && treeState.zoom >= 0.13) ||
        (n.kind === "classStart" || n.kind === "ascStart") ||
        (n.build && st !== "bg" && (n.kind === "notable" || n.kind === "jewel" || n.kind === "keystone") && treeState.zoom >= 0.13);
      if (showLabel) {
        const lbl = n.kind === "classStart" ? "Mercenary Start" : (n.kind === "ascStart" ? "Gemling Start" : n.name);
        ctx.font = `600 ${Math.max(10, Math.round(11 * Math.min(1.2, scale)))}px "Cinzel", "Inter", serif`;
        ctx.textAlign = "center";
        ctx.textBaseline = "top";
        ctx.fillStyle = "rgba(8, 7, 6, 0.92)";
        ctx.fillText(lbl, p.x + 1, p.y + rad + 6);
        ctx.fillStyle = isSearchTarget ? "#f8ecd0"
          : (st === "refund" ? "#e88383" : (st === "next" ? "#86efac" : (st === "allocated" || st === "start" ? "#e7c989" : (st === "ws1" ? "#e88383" : (st === "ws2" ? "#9ab9ee" : "#93c5fd")))));
        ctx.fillText(lbl, p.x, p.y + rad + 5);
      }
    }

    // 2b. Crisp "NEXT: #N <Node>" Engraved Callout Tag beside Single Next Node
    if (calloutTargetNode && treeState.zoom >= 0.12) {
      const cp = worldToScreen(calloutTargetNode.x, calloutTargetNode.y);
      if (cp.x > 40 && cp.x < r.width - 170 && cp.y > 40 && cp.y < r.height - 40) {
        const ordTag = (calloutTargetNode.build && calloutTargetNode.build.order) ? `#${calloutTargetNode.build.order} ` : "";
        const tagText = `NEXT: ${ordTag}${calloutTargetNode.name}`;
        ctx.save();
        ctx.font = '600 11.5px "Inter", "Segoe UI", sans-serif';
        const tw = ctx.measureText(tagText).width;
        const bx = cp.x + (calloutTargetNode.kind === "notable" ? 24 : 18) * scale;
        const by = cp.y - 13;
        const bw = tw + 18, bh = 26;
        ctx.fillStyle = "rgba(13, 28, 19, 0.96)";
        ctx.strokeStyle = "#4ade80";
        ctx.lineWidth = 1.4;
        ctx.beginPath();
        ctx.rect(bx, by, bw, bh);
        ctx.fill();
        ctx.stroke();
        ctx.beginPath();
        ctx.moveTo(cp.x + 14 * scale, cp.y);
        ctx.lineTo(bx, cp.y);
        ctx.strokeStyle = "#4ade80";
        ctx.stroke();
        ctx.fillStyle = "#dcfce7";
        ctx.textAlign = "left";
        ctx.textBaseline = "middle";
        ctx.fillText(tagText, bx + 9, by + bh / 2 + 0.5);
        ctx.restore();
      }
    }

    // 3. Expanding Click Sync Ripples
    if (treeState.ripples.length) {
      const alive = [];
      for (const rp of treeState.ripples) {
        const t = (nowPerf - rp.startTime) / 560;
        if (t >= 1) continue;
        alive.push(rp);
        const ease = 1 - Math.pow(1 - t, 3);
        const p = worldToScreen(rp.x, rp.y);
        const rad = (12 + ease * 34) * scale;
        ctx.save();
        ctx.beginPath();
        ctx.arc(p.x, p.y, rad, 0, Math.PI * 2);
        ctx.strokeStyle = rp.color;
        ctx.globalAlpha = (1 - t) * 0.85;
        ctx.lineWidth = Math.max(1.2, (2.6 - t * 1.4));
        ctx.stroke();
        ctx.restore();
      }
      treeState.ripples = alive;
    }

    // 4. Subtle "← Go left (blue line)" Directional Cue near Mercenary Start
    if (treeState.mode === "main" && liveTreeData.mercStartKey && treeState.nodeByKey[liveTreeData.mercStartKey] && treeState.zoom >= 0.14) {
      const ms = treeState.nodeByKey[liveTreeData.mercStartKey];
      const mp = worldToScreen(ms.x - 360, ms.y + 150);
      if (mp.x > 0 && mp.x < r.width && mp.y > 0 && mp.y < r.height) {
        ctx.save();
        const cueText = "← Go left (blue line)";
        ctx.font = '600 11.5px "Segoe UI", system-ui, sans-serif';
        const tw = ctx.measureText(cueText).width;
        const bx = mp.x - tw - 16, by = mp.y - 12, bw = tw + 16, bh = 24;
        ctx.fillStyle = "rgba(17, 20, 29, 0.82)";
        ctx.strokeStyle = "rgba(56, 189, 248, 0.4)";
        ctx.lineWidth = 1;
        ctx.beginPath();
        if (ctx.roundRect) ctx.roundRect(bx, by, bw, bh, 6);
        else ctx.rect(bx, by, bw, bh);
        ctx.fill();
        ctx.stroke();
        ctx.textAlign = "right";
        ctx.textBaseline = "middle";
        ctx.fillStyle = "#7dd3fc";
        ctx.fillText(cueText, mp.x - 8, mp.y);
        ctx.restore();
      }
    }
  }

  // =========================================================================
  // SKILL TREE DIRECTIVE, PROGRESS BAR & STEP ROADMAP
  // =========================================================================
  function updateTreeDirective() {
    const earnedEl = document.getElementById("earnedSummary");
    const budgetEl = document.getElementById("ptBudgetLine");
    const pillEl = document.getElementById("unspentPill");
    const badgeEl = document.getElementById("allocCountBadge");
    const dirEl = document.getElementById("treeNextDirective");
    const listEl = document.getElementById("roadmapList");
    const roadLbl = document.getElementById("roadmapLabel");
    const progLbl = document.getElementById("stepProgressLabel");
    const progPct = document.getElementById("stepProgressPct");
    const progFill = document.getElementById("stepProgressFill");
    if (!dirEl) return;

    const { lvlPts, qPts, total, wsPts } = getTotalEarnedPoints();
    const isAsc = treeState.mode === "asc";
    const alloc = isAsc ? (state.ascAllocatedCount || 0) : getAllocatedCount();
    const maxPts = isAsc ? 8 : total;
    const unspent = Math.max(0, maxPts - alloc);

    if (isAsc) {
      earnedEl.textContent = "Gemling Ascendancy";
      budgetEl.textContent = "4 Trials · 8 Ascendancy Points";
      badgeEl.textContent = `${alloc} / 8`;
      pillEl.className = "pill pill-blue num";
      pillEl.textContent = `${Math.max(0, 8 - alloc)} left`;
      roadLbl.textContent = "Ascendancy Trials (4)";
    } else {
      earnedEl.textContent = `${total} Earned`;
      budgetEl.textContent = `${lvlPts} lvl + ${qPts} quest${wsPts ? ` · ${wsPts} wep set` : ""}`;
      badgeEl.textContent = `${alloc} / ${total}`;
      pillEl.className = unspent > 0 ? "pill pill-green num" : "pill num";
      pillEl.textContent = unspent > 0 ? `${unspent} ready` : "All spent";
      roadLbl.textContent = "Build Route (13 Steps)";
      if (lastEarnedRendered !== null && lastEarnedRendered !== total) pulseElement(earnedEl);
      if (lastAllocRendered !== null && lastAllocRendered !== alloc) pulseElement(badgeEl);
      lastEarnedRendered = total;
      lastAllocRendered = alloc;
    }

    // Compute Main Tree step progress for HUD overlay even while browsing Ascendancy
    const mainAlloc = getAllocatedCount();
    const mainCurStep = getCurrentActiveStep("main");
    const mainAllDone = mainAlloc >= 94;
    const mainComp = getStepCompletion(mainCurStep, "main");
    latestStepPct = mainAllDone ? 100 : Math.round((mainComp.done / mainComp.total) * 100);
    latestStepLabel = mainAllDone
      ? "Build Complete (94/94)"
      : `Step ${mainCurStep.idx}/${MAIN_TREE_STEPS.length} · ${mainComp.done}/${mainComp.total}`;

    const steps = getOrderedSteps();
    const curStep = getCurrentActiveStep();
    const allComplete = isAsc ? alloc >= 8 : alloc >= 94;
    const curComp = getStepCompletion(curStep, treeState.mode);
    const curPct = allComplete ? 100 : Math.round((curComp.done / curComp.total) * 100);

    if (progLbl) {
      progLbl.textContent = allComplete
        ? (isAsc ? "All 4 Trials Complete (8/8)" : "All 13 Steps Complete (94/94)")
        : `Step ${curStep.idx} of ${steps.length} · ${curComp.done}/${curComp.total} pts`;
    }
    if (progPct) progPct.textContent = `${curPct}%`;
    if (progFill) progFill.style.width = `${curPct}%`;

    const mainUnspent = Math.max(0, total - mainAlloc);
    latestPassiveHint = mainAllDone
      ? "All 94 core build passives allocated!"
      : (mainUnspent > 0
        ? `Step ${mainCurStep.idx} (${mainUnspent} pt${mainUnspent > 1 ? "s" : ""}): ${mainCurStep.dir} → ${mainCurStep.title}`
        : `Next (Step ${mainCurStep.idx}): ${mainCurStep.dir} → ${mainCurStep.title}`);

    if (!liveTreeData || !treeState.mainNodes.length) {
      dirEl.innerHTML = `<div class="muted">Loading PoE 2 tree...</div>`;
      return;
    }

    const ptsLeftInStep = Math.max(0, curComp.total - curComp.done);
    dirEl.innerHTML = `
      <div class="step-meta-row">
        <span class="step-kicker">Step ${curStep.idx} of ${steps.length} · Points ${curStep.start}–${curStep.end}</span>
        <span class="pill ${allComplete ? "pill-green" : "pill-blue"}">${allComplete ? "Complete" : escHtml(curStep.lvl)}</span>
      </div>
      <div class="step-title"><span class="dir-tag">${escHtml(curStep.dir)}</span>${escHtml(curStep.title)}</div>
      <div class="step-benefit">${escHtml(curStep.benefit)}</div>
      <div class="step-hint">${escHtml(curStep.hint)}</div>
      ${curStep.hasAttr ? `<div class="step-attr">Attribute travel nodes: pick +5 Dexterity (or +5 Strength for gear).</div>` : ""}
      <div class="step-actions">
        <button id="heroMarkStepBtn" class="btn btn-primary" style="flex:1;" type="button" ${allComplete ? "disabled" : ""}>${allComplete ? "All Steps Complete" : `Mark Step ${curStep.idx} Done (${ptsLeftInStep} pt${ptsLeftInStep === 1 ? "" : "s"})`}</button>
        <button id="heroShowStepBtn" class="btn" type="button">Focus</button>
      </div>
    `;

    const hs = document.getElementById("heroShowStepBtn");
    if (hs) hs.onclick = () => focusStep(curStep, true);
    const hm = document.getElementById("heroMarkStepBtn");
    if (hm && !allComplete) hm.onclick = () => markStepDone(curStep);

    listEl.innerHTML = steps.map(s => {
      const comp = getStepCompletion(s, treeState.mode);
      const done = comp.complete;
      const partial = !done && comp.done > 0;
      const isCur = !allComplete && s.idx === curStep.idx;
      const isFoc = treeState.focusedStepIdx === s.idx;
      return `<div class="road-row ${done ? "done" : ""} ${isCur ? "current" : ""} ${isFoc ? "focused" : ""}" data-step-idx="${s.idx}">
        <button class="road-badge road-toggle num" type="button" data-toggle-step="${s.idx}" title="Click to toggle Step ${s.idx} done/undone independently">${done ? "✓" : s.idx}</button>
        <div class="road-info">
          <div class="road-name">${escHtml(s.title)}</div>
          <div class="road-dir">${escHtml(s.dir)} · ${escHtml(s.lvl)}${partial ? ` · ${comp.done}/${comp.total}` : ""}</div>
        </div>
        <div class="road-pts">${s.start}–${s.end}</div>
      </div>`;
    }).join("");

    listEl.querySelectorAll(".road-toggle").forEach(btn => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        const st = steps.find(s => s.idx === Number(btn.dataset.toggleStep));
        if (st) toggleStepAllocated(st);
      };
    });

    listEl.querySelectorAll(".road-row").forEach(row => {
      row.onclick = () => {
        const st = steps.find(s => s.idx === Number(row.dataset.stepIdx));
        if (st) focusStep(st, true);
      };
      row.onmouseenter = () => {
        hoveredRoadmapStepIdx = Number(row.dataset.stepIdx);
        renderTreeStats();
      };
      row.onmouseleave = () => {
        hoveredRoadmapStepIdx = null;
        renderTreeStats();
      };
    });

    renderTreeStats();
    renderPobDiff();
  }

  // =========================================================================
  // LIVE PASSIVE TREE STAT TOTALS + HOVER DELTAS + POB2 TREE DIFF
  // =========================================================================
  function tallyNodesStats(nodeList) {
    const t = {
      attackSpeed: 0, skillSpeed: 0, reloadSpeed: 0, crossbowDmg: 0,
      elePen: 0, moveSpeed: 0, movePenaltyRed: 0, armourEva: 0,
      boltSpeed: 0, attrPoints: 0, instantReload: 0, freeAmmo: 0
    };
    for (const n of nodeList) {
      for (const s of (n.stats || [])) {
        let m;
        if ((m = s.match(/(\d+)%\s+increased Attack Speed/i))) t.attackSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Skill Speed/i))) t.skillSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Crossbow Reload speed/i))) t.reloadSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased (?:Damage with Crossbows|Projectile Damage|Elemental Damage with Attacks|Attack Damage|Physical Damage)/i))) t.crossbowDmg += Number(m[1]);
        if ((m = s.match(/Penetrates (\d+)%.*Resistance/i))) t.elePen += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Movement Speed/i))) t.moveSpeed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+reduced Movement Speed Penalty/i))) t.movePenaltyRed += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased (?:Armour and Evasion|Evasion Rating)/i))) t.armourEva += Number(m[1]);
        if ((m = s.match(/(\d+)%\s+increased Bolt Speed/i))) t.boltSpeed += Number(m[1]);
        if (/(\+5 to any Attribute)/i.test(s)) t.attrPoints += 5;
        if (/immediate/i.test(s) && /Reload/i.test(s)) t.instantReload = 30;
        if (/not[\s\r\n]+expend Ammunition/i.test(s)) t.freeAmmo = 30;
      }
    }
    return t;
  }

  function getAllocatedNodeList() {
    if (!liveTreeData) return [];
    if (pobImportState && pobImportState.nodes && pobImportState.nodes.size > 0) {
      return liveTreeData.nodes.filter(n => pobImportState.nodes.has(n.key));
    }
    const allocSet = getAllocatedOrderSet();
    const ascAlloc = state.ascAllocatedCount || 0;
    return liveTreeData.nodes.filter(n =>
      n.build && (
        (n.build.isAsc && n.build.order <= ascAlloc) ||
        (!n.build.isAsc && n.build.weaponSet === 0 && allocSet.has(n.build.order))
      )
    );
  }

  function computeCurrentTreeStats() {
    return tallyNodesStats(getAllocatedNodeList());
  }

  function renderTreeStats() {
    const grid = document.getElementById("treeStatsGrid");
    const bisEl = document.getElementById("bisAnointStrip");
    if (!grid || !liveTreeData) return;

    const base = computeCurrentTreeStats();
    let delta = null;
    if (hoveredRoadmapStepIdx && treeState.mode === "main") {
      const step = MAIN_TREE_STEPS.find(s => s.idx === hoveredRoadmapStepIdx);
      const allocSet = getAllocatedOrderSet();
      if (step && !getStepCompletion(step, "main").complete) {
        const futureNodes = treeState.mainNodes.filter(n =>
          n.build && !n.build.isAsc && n.build.weaponSet === 0 &&
          !allocSet.has(n.build.order) && n.build.order >= step.start && n.build.order <= step.end
        );
        delta = tallyNodesStats(futureNodes);
      }
    }
    const dTag = (v, suf = "%") => (delta && v > 0) ? `<span class="tstat-delta">+${v}${suf}</span>` : "";
    const speedTot = base.attackSpeed + base.skillSpeed;
    const speedDelta = delta ? (delta.attackSpeed + delta.skillSpeed) : 0;

    grid.innerHTML = `
      <div class="tstat-row"><span class="tstat-lbl">Attack / Skill Speed</span><span class="tstat-val">+${speedTot}%${dTag(speedDelta)}</span></div>
      <div class="tstat-row"><span class="tstat-lbl">Crossbow Reload</span><span class="tstat-val">+${base.reloadSpeed}%${dTag(delta ? delta.reloadSpeed : 0)}</span></div>
      <div class="tstat-row"><span class="tstat-lbl">Crossbow / Ele Dmg</span><span class="tstat-val">+${base.crossbowDmg}%${dTag(delta ? delta.crossbowDmg : 0)}</span></div>
      <div class="tstat-row"><span class="tstat-lbl">Move / Strafe Speed</span><span class="tstat-val">+${base.moveSpeed}%${base.movePenaltyRed ? ` · -${base.movePenaltyRed}%` : ""}${dTag(delta ? delta.moveSpeed : 0)}</span></div>
      <div class="tstat-row"><span class="tstat-lbl">Armour &amp; Evasion</span><span class="tstat-val">+${base.armourEva}%${dTag(delta ? delta.armourEva : 0)}</span></div>
      <div class="tstat-row"><span class="tstat-lbl">Ele Pen · Attributes</span><span class="tstat-val">${base.elePen}% · +${base.attrPoints}${dTag(delta ? delta.attrPoints : 0, "")}</span></div>
    `;

    if (bisEl) {
      const bis = liveTreeData.bisAnoint;
      const icons = window.ARC_ICONS;
      if (bis && bis.name) {
        const vials = (bis.recipe || []).map(r => icons ? icons.vial(r) : "").join("");
        bisEl.innerHTML = `
          <div class="anoint-vials-row" title="${escHtml(((bis.stats || [])[0] || "") + " — " + (bis.recipe || []).join(" · "))}">
            ${vials}
            <div class="anoint-desc">
              <div style="display:flex;justify-content:space-between;align-items:baseline;gap:6px;">
                <span class="anoint-lbl">ANOINT</span>
                <span class="anoint-name">${escHtml(bis.name)}</span>
              </div>
              <div class="dim" style="font-size:10px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${escHtml((bis.recipe || []).join(" · "))}</div>
            </div>
          </div>
        `;
      } else {
        bisEl.innerHTML = `<div class="anoint-footer-hdr"><span class="anoint-lbl">ANOINT</span><span class="anoint-name">Falcon Technique</span></div>`;
      }
    }
  }

  function applyPobImportData(data) {
    if (!data || !Array.isArray(data.nodes) || !data.nodes.length) {
      pobImportState = null;
    } else {
      pobImportState = {
        nodes: new Set(data.nodes.map(String)),
        nodeNames: data.nodeNames || {},
        level: Number(data.level) || 0,
        className: data.className || "",
        ascendClassName: data.ascendClassName || "",
        specTitle: data.specTitle || ""
      };
    }
    renderPobDiff();
    updateTreeDirective();
    drawTree();
    renderGear();
  }

  function renderPobDiff() {
    const sumEl = document.getElementById("pobDiffSummary");
    const clrBtn = document.getElementById("clearPobDiffBtn");
    const refLeg = document.getElementById("refundLegendSpan");
    const tabBtn = document.getElementById("togglePobDiffBtn");
    if (!sumEl) return;

    if (!pobImportState || !pobImportState.nodes || pobImportState.nodes.size === 0) {
      if (clrBtn) clrBtn.style.display = "none";
      if (refLeg) refLeg.style.display = "none";
      if (tabBtn) tabBtn.textContent = "PoB2 Diff";
      sumEl.innerHTML = "";
      return;
    }

    if (clrBtn) clrBtn.style.display = "inline-flex";
    const startKeys = new Set([liveTreeData && liveTreeData.mercStartKey, liveTreeData && liveTreeData.gemlingStartKey].filter(Boolean));
    const buildKeys = new Set((liveTreeData ? liveTreeData.nodes : []).filter(n => n.build).map(n => n.key));

    const matched = [];
    const refunds = [];
    for (const nk of pobImportState.nodes) {
      if (startKeys.has(nk)) continue;
      if (buildKeys.has(nk)) matched.push(nk);
      else refunds.push(nk);
    }

    if (refLeg) refLeg.style.display = refunds.length ? "inline" : "none";
    if (tabBtn) tabBtn.textContent = `PoB2 Diff (${refunds.length ? `${refunds.length} refund` : "✓"})`;

    const refundChips = refunds.map(nk => {
      const nObj = treeState.nodeByKey[nk];
      const nm = (nObj && nObj.name) || pobImportState.nodeNames[nk] || `Node #${nk}`;
      return `<span class="refund-chip" data-refund-key="${escHtml(nk)}" title="${nObj ? "Click to locate on tree" : "Off-sector node"}">${escHtml(nm)}</span>`;
    }).join("");

    sumEl.innerHTML = `
      <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
        <span class="pill pill-amber pill-xs num">${matched.length} Matched</span>
        <span class="pill ${refunds.length ? "pill-red" : "pill-green"} pill-xs num">${refunds.length} To Refund</span>
        ${pobImportState.level ? `<span class="dim" style="font-size:11px;">Lvl ${pobImportState.level} ${escHtml(pobImportState.ascendClassName || pobImportState.className)}</span>` : ""}
      </div>
      ${refunds.length ? `<div style="margin-top:6px;font-size:11px;color:#fecaca;"><b>Refund at The Hooded One:</b></div><div class="refund-list">${refundChips}</div>` : `<div style="margin-top:6px;font-size:11.5px;color:var(--green);">100% on-path! Zero off-build nodes to refund.</div>`}
    `;

    sumEl.querySelectorAll(".refund-chip").forEach(ch => {
      ch.onclick = () => {
        const target = treeState.nodeByKey[ch.dataset.refundKey];
        if (target) flyToNode(target);
        else showToast(`${ch.textContent} is outside the Mercenary/Ranger sector — search it in PoE 2's passive search bar.`);
      };
    });
  }

  function toggleStepAllocated(step) {
    if (treeState.mode === "asc") {
      const comp = getStepCompletion(step, "asc");
      state.ascAllocatedCount = comp.complete ? Math.max(0, step.start - 1) : Math.min(8, step.end);
      saveState(); updateTreeDirective(); drawTree(); renderGear(); syncHud();
      showToast(`Ascendancy synced to ${state.ascAllocatedCount}/8`);
      return;
    }
    const s = getAllocatedOrderSet();
    const comp = getStepCompletion(step, "main");
    for (let o = step.start; o <= step.end; o++) {
      if (comp.complete) s.delete(o);
      else s.add(o);
    }
    setAllocatedOrderSet(s);
    const stepNodes = getStepNodes(step);
    const lastNode = stepNodes.length ? stepNodes[stepNodes.length - 1] : null;
    if (lastNode) spawnRipple(lastNode, comp.complete ? "#38bdf8" : "#f5b942");
    saveState(); updateTreeDirective(); drawTree(); renderGear(); syncHud();
    showToast(comp.complete
      ? `Unchecked Step ${step.idx} (${step.title}) · ${state.allocatedCount} spent`
      : `Marked Step ${step.idx} (${step.title}) done · ${state.allocatedCount} spent`);
  }

  function markStepDone(step) {
    const endOrder = step.end;
    const stepNodes = getStepNodes(step);
    const lastNode = stepNodes.length ? stepNodes[stepNodes.length - 1] : null;
    if (lastNode) spawnRipple(lastNode, "#f5b942");

    if (treeState.mode === "asc") {
      state.ascAllocatedCount = Math.max(0, Math.min(8, endOrder));
      saveState(); updateTreeDirective(); drawTree(); renderGear(); syncHud();
      showToast(`Ascendancy synced to ${state.ascAllocatedCount}/8`);
    } else {
      const s = getAllocatedOrderSet();
      for (let o = step.start; o <= step.end; o++) s.add(o);
      setAllocatedOrderSet(s);
      saveState();
      const nextSt = getCurrentActiveStep("main");
      if (nextSt) focusStep(nextSt, true);
      else { updateTreeDirective(); drawTree(); }
      renderGear();
      syncHud();
      showToast(`Marked Step ${step.idx} (${step.title}) done · ${state.allocatedCount} spent`);
    }
  }

  // =========================================================================
  // LIVE TREE NODE SEARCH
  // =========================================================================
  const searchInput = document.getElementById("treeSearchInput");
  const searchResultsEl = document.getElementById("treeSearchResults");
  const searchClearBtn = document.getElementById("treeSearchClear");
  const searchKbd = document.getElementById("treeSearchKbd");
  let searchMatches = [];
  let searchSelIdx = -1;

  function searchTreeNodes(query) {
    if (!liveTreeData || !liveTreeData.nodes) return [];
    const q = query.trim().toLowerCase();
    if (!q) return [];
    const tokens = q.split(/\s+/).filter(Boolean);
    const scored = [];
    for (const n of liveTreeData.nodes) {
      if (!n.name) continue;
      const nameLow = n.name.toLowerCase();
      const statsStr = (n.stats || []).join(" ").toLowerCase();
      const noteLow = (n.build && n.build.note) ? n.build.note.toLowerCase() : "";
      const hay = `${nameLow} ${statsStr} ${noteLow}`;
      if (!tokens.every(t => hay.includes(t))) continue;

      let score = 0;
      if (nameLow === q) score += 200;
      else if (nameLow.startsWith(q)) score += 120;
      else if (nameLow.includes(q)) score += 75;
      if (n.build) score += 60;
      if (n.kind === "keystone") score += 45;
      else if (n.kind === "notable") score += 35;
      else if (n.kind === "jewel") score += 20;
      if (statsStr.includes(q)) score += 25;
      scored.push({ node: n, score });
    }
    scored.sort((a, b) => b.score - a.score || (a.node.name || "").localeCompare(b.node.name || ""));
    return scored.slice(0, 10).map(s => s.node);
  }

  function renderSearchDropdown() {
    const q = searchInput.value.trim();
    searchClearBtn.style.display = q ? "inline-block" : "none";
    searchKbd.style.display = q ? "none" : "inline-block";
    if (!q) {
      searchResultsEl.style.display = "none";
      searchMatches = [];
      searchSelIdx = -1;
      return;
    }
    searchMatches = searchTreeNodes(q);
    if (!searchMatches.length) {
      searchResultsEl.innerHTML = `<div class="search-empty">No matching passive nodes found</div>`;
      searchResultsEl.style.display = "block";
      searchSelIdx = -1;
      return;
    }
    if (searchSelIdx < 0 || searchSelIdx >= searchMatches.length) searchSelIdx = 0;
    searchResultsEl.innerHTML = searchMatches.map((n, i) => {
      let badge = "";
      if (n.build) {
        if (n.build.isAsc) badge = `<span class="pill pill-green pill-xs">Asc #${n.build.order}</span>`;
        else if (n.build.weaponSet === 1) badge = `<span class="pill pill-red pill-xs">Set I #${n.build.order}</span>`;
        else if (n.build.weaponSet === 2) badge = `<span class="pill pill-blue pill-xs">Set II #${n.build.order}</span>`;
        else badge = `<span class="pill pill-blue pill-xs">Build #${n.build.order}</span>`;
      } else if (n.kind === "keystone") badge = `<span class="pill pill-amber pill-xs">Keystone</span>`;
      else if (n.kind === "notable") badge = `<span class="pill pill-xs">Notable</span>`;
      else if (n.kind === "jewel") badge = `<span class="pill pill-xs">Jewel</span>`;
      const statPreview = (n.stats && n.stats.length) ? n.stats[0].replace(/\n/g, " ") : (n.build && n.build.note ? n.build.note : "Passive Node");
      return `<div class="search-item ${i === searchSelIdx ? "selected" : ""}" data-sidx="${i}" role="option">
        <div class="search-item-top">
          <span class="search-item-name">${escHtml(n.name)}</span>
          ${badge}
        </div>
        <div class="search-item-stat">${escHtml(statPreview)}</div>
      </div>`;
    }).join("");
    searchResultsEl.style.display = "block";

    searchResultsEl.querySelectorAll(".search-item").forEach(el => {
      el.onmousedown = (e) => {
        e.preventDefault();
        const node = searchMatches[Number(el.dataset.sidx)];
        if (node) {
          flyToNode(node);
          searchResultsEl.style.display = "none";
          searchInput.blur();
        }
      };
    });
  }

  function clearTreeSearch() {
    searchInput.value = "";
    searchResultsEl.style.display = "none";
    searchClearBtn.style.display = "none";
    searchKbd.style.display = "inline-block";
    searchMatches = [];
    searchSelIdx = -1;
    treeState.searchHighlight = null;
    drawTree();
  }

  searchInput.addEventListener("input", () => { searchSelIdx = 0; renderSearchDropdown(); });
  searchInput.addEventListener("focus", () => { if (searchInput.value.trim()) renderSearchDropdown(); });
  searchInput.addEventListener("blur", () => { setTimeout(() => { searchResultsEl.style.display = "none"; }, 120); });
  searchInput.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown") {
      if (!searchMatches.length) return;
      e.preventDefault();
      searchSelIdx = (searchSelIdx + 1) % searchMatches.length;
      renderSearchDropdown();
    } else if (e.key === "ArrowUp") {
      if (!searchMatches.length) return;
      e.preventDefault();
      searchSelIdx = (searchSelIdx - 1 + searchMatches.length) % searchMatches.length;
      renderSearchDropdown();
    } else if (e.key === "Enter") {
      if (searchMatches.length) {
        e.preventDefault();
        const target = searchMatches[Math.max(0, searchSelIdx)];
        if (target) {
          flyToNode(target);
          searchResultsEl.style.display = "none";
          searchInput.blur();
        }
      }
    } else if (e.key === "Escape") {
      e.preventDefault();
      clearTreeSearch();
      searchInput.blur();
    }
  });
  searchClearBtn.onclick = () => { clearTreeSearch(); searchInput.focus(); };

  // =========================================================================
  // CANVAS POINTER INTERACTION & SPRING ANIMATION LOOP
  // =========================================================================
  function findNodeAtScreen(sx, sy) {
    const nodes = getActiveTreeNodes();
    const scale = Math.max(0.55, Math.min(1.6, treeState.zoom * 4.5));
    let best = null, bestDist = Infinity;
    for (const n of nodes) {
      const p = worldToScreen(n.x, n.y);
      const rHit = (n.kind === "notable" || n.kind === "keystone" ? 18 : 13) * scale + 4;
      const d = Math.hypot(sx - p.x, sy - p.y);
      if (d <= rHit && d < bestDist) { best = n; bestDist = d; }
    }
    return best;
  }

  function showNodeTooltip(node, clientX, clientY) {
    const tt = document.getElementById("nodeTooltip");
    if (!node) { tt.style.display = "none"; return; }
    document.getElementById("ttHdr").textContent = node.kind === "classStart" ? "Mercenary Start" : node.name;
    const statsHtml = (node.stats || []).map(s => `<div class="tt-stat">${escHtml(s)}</div>`).join("");
    let meta = "";
    const nState = getNodeState(node);
    if (nState === "refund") {
      meta += `<div class="tt-refund">OFF-PATH (PoB2) — Refund at The Hooded One</div>`;
    }
    if (node.recipe && node.recipe.length) {
      meta += `<div class="tt-anoint"><b>Amulet Anoint:</b> ${escHtml(node.recipe.join(" + "))}</div>`;
    }
    if (node.build) {
      const tag = node.build.isAsc ? `Gemling Ascendancy #${node.build.order}`
        : (node.build.weaponSet === 1 ? `Weapon Set I (Rapid Shot) #${node.build.order}`
        : (node.build.weaponSet === 2 ? `Weapon Set II (Shockburst) #${node.build.order}`
        : `Point #${node.build.order} · Level ${node.build.minLevel}+`));
      meta += `<div class="tt-note"><b>${tag}</b>${node.build.note ? `<div style="color:var(--text-2);margin-top:2px;">${escHtml(node.build.note)}</div>` : ""}</div>`;
      if (!node.build.isAsc && node.build.weaponSet === 0) {
        const isAlloc = getAllocatedOrderSet().has(node.build.order);
        if (isAlloc) {
          meta += `<div class="tt-hint">Click to unallocate (auto-prunes disconnected branch)</div>`;
        } else {
          const path = computePathToAllocateNode(node);
          const extra = Math.max(0, path.length - 1);
          meta += `<div class="tt-hint">Click to allocate${extra > 0 ? ` (+${extra} path node${extra > 1 ? "s" : ""} automatically)` : ` (#${node.build.order})`}</div>`;
        }
      } else if (node.build.isAsc) {
        meta += `<div class="tt-hint">Click to mark Ascendancy spent up to #${node.build.order}</div>`;
      }
    }
    document.getElementById("ttBody").innerHTML = (statsHtml || `<div class="dim">Passive Node</div>`) + meta;
    tt.style.display = "block";
    const pad = 16;
    let left = clientX + pad, top = clientY + pad;
    if (left + tt.offsetWidth > window.innerWidth - 10) left = clientX - tt.offsetWidth - pad;
    if (top + tt.offsetHeight > window.innerHeight - 10) top = clientY - tt.offsetHeight - pad;
    tt.style.left = Math.max(8, left) + "px";
    tt.style.top = Math.max(8, top) + "px";
  }

  treeWrap.addEventListener("mousedown", (e) => {
    if (e.target !== canvas) return;
    treeState.lerping = false;
    treeState.velX = treeState.velY = treeState.velZ = 0;
    treeState.dragging = true;
    treeState.dragMoved = false;
    treeState.dragStartX = e.clientX;
    treeState.dragStartY = e.clientY;
    treeState.camStartX = treeState.camX;
    treeState.camStartY = treeState.camY;
    treeWrap.classList.add("dragging");
  });

  window.addEventListener("mousemove", (e) => {
    if (treeState.dragging) {
      const dx = e.clientX - treeState.dragStartX, dy = e.clientY - treeState.dragStartY;
      if (Math.hypot(dx, dy) > 4) treeState.dragMoved = true;
      treeState.camX = treeState.camStartX - dx / treeState.zoom;
      treeState.camY = treeState.camStartY - dy / treeState.zoom;
      showNodeTooltip(null);
      drawTree();
      return;
    }
    if (e.target === canvas) {
      const r = canvas.getBoundingClientRect();
      const hit = findNodeAtScreen(e.clientX - r.left, e.clientY - r.top);
      if (hit !== treeState.hoverNode) { treeState.hoverNode = hit; drawTree(); }
      showNodeTooltip(hit, e.clientX, e.clientY);
    } else {
      showNodeTooltip(null);
    }
  });

  window.addEventListener("mouseup", (e) => {
    if (!treeState.dragging) return;
    treeState.dragging = false;
    treeWrap.classList.remove("dragging");
    if (!treeState.dragMoved && e.target === canvas) {
      const r = canvas.getBoundingClientRect();
      const hit = findNodeAtScreen(e.clientX - r.left, e.clientY - r.top);
      if (hit && hit.build) {
        if (hit.build.isAsc) {
          const togglingOff = state.ascAllocatedCount === hit.build.order;
          state.ascAllocatedCount = togglingOff ? Math.max(0, hit.build.order - 1) : hit.build.order;
          spawnRipple(hit, togglingOff ? "#38bdf8" : "#f5b942");
          saveState(); updateTreeDirective(); drawTree(); renderGear(); syncHud();
          showToast(`Ascendancy synced to ${state.ascAllocatedCount}/8`);
        } else if (hit.build.weaponSet === 0) {
          const s = getAllocatedOrderSet();
          const togglingOff = s.has(hit.build.order);
          if (togglingOff) {
            const beforeCount = s.size;
            s.delete(hit.build.order);
            const pruned = pruneDisconnectedAllocatedOrders(s);
            const removedCount = beforeCount - pruned.size;
            setAllocatedOrderSet(pruned);
            spawnRipple(hit, "#38bdf8");
            saveState(); updateTreeDirective(); drawTree(); renderGear(); syncHud();
            showToast(`Removed ${hit.name}${removedCount > 1 ? ` (+${removedCount - 1} disconnected)` : ""} · ${state.allocatedCount} spent`);
          } else {
            const path = computePathToAllocateNode(hit);
            for (const pn of path) {
              if (pn.build) s.add(pn.build.order);
            }
            setAllocatedOrderSet(s);
            spawnRipple(hit, "#f5b942");
            saveState(); updateTreeDirective(); drawTree(); renderGear(); syncHud();
            showToast(`Allocated ${hit.name}${path.length > 1 ? ` (+${path.length - 1} path nodes)` : ""} · ${state.allocatedCount} spent`);
          }
        }
      }
    }
  });

  treeWrap.addEventListener("wheel", (e) => {
    e.preventDefault();
    treeState.lerping = false;
    treeState.velX = treeState.velY = treeState.velZ = 0;
    const r = canvas.getBoundingClientRect();
    const before = screenToWorld(e.clientX - r.left, e.clientY - r.top);
    const factor = e.deltaY < 0 ? 1.15 : 0.87;
    treeState.zoom = Math.max(0.05, Math.min(0.85, treeState.zoom * factor));
    const after = screenToWorld(e.clientX - r.left, e.clientY - r.top);
    treeState.camX += (before.x - after.x);
    treeState.camY += (before.y - after.y);
    drawTree();
  }, { passive: false });

  let animRafId = 0;
  function needsActiveAnimation() {
    if (document.hidden || state.activeTab !== "tree" || !liveTreeData) return false;
    const nowPerf = performance.now();
    const hasSearch = !!(treeState.searchHighlight && nowPerf < treeState.searchHighlight.until);
    return !!(treeState.lerping || treeState.ripples.length > 0 || hasSearch);
  }
  function ensureAnimLoop() {
    if (!animRafId && needsActiveAnimation()) {
      treeState.lastFrameTs = 0;
      animRafId = requestAnimationFrame(animLoop);
    }
  }
  function animLoop(ts) {
    animRafId = 0;
    const dt = treeState.lastFrameTs ? Math.min(0.05, (ts - treeState.lastFrameTs) / 1000) : 0.016;
    treeState.lastFrameTs = ts;
    treeState.animTime = ts / 1000;

    if (treeState.lerping) {
      // Critically-damped spring interpolation (frame-rate independent)
      const omega = 10.5;
      const damp = Math.exp(-omega * dt);
      const stepSpring = (cur, target, vel) => {
        const diff = cur - target;
        const nextVel = (vel - omega * omega * diff * dt) * damp;
        const nextCur = target + (diff + nextVel * dt) * damp;
        return [nextCur, nextVel];
      };
      [treeState.camX, treeState.velX] = stepSpring(treeState.camX, treeState.targetCamX, treeState.velX);
      [treeState.camY, treeState.velY] = stepSpring(treeState.camY, treeState.targetCamY, treeState.velY);
      [treeState.zoom, treeState.velZ] = stepSpring(treeState.zoom, treeState.targetZoom, treeState.velZ);

      if (Math.abs(treeState.targetCamX - treeState.camX) < 0.8 &&
          Math.abs(treeState.targetCamY - treeState.camY) < 0.8 &&
          Math.abs(treeState.targetZoom - treeState.zoom) < 0.0006 &&
          Math.abs(treeState.velX) < 5 && Math.abs(treeState.velY) < 5) {
        treeState.camX = treeState.targetCamX;
        treeState.camY = treeState.targetCamY;
        treeState.zoom = treeState.targetZoom;
        treeState.velX = treeState.velY = treeState.velZ = 0;
        treeState.lerping = false;
      }
    }

    if (state.activeTab === "tree" && liveTreeData) drawTree();
    if (needsActiveAnimation()) {
      animRafId = requestAnimationFrame(animLoop);
    }
  }
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden && state.activeTab === "tree" && liveTreeData) {
      drawTree();
      ensureAnimLoop();
    }
  });

  // =========================================================================
  // GEAR PARSER, 10-SLOT LOADOUT & LIVE PRICING
  // =========================================================================
  function detectGearSlot(itemClass) {
    const ic = (itemClass || "").toLowerCase();
    if (/crossbow/.test(ic)) return "Weapon";
    if (/helmet/.test(ic)) return "Helm";
    if (/body armour/.test(ic)) return "BodyArmour";
    if (/glove/.test(ic)) return "Gloves";
    if (/boot/.test(ic)) return "Boots";
    if (/amulet/.test(ic)) return "Amulet";
    if (/ring/.test(ic)) return "Ring";
    if (/belt/.test(ic)) return "Belt";
    if (/charm/.test(ic)) return "Charms";
    return null;
  }

  function parsePoE2Item(raw) {
    if (!raw || !raw.includes("Item Class:")) return null;
    const lines = raw.split(/\r?\n/).map(l => l.trim()).filter(Boolean);
    const itemClass = (lines.find(l => l.startsWith("Item Class:")) || "").replace("Item Class:", "").trim();
    const rarityLine = lines.find(l => l.startsWith("Rarity:")) || "";
    const rarity = rarityLine.replace("Rarity:", "").trim() || "Normal";
    const rIdx = lines.indexOf(rarityLine);
    const name = lines[rIdx + 1] || itemClass;
    const base = (lines[rIdx + 2] && !lines[rIdx + 2].startsWith("----") && !lines[rIdx + 2].includes(":")) ? lines[rIdx + 2] : "";
    const displayName = base ? `${name} (${base})` : name;
    const slot = detectGearSlot(itemClass);
    const ilvlM = raw.match(/Item Level:\s*(\d+)/i);
    const ilvl = ilvlM ? Number(ilvlM[1]) : null;
    const apsM = raw.match(/Attacks per Second:\s*([\d.]+)/i);
    const aps = apsM ? parseFloat(apsM[1]) : 0;
    const reloadM = raw.match(/Reload Time:\s*([\d.]+)/i);
    const reload = reloadM ? parseFloat(reloadM[1]) : null;

    function sumRanges(line) {
      let avg = 0;
      for (const m of (line || "").matchAll(/(\d+)\s*-\s*(\d+)/g)) avg += (Number(m[1]) + Number(m[2])) / 2;
      return avg;
    }
    let physAvg = 0, eleAvg = 0, chaosAvg = 0;
    for (const l of lines) {
      if (l.startsWith("Physical Damage:")) physAvg += sumRanges(l);
      else if (l.startsWith("Elemental Damage:") || l.startsWith("Fire Damage:") || l.startsWith("Cold Damage:") || l.startsWith("Lightning Damage:")) eleAvg += sumRanges(l);
      else if (l.startsWith("Chaos Damage:")) chaosAvg += sumRanges(l);
    }
    const isWeapon = aps > 0 && (physAvg + eleAvg + chaosAvg) > 0;
    const isCrossbow = /crossbow/i.test(itemClass);
    const physDps = isWeapon ? +(physAvg * aps).toFixed(1) : 0;
    const eleDps = isWeapon ? +(eleAvg * aps).toFixed(1) : 0;
    const totalDps = +(physDps + eleDps + (isWeapon ? chaosAvg * aps : 0)).toFixed(1);

    const tags = [];
    let projLvls = 0, moveSpeed = 0, attackSpeed = 0, spirit = 0, life = 0, fireRes = 0, coldRes = 0, lightRes = 0, chaosRes = 0;
    const projM = raw.match(/\+(\d+)(?:\([^)]*\))?\s+to Level of all (?:Projectile|Attack|Crossbow) Skills/i);
    if (projM) { projLvls = Number(projM[1]); tags.push(`+${projLvls} Projectile Skills`); }
    let isRandomMoveSpeed = false;
    const randMsM = raw.match(/0%\s+to\s+(\d+)%\s+increased Movement Speed\s+at random/i);
    if (randMsM) {
      isRandomMoveSpeed = true;
      moveSpeed = Math.round(Number(randMsM[1]) / 2);
      tags.push(`0–${randMsM[1]}% Random Move Speed (~${moveSpeed}% avg)`);
    } else {
      for (const m of raw.matchAll(/(\d+)(?:\([^)]*\))?%\s+increased Movement Speed/gi)) moveSpeed += Number(m[1]);
      if (moveSpeed) tags.push(`${moveSpeed}% Move Speed`);
    }
    for (const m of raw.matchAll(/(\d+)(?:\([^)]*\))?%\s+increased (?:Attack|Skill) Speed/gi)) attackSpeed += Number(m[1]);
    if (attackSpeed) tags.push(`${attackSpeed}% Attack Speed`);
    for (const m of raw.matchAll(/\+(\d+)(?:\([^)]*\))?\s+to Spirit/gi)) spirit += Number(m[1]);
    if (spirit) tags.push(`+${spirit} Spirit`);
    for (const m of raw.matchAll(/\+(\d+)(?:\([^)]*\))?\s+to maximum Life/gi)) life += Number(m[1]);
    if (life) tags.push(`+${life} Life`);
    for (const m of raw.matchAll(/([+-]\d+)(?:\([^)]*\))?%\s+to Fire Resistance/gi)) fireRes += Number(m[1]);
    for (const m of raw.matchAll(/([+-]\d+)(?:\([^)]*\))?%\s+to Cold Resistance/gi)) coldRes += Number(m[1]);
    for (const m of raw.matchAll(/([+-]\d+)(?:\([^)]*\))?%\s+to Lightning Resistance/gi)) lightRes += Number(m[1]);
    for (const m of raw.matchAll(/([+-]\d+)(?:\([^)]*\))?%\s+to all Elemental Resistances/gi)) { const v = Number(m[1]); fireRes += v; coldRes += v; lightRes += v; }
    for (const m of raw.matchAll(/([+-]\d+)(?:\([^)]*\))?%\s+to Chaos Resistance/gi)) chaosRes += Number(m[1]);
    const totalEleRes = fireRes + coldRes + lightRes;
    if (fireRes || coldRes || lightRes) tags.push(`${totalEleRes >= 0 ? "+" : ""}${totalEleRes}% Ele Res (F${fireRes}/C${coldRes}/L${lightRes})`);
    if (chaosRes) tags.push(`${chaosRes >= 0 ? "+" : ""}${chaosRes}% Chaos Res`);
    for (const m of raw.matchAll(/Adds (\d+)(?:\([^)]*\))?\s+to\s+(\d+)(?:\([^)]*\))?\s+(Physical|Fire|Cold|Lightning)\s+damage to Attacks/gi)) {
      if (!isWeapon) tags.push(`+${m[1]}-${m[2]} ${m[3]} Attack Dmg`);
    }
    if (/leeched as mana|leech.*as mana/i.test(raw)) tags.push("Mana Leech");
    if (/gain \d+(?:\([^)]*\))? mana per enemy killed/i.test(raw)) tags.push("Mana on Kill");

    const isInfiniteAmmoUnique = /not\s*\r?\n?\s*expend Ammunition if you've Reloaded Recently/i.test(raw);
    if (isInfiniteAmmoUnique) tags.push("Free Ammo Burst (+25% Sustained)");
    const isShadowLoot = /dagger|trap|quarterstaff|buckler/i.test(itemClass) && (rarity === "Rare" || rarity === "Unique");
    if (isShadowLoot) tags.push("Co-Op: Great for Shadow Partner");

    // Parse PoE 2 Prefix / Suffix Affix Tiers ({ Prefix Modifier "Hale" (Tier: 10) — Life }\n+14(10-19) to maximum Life)
    const parsedMods = [];
    let prefixCount = 0, suffixCount = 0, topTierCount = 0;
    const rawLines = raw.split(/\r?\n/);
    for (let i = 0; i < rawLines.length; i++) {
      const hdrM = rawLines[i].trim().match(/^\{\s*(?:(?:Desecrated|Fractured|Crafted)\s+)?(Prefix|Suffix)\s+Modifier\s+"([^"]+)"(?:\s*\(Tier:\s*(\d+)\))?/i);
      if (!hdrM) continue;
      const kind = hdrM[1].toLowerCase() === "prefix" ? "Prefix" : "Suffix";
      const modName = hdrM[2];
      const tier = hdrM[3] ? Number(hdrM[3]) : 0;
      if (kind === "Prefix") prefixCount++;
      else suffixCount++;
      if (tier > 0 && tier <= 2) topTierCount++;
      const modStatLines = [];
      let j = i + 1;
      while (j < rawLines.length) {
        const nxt = rawLines[j].trim();
        if (!nxt || nxt.startsWith("{") || nxt.startsWith("----")) break;
        modStatLines.push(nxt);
        j++;
      }
      const cleanModText = modStatLines.join(" / ").replace(/\(\-?\d+(?:\.\d+)?\-\-?\d+(?:\.\d+)?\)/g, "");
      const tradeSpec = matchTrade2Stat(cleanModText, isWeapon);
      parsedMods.push({ kind, name: modName, tier, text: cleanModText || modName, isTopTier: tier > 0 && tier <= 2, tradeSpec });
    }
    const maxAffix = rarity === "Magic" ? 1 : (rarity === "Rare" ? 3 : 0);
    const hasAdvancedTiers = parsedMods.length > 0;
    // Fallback for plain Ctrl+C (without Alt): extract searchable explicit lines so Trade 2 checkboxes still work
    if (!hasAdvancedTiers && (rarity === "Rare" || rarity === "Magic")) {
      const blocks = raw.split(/\r?\n-{4,}\r?\n/);
      const modBlock = blocks[blocks.length - 1] || "";
      for (const ln of modBlock.split(/\r?\n/)) {
        const clean = ln.trim().replace(/\(\-?\d+(?:\.\d+)?\-\-?\d+(?:\.\d+)?\)/g, "");
        if (!clean || clean.includes(":") || /^\(/.test(clean)) continue;
        const ts = matchTrade2Stat(clean, isWeapon);
        if (ts) parsedMods.push({ kind: "Mod", name: "", tier: 0, text: clean, isTopTier: false, tradeSpec: ts });
      }
    }
    const openPrefixes = (hasAdvancedTiers && maxAffix) ? Math.max(0, maxAffix - prefixCount) : 0;
    const openSuffixes = (hasAdvancedTiers && maxAffix) ? Math.max(0, maxAffix - suffixCount) : 0;
    if (topTierCount > 0) tags.unshift(`★ ${topTierCount}× T1–T2 Mod${topTierCount > 1 ? "s" : ""}`);

    const effDps = isWeapon ? +(totalDps * (1 + projLvls * 0.10) * (isInfiniteAmmoUnique ? 1.25 : 1.0)).toFixed(1) : 0;
    return {
      raw, itemClass, rarity, name, base, displayName, slot, ilvl, isWeapon, isCrossbow, aps, reload,
      physDps, eleDps, totalDps, effDps, projLvls, fireRes, coldRes, lightRes, chaosRes, totalEleRes,
      life, spirit, moveSpeed, isRandomMoveSpeed, attackSpeed, isInfiniteAmmoUnique, isShadowLoot, tags,
      parsedMods, hasAdvancedTiers, prefixCount, suffixCount, openPrefixes, openSuffixes, topTierCount,
      price: null
    };
  }

  // Verified Official PoE 2 1.0 Trade 2 Stat IDs (fetched from pathofexile.com/api/trade2/data/stats)
  const TRADE2_STATS = {
    life: "explicit.stat_3299347043",
    moveSpeedPseudo: "pseudo.pseudo_increased_movement_speed",
    moveSpeed: "explicit.stat_2250533757",
    attackSpeedLocal: "explicit.stat_210067635",
    attackSpeedGlobal: "explicit.stat_681332047",
    fireResPseudo: "pseudo.pseudo_total_fire_resistance",
    coldResPseudo: "pseudo.pseudo_total_cold_resistance",
    lightResPseudo: "pseudo.pseudo_total_lightning_resistance",
    chaosResPseudo: "pseudo.pseudo_total_chaos_resistance",
    allEleResPseudo: "pseudo.pseudo_total_all_elemental_resistances",
    spirit: "explicit.stat_3981240776",
    projSkills: "explicit.stat_1202301673",
    manaLeech: "explicit.stat_707457662",
    manaOnKill: "explicit.stat_1368271171",
    flatPhysAtk: "explicit.stat_3032590688",
    flatLightAtk: "explicit.stat_1754445556",
    flatFireAtk: "explicit.stat_1573130764"
  };

  function matchTrade2Stat(cleanText, isWeapon = false) {
    if (!cleanText) return null;
    let m;
    if ((m = cleanText.match(/\+(\d+)\s+to maximum Life/i))) return { id: TRADE2_STATS.life, min: Math.max(1, Math.floor(Number(m[1]) * 0.85)), defaultChecked: true };
    if ((m = cleanText.match(/(\d+)%\s+increased Movement Speed/i))) return { id: TRADE2_STATS.moveSpeedPseudo, min: Math.max(5, Math.floor(Number(m[1]) * 0.85)), defaultChecked: true };
    if ((m = cleanText.match(/(\d+)%\s+increased Attack Speed/i))) return { id: isWeapon ? TRADE2_STATS.attackSpeedLocal : TRADE2_STATS.attackSpeedGlobal, min: Math.max(3, Math.floor(Number(m[1]) * 0.85)), defaultChecked: true };
    if ((m = cleanText.match(/\+(\d+)\s+to Level of all Projectile Skills/i))) return { id: TRADE2_STATS.projSkills, min: Number(m[1]), defaultChecked: true };
    if ((m = cleanText.match(/\+(\d+)\s+to Spirit/i))) return { id: TRADE2_STATS.spirit, min: Math.max(5, Math.floor(Number(m[1]) * 0.85)), defaultChecked: true };
    if ((m = cleanText.match(/(?:Leeche?s?\s+([\d.]+)%\s+of Physical(?:\s+Attack)? Damage as Mana|([\d.]+)%\s+of Physical(?:\s+Attack)? Damage Leeched as Mana)/i))) {
      const lv = parseFloat(m[1] || m[2]);
      return { id: TRADE2_STATS.manaLeech, min: Math.max(1, Math.floor(lv * 0.8)), defaultChecked: true };
    }
    if ((m = cleanText.match(/Gain\s+(\d+)\s+Mana per enemy killed/i))) return { id: TRADE2_STATS.manaOnKill, min: Math.max(1, Math.floor(Number(m[1]) * 0.8)), defaultChecked: false };
    if ((m = cleanText.match(/\+(\d+)%\s+to Fire Resistance/i))) return { id: TRADE2_STATS.fireResPseudo, min: Math.max(5, Math.floor(Number(m[1]) * 0.85)), defaultChecked: true };
    if ((m = cleanText.match(/\+(\d+)%\s+to Cold Resistance/i))) return { id: TRADE2_STATS.coldResPseudo, min: Math.max(5, Math.floor(Number(m[1]) * 0.85)), defaultChecked: true };
    if ((m = cleanText.match(/\+(\d+)%\s+to Lightning Resistance/i))) return { id: TRADE2_STATS.lightResPseudo, min: Math.max(5, Math.floor(Number(m[1]) * 0.85)), defaultChecked: true };
    if ((m = cleanText.match(/\+(\d+)%\s+to Chaos Resistance/i))) return { id: TRADE2_STATS.chaosResPseudo, min: Math.max(5, Math.floor(Number(m[1]) * 0.85)), defaultChecked: true };
    if ((m = cleanText.match(/\+(\d+)%\s+to all Elemental Resistances/i))) return { id: TRADE2_STATS.allEleResPseudo, min: Math.max(5, Math.floor(Number(m[1]) * 0.85)), defaultChecked: true };
    if (!isWeapon && (m = cleanText.match(/Adds (\d+)\s+to\s+(\d+)\s+Physical damage to Attacks/i))) return { id: TRADE2_STATS.flatPhysAtk, min: Math.max(1, Math.floor(((Number(m[1]) + Number(m[2])) / 2) * 0.8)), defaultChecked: true };
    if (!isWeapon && (m = cleanText.match(/Adds (\d+)\s+to\s+(\d+)\s+Lightning damage to Attacks/i))) return { id: TRADE2_STATS.flatLightAtk, min: Math.max(1, Math.floor(((Number(m[1]) + Number(m[2])) / 2) * 0.8)), defaultChecked: true };
    if (!isWeapon && (m = cleanText.match(/Adds (\d+)\s+to\s+(\d+)\s+Fire damage to Attacks/i))) return { id: TRADE2_STATS.flatFireAtk, min: Math.max(1, Math.floor(((Number(m[1]) + Number(m[2])) / 2) * 0.8)), defaultChecked: false };
    return null;
  }

  function computeEffectiveXbowMetrics(item) {
    if (!item || !item.isWeapon) return null;
    const tree = computeCurrentTreeStats();
    const ascDone = state.ascAllocatedCount || 0;
    const gemlingSkillSpd = ascDone >= 4 ? 24 : 0; // Integrated Efficiency (4-5 green supports)
    const totalIncAs = tree.attackSpeed + tree.skillSpeed + gemlingSkillSpd;
    const totalIncDmg = tree.crossbowDmg;
    const totalIncReload = tree.reloadSpeed;

    const effAps = +(item.aps * (1 + totalIncAs / 100)).toFixed(2);
    const baseReload = item.reload || 0.85;
    let effReload = baseReload / Math.max(0.4, 1 + totalIncReload / 100);
    if (tree.instantReload > 0) effReload *= (1 - tree.instantReload / 100);
    effReload = +Math.max(0.12, effReload).toFixed(2);

    // Sustained firing cycle uptime (Rapid Shot ~15-bolt clip + Reusable Ammo + Rampart Raptor 4s infinite burst)
    const clipEffectiveBolts = 15 / (1 - (tree.freeAmmo || 0) / 100);
    const baseFireSec = clipEffectiveBolts / Math.max(0.5, effAps);
    const fireSec = baseFireSec + (item.isInfiniteAmmoUnique ? 4.0 : 0);
    const uptime = fireSec / (fireSec + effReload);

    const projMul = 1 + (item.projLvls || 0) * 0.11;
    const penMul = 1 + (tree.elePen || 0) * 0.008;
    const scaledDps = +(item.totalDps * (1 + totalIncDmg / 100) * (1 + totalIncAs / 100) * projMul * penMul * uptime).toFixed(1);
    return {
      sheetDps: item.totalDps,
      scaledDps,
      effAps,
      baseReload: +baseReload.toFixed(2),
      effReload,
      uptimePct: Math.round(uptime * 100),
      treeIncAs: totalIncAs,
      treeIncDmg: totalIncDmg,
      treeIncReload: totalIncReload
    };
  }

  function itemManaLeechPct(it) {
    if (!it || !it.raw) return 0;
    const m = it.raw.match(/(?:Leeche?s?\s+([\d.]+)(?:\([^)]*\))?%\s+of Physical(?:\s+Attack)? Damage as Mana|([\d.]+)(?:\([^)]*\))?%\s+of Physical(?:\s+Attack)? Damage Leeched as Mana)/i);
    return m ? parseFloat(m[1] || m[2]) : (/leeched as mana|leech.*as mana/i.test(it.raw) ? 4 : 0);
  }
  function itemHasManaLeech(it) { return itemManaLeechPct(it) > 0; }
  function itemHasLifeLeech(it) {
    if (!it || !it.raw) return false;
    return /leeche?s?\s+[\d.]+(?:\([^)]*\))?%\s+of Physical(?:\s+Attack)? Damage as Life|leeched as life/i.test(it.raw);
  }
  function itemHasManaOnHit(it) {
    if (!it || !it.raw) return false;
    return /gain\s+\d+(?:\([^)]*\))?\s+mana per enemy hit/i.test(it.raw);
  }
  function itemHasManaOnKill(it) {
    if (!it || !it.raw) return false;
    return /gain\s+\d+(?:\([^)]*\))?\s+mana per enemy killed/i.test(it.raw);
  }
  function itemIsRandomMs(it) {
    if (!it) return false;
    return !!(it.isRandomMoveSpeed || (it.raw && /0%\s+to\s+\d+%\s+increased Movement Speed\s+at random/i.test(it.raw)));
  }
  function itemEffectiveMs(it) {
    if (!it) return 0;
    if (it.raw) {
      const rm = it.raw.match(/0%\s+to\s+(\d+)%\s+increased Movement Speed\s+at random/i);
      if (rm) return Math.round(Number(rm[1]) / 2);
    }
    return it.moveSpeed || 0;
  }
  function getTargetEleRes(lvl) {
    const l = lvl || 1;
    if (l >= 68) return 75;
    if (l >= 48) return 60;
    if (l >= 30) return 45;
    if (l >= 18) return 35;
    return 25;
  }
  function expectedXbowDps(lvl) {
    const l = Math.max(1, lvl || 1);
    return Math.round(18 + l * 3.2 + Math.pow(Math.max(0, l - 15), 1.38) * 0.85);
  }
  function getNextSpiritTier(spirit) {
    if (spirit < 30) return { tier: 30, buff: "Herald of Thunder" };
    if (spirit < 60) return { tier: 60, buff: "Wind Dancer" };
    if (spirit < 90) return { tier: 90, buff: "Combat Frenzy" };
    if (spirit < 120) return { tier: 120, buff: "Charge Regulation" };
    return { tier: 120, buff: "Full Overdrive" };
  }

  function computeGearSummary() {
    let fireRes = 0, coldRes = 0, lightRes = 0, chaosRes = 0, spirit = 0, moveSpeed = 0, totalGearLife = 0, equippedCount = 0;
    const charmRes = { fire: 0, cold: 0, light: 0, chaos: 0 };
    let hasRandomMoveSpeed = false;
    let oldestSlot = null, oldestIlvl = 999;
    const manaLeechSlots = [], lifeLeechSlots = [], manaOnKillSlots = [];
    let hasManaOnHit = false;

    if (state.checked.a1_beira) coldRes += 10;
    if (state.checked.a2_spires) lightRes += 10;
    if (state.checked.a3_blackjaw) fireRes += 10;
    if (state.checked.a4_kin) lightRes += 10;
    if (state.checked.a1_freythorn) spirit += 30;
    if (state.checked.a3_ignagduk) spirit += 30;
    if (state.checked.a5_skull) spirit += 40;

    for (const s of GEAR_SLOTS) {
      const it = state.equippedGear[s.key];
      if (!it) continue;
      equippedCount++;
      if (s.key === "Charms") {
        // Charms grant temporary resistance on hit, NOT permanent passive resistance
        charmRes.fire += it.fireRes || 0;
        charmRes.cold += it.coldRes || 0;
        charmRes.light += it.lightRes || 0;
        charmRes.chaos += it.chaosRes || 0;
        continue;
      }
      fireRes += it.fireRes || 0; coldRes += it.coldRes || 0; lightRes += it.lightRes || 0;
      chaosRes += it.chaosRes || 0; spirit += it.spirit || 0;
      totalGearLife += it.life || 0;
      moveSpeed += itemEffectiveMs(it);
      if (itemIsRandomMs(it)) hasRandomMoveSpeed = true;
      if (itemHasManaLeech(it)) manaLeechSlots.push(s.key);
      if (itemHasLifeLeech(it)) lifeLeechSlots.push(s.key);
      if (itemHasManaOnHit(it)) hasManaOnHit = true;
      if (itemHasManaOnKill(it)) manaOnKillSlots.push(s.key);
      if (it.ilvl && it.ilvl < oldestIlvl) { oldestIlvl = it.ilvl; oldestSlot = `${s.label} (ilvl ${it.ilvl})`; }
    }
    const hasManaLeech = manaLeechSlots.length > 0;
    const hasLifeLeech = lifeLeechSlots.length > 0;
    const nextSp = getNextSpiritTier(spirit);
    const warnings = [];
    const lvl = state.level || 1;
    const targetRes = getTargetEleRes(lvl);

    if (equippedCount > 0) {
      if (lvl >= 12 && lvl <= 18 && coldRes < 35) warnings.push(`Cold Res ${coldRes}% — equip a Sapphire Ring + Thawing Charm before Count Geonor.`);
      else if (coldRes < Math.min(25, targetRes - 15)) warnings.push(`Permanent Cold Res is only ${coldRes}%${charmRes.cold ? ` (+${charmRes.cold}% temporary via Charm)` : ""} — upgrade Helmet or Ring for Cold Res.`);
      if (lvl >= 24 && lvl <= 34 && lightRes < 45) warnings.push(`Lightning Res ${lightRes}% — equip a Topaz Ring before Jamanra.`);
      if (lvl >= 35 && lvl <= 46 && fireRes < 50) warnings.push(`Fire Res ${fireRes}% — stack Fire Res for Act 3 bosses.`);
      if (state.equippedGear.Boots && !moveSpeed) warnings.push(`Equipped Boots have 0% Move Speed — grab 15–25% MS boots from vendors (F10).`);
      if (lvl >= 14 && !hasManaLeech && !hasManaOnHit) warnings.push(`No Physical Mana Leech on Ring/Gloves yet — 1 line solves Rapid Shot mana forever!`);
      for (const s of GEAR_SLOTS) {
        const it = state.equippedGear[s.key];
        if (it && it.ilvl && s.key !== "Charms" && s.key !== "Weapon" && (lvl - it.ilvl) >= 12) {
          warnings.push(`${s.label} is outdated (ilvl ${it.ilvl} at Lvl ${lvl}) — check town vendors or Trade 2.`);
          break;
        }
      }
    }
    return {
      equippedCount, fireRes, coldRes, lightRes, chaosRes, charmRes, spirit, moveSpeed, hasRandomMoveSpeed,
      totalGearLife, hasManaLeech, hasLifeLeech, hasManaOnHit, manaLeechSlots, lifeLeechSlots, manaOnKillSlots,
      nextSpiritTier: nextSp.tier, nextSpiritBuff: nextSp.buff, spiritNeeded: Math.max(0, nextSp.tier - spirit),
      targetRes,
      xbowDps: state.equippedGear.Weapon ? state.equippedGear.Weapon.totalDps : 0,
      oldestSlot, warnings, weaknessNote: warnings[0] || ""
    };
  }

  const TRADE_BUDGETS = {
    any: { key: "any", label: "Any", short: "Any", filter: null },
    "5ex": { key: "5ex", label: "≤ 5 Ex", short: "≤5 Ex", filter: { option: "exalted", max: 5 } },
    "15ex": { key: "15ex", label: "≤ 15 Ex", short: "≤15 Ex", filter: { option: "exalted", max: 15 } },
    "1div": { key: "1div", label: "≤ 1 Div", short: "≤1 Div", filter: { option: "divine", max: 1 } }
  };

  function simulateUnequipSlot(slotKeys, baseSum = null) {
    const sum = baseSum || computeGearSummary();
    const keys = Array.isArray(slotKeys) ? slotKeys : [slotKeys];
    let dFire = 0, dCold = 0, dLight = 0, dChaos = 0, dLife = 0, dSpirit = 0, dMoveSpeed = 0;
    let removedManaLeechCount = 0, removedLifeLeechCount = 0, removedManaLeechPct = 0;
    const removedItems = [];
    for (const k of keys) {
      const it = state.equippedGear[k];
      if (!it || k === "Charms") continue;
      removedItems.push(it);
      dFire -= (it.fireRes || 0);
      dCold -= (it.coldRes || 0);
      dLight -= (it.lightRes || 0);
      dChaos -= (it.chaosRes || 0);
      dLife -= (it.life || 0);
      dSpirit -= (it.spirit || 0);
      dMoveSpeed -= itemEffectiveMs(it);
      const mlPct = itemManaLeechPct(it);
      if (mlPct > 0) { removedManaLeechCount++; removedManaLeechPct = Math.max(removedManaLeechPct, mlPct); }
      if (itemHasLifeLeech(it)) removedLifeLeechCount++;
    }
    const afterFire = sum.fireRes + dFire;
    const afterCold = sum.coldRes + dCold;
    const afterLight = sum.lightRes + dLight;
    const afterChaos = sum.chaosRes + dChaos;
    const afterLife = sum.totalGearLife + dLife;
    const afterSpirit = sum.spirit + dSpirit;
    const afterMoveSpeed = Math.max(0, sum.moveSpeed + dMoveSpeed);
    const targetRes = sum.targetRes;
    const missingRes = {
      fire: Math.max(0, targetRes - afterFire),
      cold: Math.max(0, targetRes - afterCold),
      light: Math.max(0, targetRes - afterLight)
    };
    const losesOnlyManaLeech = !sum.hasManaOnHit && sum.manaLeechSlots.length > 0 && removedManaLeechCount >= sum.manaLeechSlots.length;
    const losesOnlyLifeLeech = sum.lifeLeechSlots.length > 0 && removedLifeLeechCount >= sum.lifeLeechSlots.length;
    const curSpTier = sum.spirit >= 120 ? 120 : (sum.spirit >= 90 ? 90 : (sum.spirit >= 60 ? 60 : (sum.spirit >= 30 ? 30 : 0)));
    const dropsSpiritTier = dSpirit < 0 && afterSpirit < curSpTier;

    const traps = [];
    if (losesOnlyManaLeech) {
      traps.push({
        sev: "danger",
        text: `Only Mana Leech source (${removedManaLeechPct ? `${removedManaLeechPct}%` : "Phys"}) — move Mana Leech to Ring/Gloves first!`
      });
    }
    if (dFire <= -20 && afterFire < targetRes) {
      traps.push({ sev: "warn", text: `Drops Fire Res ${dFire}% (to ${afterFire}%) — replace Fire Res or cover on Helm/Chest first` });
    }
    if (dCold <= -20 && afterCold < targetRes) {
      traps.push({ sev: "warn", text: `Drops Cold Res ${dCold}% (to ${afterCold}%) — cover Cold Res on replacement` });
    }
    if (dLight <= -20 && afterLight < targetRes) {
      traps.push({ sev: "warn", text: `Drops Light Res ${dLight}% (to ${afterLight}%) — cover Light Res on replacement` });
    }
    if (losesOnlyLifeLeech) {
      traps.push({ sev: "warn", text: `Only Life Leech source (triggers Voracious +15% AS) — grab Death Rush or Life Leech` });
    }
    if (dropsSpiritTier) {
      traps.push({ sev: "warn", text: `Drops Spirit ${dSpirit} (below ${curSpTier} tier) — keep +Spirit on replacement` });
    }
    // Positive upside notes when removing negative-res or RNG items
    if (dFire > 0 && dCold > 0 && dLight > 0) {
      traps.push({ sev: "good", text: `Unequipping immediately reclaims +${dFire}% All Ele Res` });
    } else if (dCold >= 10) {
      traps.push({ sev: "good", text: `Unequipping reclaims +${dCold}% Cold Res` });
    } else if (removedItems.some(itemIsRandomMs)) {
      traps.push({ sev: "good", text: `Replaces random 0–40% MS with reliable Movement Speed` });
    }

    return {
      keys, removedItems,
      afterFire, afterCold, afterLight, afterChaos, afterLife, afterSpirit, afterMoveSpeed,
      dFire, dCold, dLight, dChaos, dLife, dSpirit, dMoveSpeed,
      targetRes, missingRes, losesOnlyManaLeech, losesOnlyLifeLeech, dropsSpiritTier, traps
    };
  }

  function buildSlotTradeSpec(slotKey, gearSum = null, opts = {}) {
    const lg = (liveServerState && liveServerState.league) ? liveServerState.league : "Conquerors of Wraeclast";
    const lvl = state.level || 15;
    const sum = gearSum || computeGearSummary();
    const sim = opts.sim || simulateUnequipSlot(slotKey, sum);
    const budgetKey = opts.budget || state.tradeBudget || "15ex";
    const budgetObj = TRADE_BUDGETS[budgetKey] || TRADE_BUDGETS.any;
    const typeMap = {
      Weapon: "weapon.crossbow", Helm: "armour.helmet", BodyArmour: "armour.chest",
      Gloves: "armour.gloves", Boots: "armour.boots", Amulet: "accessory.amulet",
      Ring1: "accessory.ring", Ring2: "accessory.ring", Belt: "accessory.belt", Charms: "flask.charm"
    };

    const filters = {
      type_filters: { filters: { category: { option: typeMap[slotKey] || "weapon.crossbow" } } },
      req_filters: { filters: { lvl: { max: lvl } } }
    };
    if (budgetObj.filter) {
      filters.trade_filters = { filters: { price: { ...budgetObj.filter } } };
    }

    const stats = [];
    const chips = [];
    let weightIdx = -1;
    let minDps = null;

    // Post-removal resistance weights — puts heaviest weight ONLY on uncapped resists!
    const resEntries = [
      { id: TRADE2_STATS.coldResPseudo, label: "Cold Res", gap: sim.missingRes.cold },
      { id: TRADE2_STATS.lightResPseudo, label: "Light Res", gap: sim.missingRes.light },
      { id: TRADE2_STATS.fireResPseudo, label: "Fire Res", gap: sim.missingRes.fire }
    ].sort((a, b) => b.gap - a.gap);

    const addResWeights = (wf, maxCount = 2) => {
      let added = 0;
      for (const r of resEntries) {
        if (added >= maxCount) break;
        if (r.gap <= 0 && added > 0) continue;
        const w = r.gap >= 30 ? 3.0 : (r.gap >= 15 ? 2.2 : (r.gap > 0 ? 1.4 : 0.8));
        wf.push({ id: r.id, value: { weight: w } });
        chips.push(`${r.label} ×${w}`);
        added++;
      }
      if (added === 0) {
        wf.push({ id: TRADE2_STATS.allEleResPseudo, value: { weight: 1.5 } });
        chips.push("All Res ×1.5");
      }
    };

    const weaponHoldsOnlyLeech = sum.manaLeechSlots.length === 1 && sum.manaLeechSlots[0] === "Weapon";

    if (slotKey === "Weapon") {
      const eqW = state.equippedGear.Weapon || state.equippedXbow;
      minDps = opts.overrideMinDps || (eqW && eqW.totalDps ? Math.round(eqW.totalDps * 1.20) : Math.max(40, Math.round(expectedXbowDps(lvl) * 0.85)));
      filters.equipment_filters = { filters: { dps: { min: minDps } } };
      chips.push(`DPS ≥ ${minDps}`);
      const wf = [
        { id: TRADE2_STATS.attackSpeedLocal, value: { weight: 3 } },
        { id: TRADE2_STATS.projSkills, value: { weight: 28 } }
      ];
      chips.push("AS ×3", "+Proj ×28");
      weightIdx = stats.length;
      // Omit weight min on Crossbow so high-DPS phys/ele bows without local AS/+Proj are never hidden
      stats.push({ type: "weight", filters: wf });
    } else if (slotKey === "Boots") {
      const minMs = lvl >= 50 ? 25 : (lvl >= 25 ? 20 : 15);
      stats.push({ type: "and", filters: [{ id: TRADE2_STATS.moveSpeedPseudo, value: { min: minMs } }] });
      chips.push(`MS ≥ ${minMs}%`);
      const wf = [{ id: TRADE2_STATS.life, value: { weight: 1.4 } }];
      chips.push("Life ×1.4");
      addResWeights(wf, 2);
      weightIdx = stats.length;
      stats.push({ type: "weight", value: { min: budgetObj.filter ? 1 : 30 }, filters: wf });
    } else if (slotKey === "Ring1" || slotKey === "Ring2") {
      const needHardLeech = !!opts.requireManaLeech || (!sum.hasManaLeech && !sum.hasManaOnHit && lvl >= 14);
      if (needHardLeech) {
        const minLeech = lvl >= 25 ? 4 : 2;
        stats.push({ type: "and", filters: [{ id: TRADE2_STATS.manaLeech, value: { min: minLeech } }] });
        chips.push(`Mana Leech ≥ ${minLeech}%`);
      }
      const wf = [];
      addResWeights(wf, 2);
      wf.push({ id: TRADE2_STATS.life, value: { weight: 1.3 } });
      chips.push("Life ×1.3");
      wf.push({ id: TRADE2_STATS.flatPhysAtk, value: { weight: 3 } });
      wf.push({ id: TRADE2_STATS.flatLightAtk, value: { weight: 2.5 } });
      chips.push("Flat Dmg ×3");
      if (!needHardLeech && weaponHoldsOnlyLeech) {
        wf.push({ id: TRADE2_STATS.manaLeech, value: { weight: 9 } });
        chips.push("Mana Leech ×9");
      }
      weightIdx = stats.length;
      stats.push({ type: "weight", value: { min: budgetObj.filter ? 1 : 28 }, filters: wf });
    } else if (slotKey === "Gloves") {
      if (opts.requireManaLeech) {
        const minLeech = lvl >= 25 ? 4 : 2;
        stats.push({ type: "and", filters: [{ id: TRADE2_STATS.manaLeech, value: { min: minLeech } }] });
        chips.push(`Mana Leech ≥ ${minLeech}%`);
      }
      const wf = [
        { id: TRADE2_STATS.attackSpeedGlobal, value: { weight: 4 } },
        { id: TRADE2_STATS.flatPhysAtk, value: { weight: 3 } },
        { id: TRADE2_STATS.flatLightAtk, value: { weight: 2.5 } },
        { id: TRADE2_STATS.life, value: { weight: 1.3 } }
      ];
      chips.push("AS ×4", "Flat Dmg ×3", "Life ×1.3");
      if (!opts.requireManaLeech && (weaponHoldsOnlyLeech || !sum.hasManaLeech)) {
        wf.push({ id: TRADE2_STATS.manaLeech, value: { weight: 9 } });
        chips.push("Mana Leech ×9");
      }
      addResWeights(wf, 1);
      weightIdx = stats.length;
      stats.push({ type: "weight", value: { min: budgetObj.filter ? 1 : 28 }, filters: wf });
    } else if (slotKey === "Amulet") {
      const needSp = sim.afterSpirit < sum.nextSpiritTier && lvl >= 24;
      const spW = sim.dropsSpiritTier ? 3.5 : (needSp ? 2.5 : 1.5);
      const wf = [
        { id: TRADE2_STATS.projSkills, value: { weight: 32 } },
        { id: TRADE2_STATS.spirit, value: { weight: spW } },
        { id: TRADE2_STATS.life, value: { weight: 1.3 } }
      ];
      chips.push("+Proj ×32", `Spirit ×${spW}`, "Life ×1.3");
      addResWeights(wf, 2);
      weightIdx = stats.length;
      stats.push({ type: "weight", value: { min: budgetObj.filter ? 1 : 32 }, filters: wf });
    } else if (slotKey === "BodyArmour" || slotKey === "Helm" || slotKey === "Belt") {
      const wf = [{ id: TRADE2_STATS.life, value: { weight: 1.5 } }];
      chips.push("Life ×1.5");
      addResWeights(wf, 2);
      if (slotKey === "BodyArmour" && lvl >= 24 && (sim.afterSpirit < sum.nextSpiritTier || sim.dropsSpiritTier)) {
        const spW = sim.dropsSpiritTier ? 3.5 : 2.6;
        wf.push({ id: TRADE2_STATS.spirit, value: { weight: spW } });
        chips.push(`Spirit ×${spW}`);
      }
      weightIdx = stats.length;
      stats.push({ type: "weight", value: { min: budgetObj.filter ? 1 : 35 }, filters: wf });
    }

    chips.push(`Lvl ≤ ${lvl}`);
    if (budgetObj.filter) chips.push(budgetObj.label);

    let sort = { price: "asc" };
    if (budgetObj.filter) {
      if (slotKey === "Weapon") sort = { dps: "desc" };
      else if (weightIdx >= 0) sort = { [`statgroup.${weightIdx}`]: "desc" };
    }

    const q = { query: { status: { option: "online" }, filters, ...(stats.length ? { stats } : {}) }, sort };
    const url = `https://www.pathofexile.com/trade2/search/poe2/${encodeURIComponent(lg)}?q=${encodeURIComponent(JSON.stringify(q))}`;
    return { url, chips, minDps, budgetLabel: budgetObj.label, sortMode: budgetObj.filter ? (slotKey === "Weapon" ? "Highest DPS in budget" : "Highest Weighted Score in budget") : "Cheapest matching" };
  }

  function buildSlotTradeUrl(slotKey, gearSum = null, opts = {}) {
    return buildSlotTradeSpec(slotKey, gearSum, opts).url;
  }

  function buildUniqueTradeUrl(uniqueName, uniqueBase, budgetKey = null) {
    const lg = (liveServerState && liveServerState.league) ? liveServerState.league : "Conquerors of Wraeclast";
    const bKey = budgetKey || state.tradeBudget || "any";
    const budgetObj = TRADE_BUDGETS[bKey] || TRADE_BUDGETS.any;
    const query = {
      status: { option: "online" },
      name: uniqueName,
      ...(uniqueBase ? { type: uniqueBase } : {})
    };
    if (budgetObj.filter) {
      query.filters = { trade_filters: { filters: { price: { ...budgetObj.filter } } } };
    }
    const q = { query, sort: { price: "asc" } };
    return `https://www.pathofexile.com/trade2/search/poe2/${encodeURIComponent(lg)}?q=${encodeURIComponent(JSON.stringify(q))}`;
  }

  const BUILD_UNIQUE_RECOMMENDATIONS = [
    {
      name: "Death Rush", base: "Emerald Ring", itemClass: "Rings", slot: "Ring",
      minLvl: 26, maxLvl: 85,
      headline: "Onslaught on Kill (+20% AS / +10% MS) + 5% Phys Life Leech",
      why: "Massive mapping speed boost AND triggers Voracious (+15% AS while Leeching Life), freeing up your Gloves slot!",
      stats: { fireRes: 0, coldRes: 0, lightRes: 0, life: 0, spirit: 0, moveSpeed: 0, givesLifeLeech: true, givesManaOnHit: false, blocksOtherRing: false }
    },
    {
      name: "Goldrim", base: "Felt Cap", itemClass: "Helmets", slot: "Helm",
      minLvl: 10, maxLvl: 65,
      headline: "+25–35% to ALL Elemental Resistances (+90% total Res!)",
      why: "Fixes low Cold/Light/Fire Res in one slot and lets you drop Fire-only rings safely.",
      stats: { fireRes: 30, coldRes: 30, lightRes: 30, life: 0, spirit: 0, moveSpeed: 0 }
    },
    {
      name: "Thief's Torment", base: "Emerald Ring", itemClass: "Rings", slot: "Ring",
      minLvl: 26, maxLvl: 68,
      headline: "15 Mana & 25 Life on Hit + 10–15% All Res (uses both Ring slots)",
      why: "Infinite Rapid Shot mana on bosses & clear — lets you immediately run ANY high-DPS Crossbow without Mana Leech!",
      stats: { fireRes: 12, coldRes: 12, lightRes: 12, life: 0, spirit: 0, moveSpeed: 0, givesManaOnHit: true, blocksOtherRing: true }
    },
    {
      name: "Lochtonial Caress", base: "Tempered Mitts", itemClass: "Gloves", slot: "Gloves",
      minLvl: 16, maxLvl: 58,
      headline: "+10–15% Skill Speed + 40–60 Life + Share Charges with Party",
      why: "Cheap Attack Speed & Life boost (great for co-op!). Pair with Death Rush if Gloves hold your only Life Leech.",
      stats: { fireRes: 0, coldRes: 0, lightRes: 0, life: 50, spirit: 0, moveSpeed: 0 }
    },
    {
      name: "Foxshade", base: "Quilted Vest", itemClass: "Body Armours", slot: "BodyArmour",
      minLvl: 4, maxLvl: 54,
      headline: "+20% Move Speed & +100% Evasion on Full Life + 20–30 Dex",
      why: "Fastest campaign zooming chest (trade-off: 0 Life, 0 Spirit, 0 Res).",
      stats: { fireRes: 0, coldRes: 0, lightRes: 0, life: 0, spirit: 0, moveSpeed: 20 }
    },
    {
      name: "Wanderlust", base: "Wrapped Sandals", itemClass: "Boots", slot: "Boots",
      minLvl: 1, maxLvl: 48,
      headline: "+20% Reliable Move Speed · Cannot be Slowed",
      why: "1 Ex reliable 20% MS upgrade if your Boots have 0% MS or random Gamblesprint speed.",
      stats: { fireRes: 0, coldRes: 0, lightRes: 0, life: 0, spirit: 0, moveSpeed: 20 }
    }
  ];

  const uniquePriceCache = {};
  let uniquePricesFetching = false;

  async function fetchUniqueAdvisorPrices() {
    if (!isLocalBridge || uniquePricesFetching) return;
    const missing = BUILD_UNIQUE_RECOMMENDATIONS.filter(u => !uniquePriceCache[u.name]);
    if (!missing.length) return;
    uniquePricesFetching = true;
    try {
      await Promise.all(missing.map(async u => {
        try {
          const qs = new URLSearchParams({ name: u.name, type: u.base, rarity: "Unique", itemClass: u.itemClass });
          const res = await apiFetch(`/api/price?${qs}`, { cache: "no-store" });
          const p = await res.json();
          if (p && typeof p === "object") uniquePriceCache[u.name] = p;
        } catch (_) {}
      }));
    } finally {
      uniquePricesFetching = false;
    }
    renderUpgradeAdvisor(computeGearSummary());
  }

  function simulateUniqueSwap(u, sum) {
    let targetKeys = [u.slot];
    let targetLabel = u.slot;
    if (u.slot === "Ring") {
      if (u.stats.blocksOtherRing) {
        targetKeys = ["Ring1", "Ring2"];
        targetLabel = "Ring 1 + Ring 2";
      } else {
        // Choose whichever Ring slot causes less resistance/life loss
        const s1 = simulateUnequipSlot("Ring1", sum);
        const s2 = simulateUnequipSlot("Ring2", sum);
        const cost = (sim) => (sim.losesOnlyManaLeech ? 200 : 0) + Math.max(0, -sim.dFire) + Math.max(0, -sim.dCold) + Math.max(0, -sim.dLight) + Math.max(0, -sim.dLife) * 0.4;
        const pick = (!state.equippedGear.Ring2 || cost(s2) <= cost(s1)) ? "Ring2" : "Ring1";
        targetKeys = [pick];
        targetLabel = pick === "Ring1" ? "Ring 1" : "Ring 2";
      }
    } else {
      const sm = GEAR_SLOTS.find(g => g.key === u.slot);
      targetLabel = sm ? sm.label : u.slot;
    }
    const sim = simulateUnequipSlot(targetKeys, sum);
    const netFire = sim.dFire + (u.stats.fireRes || 0);
    const netCold = sim.dCold + (u.stats.coldRes || 0);
    const netLight = sim.dLight + (u.stats.lightRes || 0);
    const netLife = sim.dLife + (u.stats.life || 0);
    const finalFire = sum.fireRes + netFire;
    const finalCold = sum.coldRes + netCold;
    const finalLight = sum.lightRes + netLight;

    const deltas = [];
    if (netFire && netFire === netCold && netCold === netLight) {
      deltas.push({ txt: `${netFire > 0 ? "+" : ""}${netFire}% All Res`, good: netFire > 0 });
    } else {
      if (netFire) deltas.push({ txt: `${netFire > 0 ? "+" : ""}${netFire}% Fire`, good: netFire > 0 });
      if (netCold) deltas.push({ txt: `${netCold > 0 ? "+" : ""}${netCold}% Cold`, good: netCold > 0 });
      if (netLight) deltas.push({ txt: `${netLight > 0 ? "+" : ""}${netLight}% Light`, good: netLight > 0 });
    }
    if (netLife) deltas.push({ txt: `${netLife > 0 ? "+" : ""}${netLife} Life`, good: netLife > 0 });
    if (u.stats.moveSpeed) {
      const netMs = sim.dMoveSpeed + u.stats.moveSpeed;
      if (netMs) deltas.push({ txt: `${netMs > 0 ? "+" : ""}${netMs}% MS`, good: netMs > 0 });
      else if (sim.removedItems.some(itemIsRandomMs)) deltas.push({ txt: `Reliable ${u.stats.moveSpeed}% MS`, good: true });
    }

    const warnings = [];
    if (sim.losesOnlyManaLeech && !u.stats.givesManaOnHit) {
      warnings.push({ sev: "danger", text: "Drops your ONLY Mana Leech!" });
    }
    if (sim.losesOnlyLifeLeech && !u.stats.givesLifeLeech) {
      warnings.push({ sev: "warn", text: "Drops your only Life Leech (Voracious +15% AS)" });
    }
    if (netFire <= -20 && finalFire < sum.targetRes) warnings.push({ sev: "warn", text: `Fire Res drops to ${finalFire}% (${netFire}%)` });
    if (netCold <= -15 && finalCold < sum.targetRes) warnings.push({ sev: "warn", text: `Cold Res drops to ${finalCold}% (${netCold}%)` });
    if (netLight <= -15 && finalLight < sum.targetRes) warnings.push({ sev: "warn", text: `Light Res drops to ${finalLight}% (${netLight}%)` });

    // Relevance score so best unique shows first
    const lvl = state.level || 1;
    let fitScore = 50;
    if (u.name === "Death Rush") fitScore = 92;
    if (u.name === "Goldrim") fitScore = (sum.coldRes < 20 || sum.lightRes < 25 || sum.fireRes < 25) ? 88 : 42;
    if (u.name === "Thief's Torment") fitScore = (!sum.hasManaLeech || (sum.manaLeechSlots.length === 1 && sum.manaLeechSlots[0] === "Weapon")) ? 78 : 35;
    if (u.name === "Lochtonial Caress") fitScore = (!state.equippedGear.Gloves || !(state.equippedGear.Gloves.attackSpeed)) ? 74 : 40;
    if (u.name === "Wanderlust") fitScore = (!state.equippedGear.Boots || sum.moveSpeed < 15 || sum.hasRandomMoveSpeed) ? 62 : 20;
    if (u.name === "Foxshade") fitScore = (lvl <= 45 && sum.spirit >= 60) ? 60 : 38;
    if (warnings.some(w => w.sev === "danger")) fitScore -= 35;
    else if (warnings.some(w => w.sev === "warn")) fitScore -= 12;

    const replacingNames = sim.removedItems.map(i => i.name || i.displayName).join(" + ") || "Empty";
    return { u, targetKeys, targetLabel, replacingNames, deltas, warnings, fitScore, safe: warnings.length === 0 };
  }

  function computeUpgradeRecommendations(sum) {
    const lvl = state.level || 1;
    const expDps = expectedXbowDps(lvl);
    const mainSlots = GEAR_SLOTS.filter(s => s.key !== "Charms");
    const recs = [];

    for (const s of mainSlots) {
      const it = state.equippedGear[s.key];
      const sim = simulateUnequipSlot(s.key, sum);
      const spec = buildSlotTradeSpec(s.key, sum, { sim });
      let score = 20;
      const reasons = [];

      if (!it) {
        score = s.key === "Weapon" ? 99 : 88;
        reasons.push("Slot empty — scan with F6 or grab a quick upgrade.");
      } else if (s.key === "Weapon") {
        const dps = it.totalDps || 0;
        const ratio = dps / Math.max(1, expDps);
        if (ratio < 0.78) { score = 94; reasons.push(`${dps} DPS is well behind Lvl ${lvl} target (~${expDps} DPS)`); }
        else if (ratio < 0.92) { score = 78; reasons.push(`${dps} DPS — upgrading to ${spec.minDps}+ DPS boosts clear & boss speed`); }
        else { score = 38; reasons.push(`${dps} DPS is strong for Lvl ${lvl} (next jump: ${spec.minDps}+ DPS)`); }
        if (it.ilvl && (lvl - it.ilvl) >= 10) { score = Math.min(98, score + 6); reasons.push(`ilvl ${it.ilvl} (${lvl - it.ilvl} lvls behind)`); }
      } else {
        const ilvlGap = it.ilvl ? (lvl - it.ilvl) : 0;
        const isUnique = (it.rarity || "").toLowerCase() === "unique";
        const totalRes = (it.fireRes || 0) + (it.coldRes || 0) + (it.lightRes || 0);
        if (!isUnique && ilvlGap >= 12) { score += 34; reasons.push(`Outdated ilvl ${it.ilvl} (-${ilvlGap} lvls behind)`); }
        else if (!isUnique && ilvlGap >= 8) { score += 18; reasons.push(`Aging ilvl ${it.ilvl}`); }

        if ((it.life || 0) === 0 && s.key !== "Amulet") {
          score += (sum.totalGearLife < lvl * 5 ? 24 : 14);
          reasons.push("0 maximum Life");
        }
        if (s.key === "Boots") {
          if (itemIsRandomMs(it)) { score += 22; reasons.push("Random 0–40% MS drops to 0% on bad hits"); }
          else if ((it.moveSpeed || 0) < (lvl >= 35 ? 20 : 15)) { score += 32; reasons.push(`Only +${it.moveSpeed || 0}% Move Speed`); }
        }
        if (s.key === "Gloves") {
          if (!(it.attackSpeed || 0)) { score += 18; reasons.push("0% Attack Speed & 0 Flat Attack Dmg"); }
        }
        if (s.key === "BodyArmour" && lvl >= 24 && sum.spirit < sum.nextSpiritTier && !(it.spirit || 0)) {
          score += 18;
          reasons.push(`0 Spirit (need +${sum.spiritNeeded} for ${sum.nextSpiritBuff})`);
        }
        if (s.key === "Amulet") {
          if (totalRes < 0) { score += 16; reasons.push(`${totalRes}% Ele Res penalty (glass cannon)`); }
          if (!(it.projLvls || 0) && lvl >= 32) { score += 12; reasons.push("No +Projectile Skills or +Spirit"); }
        }
        if ((s.key === "Helm" || s.key === "Belt") && totalRes < 25) {
          score += 22;
          reasons.push(`Low resists (${totalRes >= 0 ? "+" : ""}${totalRes}% total Ele Res)`);
        }
        if ((s.key === "Ring1" || s.key === "Ring2")) {
          if (totalRes < 15 && (it.life || 0) < 35) {
            score += 24;
            reasons.push(`Low stats (+${it.life || 0} Life, ${totalRes >= 0 ? "+" : ""}${totalRes}% Res) — easy swap slot`);
          } else if (sim.traps.some(t => t.sev === "warn" && /Fire Res|Cold Res|Light Res/.test(t.text))) {
            score = Math.max(25, score - 14);
            reasons.push(`Carrying heavy resists — fix Helm/Chest before replacing`);
          }
        }
        // Boost slots that can fix an urgent resistance hole without a swap cliff
        const worstGap = Math.max(sim.missingRes.cold, sim.missingRes.light, sim.missingRes.fire);
        if (worstGap >= 25 && !sim.traps.some(t => t.sev === "warn")) {
          score += 10;
        }
        if (!reasons.length) reasons.push("Solid for current level — optional upgrade.");
      }

      score = Math.max(10, Math.min(99, Math.round(score)));
      let tierLabel = "SOLID", tierCls = "adv-tier-low";
      if (score >= 82) { tierLabel = "PRIORITY"; tierCls = "adv-tier-crit"; }
      else if (score >= 65) { tierLabel = "HIGH"; tierCls = "adv-tier-high"; }
      else if (score >= 48) { tierLabel = "UPGRADE"; tierCls = "adv-tier-med"; }

      let helperAction = null;
      if (s.key === "Weapon" && sim.losesOnlyManaLeech) {
        const ringSlot = (!state.equippedGear.Ring2 || ((state.equippedGear.Ring2.fireRes || 0) + (state.equippedGear.Ring2.coldRes || 0) + (state.equippedGear.Ring2.lightRes || 0)) <= ((state.equippedGear.Ring1 && ((state.equippedGear.Ring1.fireRes || 0) + (state.equippedGear.Ring1.coldRes || 0) + (state.equippedGear.Ring1.lightRes || 0))) || 999)) ? "Ring2" : "Ring1";
        const mlSpec = buildSlotTradeSpec(ringSlot, sum, { requireManaLeech: true });
        helperAction = { label: `Step 1: Mana Leech Ring ↗`, url: mlSpec.url, title: `Buy a Mana Leech ring first (${mlSpec.budgetLabel}) so you can equip any higher-DPS Crossbow safely!` };
      }

      recs.push({
        slotKey: s.key,
        slotLabel: s.label,
        item: it,
        score,
        tierLabel,
        tierCls,
        reason: reasons.slice(0, 2).join(" · "),
        sim,
        spec,
        helperAction
      });
    }

    recs.sort((a, b) => b.score - a.score);

    // Unique recommendations (level-gated, skipping any already equipped)
    const equippedNames = new Set(Object.values(state.equippedGear).filter(Boolean).map(i => (i.name || "").toLowerCase()));
    const uniques = BUILD_UNIQUE_RECOMMENDATIONS
      .filter(u => lvl >= u.minLvl && lvl <= u.maxLvl && !equippedNames.has(u.name.toLowerCase()))
      .map(u => simulateUniqueSwap(u, sum))
      .sort((a, b) => b.fitScore - a.fitScore);

    return { recs, uniques };
  }

  function renderUpgradeAdvisor(sum) {
    const card = document.getElementById("upgradeAdvisorCard");
    if (!card) return;
    if (!sum || sum.equippedCount === 0) {
      card.innerHTML = `
        <div class="card-hdr">
          <div>
            <div class="card-title">Upgrade Advisor &amp; Market Finder</div>
            <div class="card-subtitle">Press <b>F6</b> and hover your equipped items with <b>Ctrl+C</b> — ARC Overdrive will simulate unequipping each slot, flag leech/resistance cliffs, and build PoB2-style Weighted Sum Trade 2 searches.</div>
          </div>
        </div>
      `;
      return;
    }

    const { recs, uniques } = computeUpgradeRecommendations(sum);
    const budgetKey = state.tradeBudget || "15ex";
    const viewMode = state.advisorView || "top";
    const top3 = recs.slice(0, 3);
    const topUnique = uniques[0] || null;

    const budgetPills = Object.values(TRADE_BUDGETS).map(b =>
      `<button type="button" class="seg-btn ${budgetKey === b.key ? "active" : ""}" data-adv-budget="${b.key}">${escHtml(b.label)}</button>`
    ).join("");

    const viewPills = [
      { k: "top", lbl: "Top 3 Priorities" },
      { k: "all", lbl: `All 9 Slots` },
      { k: "uniques", lbl: `Unique Swaps (${uniques.length})` }
    ].map(v =>
      `<button type="button" class="seg-btn ${viewMode === v.k ? "active" : ""}" data-adv-view="${v.k}">${escHtml(v.lbl)}</button>`
    ).join("");

    let bodyHtml = "";
    if (viewMode === "top") {
      bodyHtml = `
        <div class="advisor-grid">
          ${top3.map((r, idx) => {
            const curLine = r.item
              ? (r.slotKey === "Weapon"
                ? `${r.item.name} · ${r.item.totalDps} DPS · ilvl ${r.item.ilvl || "?"}`
                : `${r.item.name} · ilvl ${r.item.ilvl || "?"}${r.item.life ? ` · +${r.item.life} HP` : ""}`)
              : "Empty Slot";
            const trapHtml = r.sim.traps.slice(0, 1).map(t =>
              `<div class="advisor-cliff sev-${t.sev}">${t.sev === "good" ? "✓" : "⚠"} ${escHtml(t.text)}</div>`
            ).join("");
            const chipHtml = r.spec.chips.slice(0, 6).map(c => `<span class="adv-chip">${escHtml(c)}</span>`).join("");
            return `<div class="advisor-slot-card ${r.tierCls}">
              <div class="advisor-slot-top">
                <span class="advisor-rank">#${idx + 1} ${escHtml(r.slotLabel)}</span>
                <span class="pill pill-xs ${r.score >= 82 ? "pill-red" : (r.score >= 65 ? "pill-amber" : "pill-blue")}">${escHtml(r.tierLabel)}</span>
              </div>
              <div class="advisor-cur" title="${escHtml(curLine)}">${escHtml(curLine)}</div>
              <div class="advisor-why">${escHtml(r.reason)}</div>
              ${trapHtml}
              <div class="advisor-weights">${chipHtml}</div>
              <div class="advisor-actions">
                <a href="${escHtml(r.spec.url)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass advisor-cta" title="${escHtml(r.spec.sortMode)}">Find ${escHtml(r.slotLabel)} ↗</a>
                ${r.helperAction ? `<a href="${escHtml(r.helperAction.url)}" target="_blank" rel="noopener" class="btn btn-sm advisor-helper" title="${escHtml(r.helperAction.title)}">${escHtml(r.helperAction.label)}</a>` : ""}
              </div>
            </div>`;
          }).join("")}
        </div>
      `;
      if (topUnique) {
        const up = uniquePriceCache[topUnique.u.name];
        const priceBadge = up && up.found ? `<span class="pill pill-green pill-xs num">~${escHtml(up.label)}</span>` : `<span class="pill pill-xs">Unique</span>`;
        const deltaStr = topUnique.deltas.length ? topUnique.deltas.map(d => d.txt).join(" · ") : "Clean swap";
        const uUrl = buildUniqueTradeUrl(topUnique.u.name, topUnique.u.base, budgetKey);
        bodyHtml += `
          <div class="advisor-unique-spotlight">
            <div class="adv-spot-left">
              <span class="adv-spot-tag">★ UNIQUE PICK</span>
              <b style="color:#e89361;">${escHtml(topUnique.u.name)}</b>
              ${priceBadge}
              <span class="muted" style="font-size:11.5px;">→ ${escHtml(topUnique.targetLabel)} (${escHtml(topUnique.u.headline)}) · <span class="num">${escHtml(deltaStr)}</span></span>
            </div>
            <div class="adv-spot-right">
              <a href="${escHtml(uUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass">Trade 2 ↗</a>
              <button type="button" class="btn btn-sm btn-ghost" data-adv-view="uniques">All ${uniques.length} Uniques</button>
            </div>
          </div>
        `;
      }
    } else if (viewMode === "all") {
      bodyHtml = `
        <div class="advisor-list">
          ${recs.map((r, idx) => {
            const cur = r.item ? `${r.item.name}${r.slotKey === "Weapon" ? ` (${r.item.totalDps} DPS)` : (r.item.ilvl ? ` (ilvl ${r.item.ilvl})` : "")}` : "Empty";
            const trap = r.sim.traps[0];
            return `<div class="advisor-row">
              <div class="adv-row-main">
                <div class="adv-row-head">
                  <span class="num muted" style="width:20px;">#${idx + 1}</span>
                  <b style="color:var(--text);">${escHtml(r.slotLabel)}</b>
                  <span class="dim" style="font-size:11.5px;">${escHtml(cur)}</span>
                  <span class="pill pill-xs ${r.score >= 82 ? "pill-red" : (r.score >= 65 ? "pill-amber" : "pill-blue")}">${escHtml(r.tierLabel)}</span>
                </div>
                <div class="adv-row-sub">${escHtml(r.reason)}${trap ? ` · <span class="adv-inline-sev sev-${trap.sev}">${trap.sev === "good" ? "✓" : "⚠"} ${escHtml(trap.text)}</span>` : ""}</div>
                <div class="advisor-weights" style="margin-top:4px;">${r.spec.chips.map(c => `<span class="adv-chip">${escHtml(c)}</span>`).join("")}</div>
              </div>
              <div class="adv-row-btns">
                ${r.helperAction ? `<a href="${escHtml(r.helperAction.url)}" target="_blank" rel="noopener" class="btn btn-sm" title="${escHtml(r.helperAction.title)}">Leech Ring ↗</a>` : ""}
                <a href="${escHtml(r.spec.url)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass">Trade 2 ↗</a>
              </div>
            </div>`;
          }).join("")}
        </div>
      `;
    } else {
      bodyHtml = uniques.length ? `
        <div class="advisor-unique-grid">
          ${uniques.map(uRes => {
            const u = uRes.u;
            const up = uniquePriceCache[u.name];
            const priceHtml = up && up.found
              ? `<span class="pill pill-green pill-xs num">~${escHtml(up.label)}</span>`
              : `<span class="pill pill-xs dim">Check Trade</span>`;
            const iconHtml = up && up.iconUrl ? `<img class="adv-u-icon" src="${escHtml(up.iconUrl)}" alt="" loading="lazy" />` : "";
            const uUrl = buildUniqueTradeUrl(u.name, u.base, budgetKey);
            const deltaChips = uRes.deltas.length
              ? uRes.deltas.map(d => `<span class="adv-chip ${d.good ? "chip-good" : "chip-bad"}">${escHtml(d.txt)}</span>`).join("")
              : `<span class="adv-chip chip-good">Zero stat loss</span>`;
            const warnHtml = uRes.warnings.slice(0, 2).map(w =>
              `<div class="advisor-cliff sev-${w.sev}">⚠ ${escHtml(w.text)}</div>`
            ).join("");
            return `<div class="advisor-unique-card">
              <div class="adv-u-top">
                ${iconHtml}
                <div style="min-width:0;flex:1;">
                  <div class="adv-u-title">
                    <span class="adv-u-name">${escHtml(u.name)}</span>
                    ${priceHtml}
                  </div>
                  <div class="dim" style="font-size:11px;">${escHtml(u.base)} · Replaces ${escHtml(uRes.targetLabel)} (${escHtml(uRes.replacingNames)})</div>
                </div>
              </div>
              <div class="adv-u-gain">${escHtml(u.headline)}</div>
              <div class="advisor-why">${escHtml(u.why)}</div>
              <div class="advisor-weights">${deltaChips}</div>
              ${warnHtml}
              <div class="advisor-actions">
                <a href="${escHtml(uUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass advisor-cta">Buy ${escHtml(u.name)} on Trade 2 ↗</a>
              </div>
            </div>`;
          }).join("")}
        </div>
      ` : `<div class="subbox muted" style="text-align:center;">No pending leveling uniques for Level ${state.level} — focus on high-ilvl Rare weighted upgrades!</div>`;
    }

    card.innerHTML = `
      <div class="advisor-hdr">
        <div>
          <div class="card-title">Smart Upgrade Advisor &amp; Market Finder</div>
          <div class="card-subtitle">Simulates unequipping each slot · flags leech &amp; res cliffs · PoB2-style Weighted Sum Trade 2 searches</div>
        </div>
        <div class="advisor-controls">
          <div class="seg-group" role="group" aria-label="Advisor view">${viewPills}</div>
          <div class="seg-group" role="group" aria-label="Trade budget cap" title="Max price cap on Trade 2 (sorts by highest weighted score inside budget)">${budgetPills}</div>
        </div>
      </div>
      ${bodyHtml}
    `;

    card.querySelectorAll("[data-adv-budget]").forEach(btn => {
      btn.onclick = () => {
        state.tradeBudget = btn.dataset.advBudget;
        saveState();
        renderGear();
      };
    });
    card.querySelectorAll("[data-adv-view]").forEach(btn => {
      btn.onclick = () => {
        state.advisorView = btn.dataset.advView;
        saveState();
        renderUpgradeAdvisor(computeGearSummary());
      };
    });
    fetchUniqueAdvisorPrices();
  }

  function buildCustomRareTradeUrl(item, selectedSpecs) {
    const lg = (liveServerState && liveServerState.league) ? liveServerState.league : "Conquerors of Wraeclast";
    const typeMap = {
      Weapon: "weapon.crossbow", Helm: "armour.helmet", BodyArmour: "armour.chest",
      Gloves: "armour.gloves", Boots: "armour.boots", Amulet: "accessory.amulet",
      Ring: "accessory.ring", Belt: "accessory.belt", Charms: "flask.charm"
    };
    const filters = {};
    if (item.slot && typeMap[item.slot]) {
      filters.type_filters = { filters: { category: { option: typeMap[item.slot] } } };
    }
    if (item.isWeapon && item.totalDps > 0) {
      filters.equipment_filters = { filters: { dps: { min: Math.floor(item.totalDps * 0.85) } } };
    }
    const statFilters = (selectedSpecs || []).filter(Boolean).map(sp => ({ id: sp.id, value: { min: sp.min } }));
    const q = {
      query: {
        status: { option: "online" },
        filters,
        ...(statFilters.length ? { stats: [{ type: "and", filters: statFilters }] } : {})
      },
      sort: { price: "asc" }
    };
    return `https://www.pathofexile.com/trade2/search/poe2/${encodeURIComponent(lg)}?q=${encodeURIComponent(JSON.stringify(q))}`;
  }

  let selectedPaperdollSlot = null;

  function renderGear() {
    const sum = computeGearSummary();
    const icons = window.ARC_ICONS || {};
    const hdr = document.getElementById("headerXbowDps");
    const eqW = state.equippedGear.Weapon || state.equippedXbow;
    if (hdr) hdr.textContent = eqW ? `Crossbow: ${eqW.totalDps} DPS (${eqW.aps} APS)` : "Crossbow: —";

    const rColor = (v) => v >= 75 ? "var(--sage-bright)" : v >= 35 ? "var(--gold-bright)" : "var(--crimson-bright)";
    const coldTip = sum.charmRes.cold ? `Permanent Cold Resistance (+${sum.charmRes.cold}% temp on Cold hit via Charm)` : "Permanent Cold Resistance";
    const msTxt = sum.hasRandomMoveSpeed ? `~${sum.moveSpeed}% RNG` : `+${sum.moveSpeed}% Move`;
    const msTip = sum.hasRandomMoveSpeed ? "Movement Speed (Gamblesprint rolls 0–40% randomly on hit)" : "Movement Speed";
    document.getElementById("weaknessRadarBar").innerHTML = `
      <span class="res-chip num" title="Permanent Fire Resistance">${icons.fire || ""}<span style="color:${rColor(sum.fireRes)}">${sum.fireRes}%</span></span>
      <span class="res-chip num" title="${escHtml(coldTip)}">${icons.cold || ""}<span style="color:${rColor(sum.coldRes)}">${sum.coldRes}%</span></span>
      <span class="res-chip num" title="Permanent Lightning Resistance">${icons.light || ""}<span style="color:${rColor(sum.lightRes)}">${sum.lightRes}%</span></span>
      <span class="res-chip num" title="Chaos Resistance">${icons.chaos || ""}<span style="color:${sum.chaosRes >= 20 ? "var(--sage-bright)" : "var(--text-2)"}">${sum.chaosRes}%</span></span>
      <span class="res-sep"></span>
      <span class="res-chip num" title="Spirit (Next buff tier: ${sum.nextSpiritTier} for ${escHtml(sum.nextSpiritBuff)})">${icons.spirit || ""}<span style="color:var(--gold-bright)">${sum.spirit} Spirit</span></span>
      <span class="res-chip num" title="${escHtml(msTip)}">${icons.boot || ""}<span style="color:${(!sum.hasRandomMoveSpeed && sum.moveSpeed >= 15) ? "var(--sage-bright)" : "var(--gold)"}">${msTxt}</span></span>
    `;

    // Single-line Crossbow Sustained DPS Telemetry
    const dpsStrip = document.getElementById("xbowDpsBreakdown");
    if (dpsStrip) {
      const xm = eqW ? computeEffectiveXbowMetrics(eqW) : null;
      if (xm) {
        dpsStrip.style.display = "flex";
        dpsStrip.innerHTML = `
          <span class="dps-inline-lbl">CROSSBOW SUSTAINED DPS:</span>
          <span class="dps-inline-val">${xm.sheetDps} Sheet</span>
          <span>→</span>
          <span class="dps-inline-val dps-inline-hi">${xm.scaledDps} Tree-Scaled</span>
          <span>·</span>
          <span class="dps-inline-val">${xm.effAps} APS</span>
          <span>·</span>
          <span class="dps-inline-val">${xm.effReload}s Reload</span>
          <span class="dim num">(${xm.uptimePct}% up)</span>
        `;
      } else {
        dpsStrip.style.display = "flex";
        dpsStrip.innerHTML = `<span class="dps-inline-lbl">CROSSBOW:</span><span class="dim">Hover weapon + Ctrl+C to calculate Tree-Scaled DPS</span>`;
      }
    }

    // Boss Readiness Strip
    const brEl = document.getElementById("bossReadinessStrip");
    if (brEl) {
      const lvl = state.level || 1;
      let bossName = "", checks = [];
      if (lvl <= 19) {
        bossName = "Act 1 Boss: Count Geonor";
        checks = [
          { ok: sum.coldRes >= 35, label: `Cold Res ${sum.coldRes}%/35%` },
          { ok: sum.moveSpeed >= 10, label: `Boots MS +${sum.moveSpeed}%` },
          { ok: !!state.equippedGear.Charms, label: state.equippedGear.Charms ? "Charm Equipped" : "Thawing Charm" }
        ];
      } else if (lvl <= 34) {
        bossName = "Act 2 Boss: Jamanra";
        checks = [
          { ok: sum.lightRes >= 45, label: `Light Res ${sum.lightRes}%/45%` },
          { ok: sum.hasManaLeech || sum.hasManaOnHit, label: (sum.hasManaLeech || sum.hasManaOnHit) ? "Mana Sustain OK" : "Need Mana Leech" },
          { ok: sum.moveSpeed >= 15 && !sum.hasRandomMoveSpeed, label: sum.hasRandomMoveSpeed ? "RNG Boots MS" : `Boots MS +${sum.moveSpeed}%` }
        ];
      } else if (lvl <= 48) {
        bossName = "Act 3 Bosses: Ignagduk & Doryani";
        checks = [
          { ok: sum.fireRes >= 50, label: `Fire Res ${sum.fireRes}%/50%` },
          { ok: sum.coldRes >= 30, label: `Cold Res ${sum.coldRes}%/30%` },
          { ok: sum.spirit >= 60, label: `Spirit ${sum.spirit}/60` },
          { ok: sum.hasManaLeech || sum.hasManaOnHit, label: (sum.hasManaLeech || sum.hasManaOnHit) ? "Mana Sustain OK" : "Need Mana Leech" }
        ];
      } else {
        bossName = "Endgame Readiness";
        checks = [
          { ok: sum.fireRes >= 75 && sum.coldRes >= 75 && sum.lightRes >= 75, label: "75% All Ele Res" },
          { ok: sum.spirit >= 100, label: `Spirit ${sum.spirit}/120` },
          { ok: sum.moveSpeed >= 25 && !sum.hasRandomMoveSpeed, label: `MS +${sum.moveSpeed}%` }
        ];
      }
      if (sum.equippedCount > 0) {
        brEl.style.display = "flex";
        brEl.innerHTML = `
          <div><b style="font-family:var(--font-display);font-size:12px;color:var(--gold);">${escHtml(bossName)}</b></div>
          <div class="boss-ready-checks">
            ${checks.map(c => `<span class="pill ${c.ok ? "pill-green" : "pill-red"} pill-xs">${c.ok ? "✓" : "✕"} ${escHtml(c.label)}</span>`).join("")}
          </div>
        `;
      } else {
        brEl.style.display = "none";
      }
    }

    // Keep heads-up strip minimal (only critical res/mana warnings, since Upgrade Advisor handles outdated slots)
    const critWarnings = sum.warnings.filter(w => !/is outdated/i.test(w)).slice(0, 1);
    document.getElementById("weaknessAlertsBox").innerHTML = critWarnings.map(w =>
      `<div class="subbox" style="border-color:#7d3636;background:var(--crimson-bg);color:#f3c4c4;font-size:12px;"><b>Heads up:</b> ${escHtml(w)}</div>`
    ).join("");

    // Render Build-Aware Upgrade Advisor & Weighted Trade 2 Finder
    renderUpgradeAdvisor(sum);

    // Authentic PoE 2 Equipment Paperdoll
    const slotMeta = Object.fromEntries(GEAR_SLOTS.map(s => [s.key, s]));
    function renderPdSlot(key, extraCls = "") {
      const s = slotMeta[key] || { key, label: key };
      const it = state.equippedGear[key];
      const tradeUrl = buildSlotTradeUrl(key, sum);
      const artSvg = (icons.slots && icons.slots[key]) ? icons.slots[key] : "";
      const isSel = selectedPaperdollSlot === key;
      if (!it) {
        return `<div class="pd-slot empty ${extraCls}" data-inspect-slot="${key}">
          <div class="pd-corner-actions">
            <a href="${escHtml(tradeUrl)}" target="_blank" rel="noopener" class="pd-micro-btn" title="Search weighted Trade 2 upgrades for ${s.label}">↗</a>
          </div>
          ${artSvg}
          <div class="pd-kicker">${s.label}</div>
        </div>`;
      }
      const rarLow = (it.rarity || "normal").toLowerCase();
      const rarCls = rarLow === "unique" ? "rarity-unique" : (rarLow === "rare" ? "rarity-rare" : (rarLow === "magic" ? "rarity-magic" : ""));
      const stale = it.ilvl && key !== "Charms" && key !== "Weapon" && ((state.level || 1) - it.ilvl >= 12);
      const msLbl = itemIsRandomMs(it) ? `0–40% RNG MS` : (it.moveSpeed ? `+${it.moveSpeed}% MS` : "");
      const statLine = key === "Weapon"
        ? (() => { const xm = computeEffectiveXbowMetrics(it); return xm ? `${xm.scaledDps} DPS` : `${it.totalDps} DPS`; })()
        : [msLbl, it.life ? `+${it.life} Life` : "", (it.fireRes || it.coldRes || it.lightRes) ? `${it.totalEleRes >= 0 ? "+" : ""}${it.totalEleRes}% Res` : "", it.spirit ? `+${it.spirit} Sp` : ""].filter(Boolean).slice(0, 2).join(" · ") || `ilvl ${it.ilvl || "?"}`;
      const visual = (it.price && it.price.iconUrl)
        ? `<img class="slot-item-img" src="${escHtml(it.price.iconUrl)}" alt="" loading="lazy" />`
        : artSvg;
      return `<div class="pd-slot ${rarCls} ${stale ? "stale" : ""} ${isSel ? "selected" : ""} ${extraCls}" data-inspect-slot="${key}" title="${escHtml(it.displayName)} — click to inspect">
        <div class="pd-corner-actions">
          <a href="${escHtml(tradeUrl)}" target="_blank" rel="noopener" class="pd-micro-btn" title="Search weighted Trade 2 upgrades for ${s.label}" onclick="event.stopPropagation()">↗</a>
          <button type="button" data-clear-slot="${key}" class="pd-micro-btn clear-slot-btn" title="Clear ${s.label}">×</button>
        </div>
        ${visual}
        <div class="pd-name">${escHtml(it.name || it.displayName)}</div>
        <div class="pd-stat num">${escHtml(statLine)}</div>
      </div>`;
    }

    const grid = document.getElementById("paperdollGrid");
    grid.innerHTML = `
      ${renderPdSlot("Weapon", "pd-weapon")}
      <div class="pd-helm-amulet">
        ${renderPdSlot("Helm")}
        ${renderPdSlot("Amulet")}
      </div>
      <div class="pd-slot locked-offhand pd-offhand" title="Two-Handed Crossbow locks the offhand slot">
        ${icons.lock || ""}
        <div class="pd-kicker" style="margin-top:6px;">Offhand</div>
        <div class="pd-stat">2H Locked</div>
      </div>
      ${renderPdSlot("BodyArmour", "pd-body")}
      ${renderPdSlot("Gloves", "pd-gloves")}
      <div class="pd-belt-rings">
        ${renderPdSlot("Ring1")}
        ${renderPdSlot("Belt")}
        ${renderPdSlot("Ring2")}
      </div>
      ${renderPdSlot("Boots", "pd-boots")}
      ${renderPdSlot("Charms", "pd-charms")}
    `;

    grid.querySelectorAll(".clear-slot-btn").forEach(b => {
      b.onclick = (e) => {
        e.stopPropagation();
        delete state.equippedGear[b.dataset.clearSlot];
        if (b.dataset.clearSlot === "Weapon") state.equippedXbow = null;
        if (selectedPaperdollSlot === b.dataset.clearSlot) selectedPaperdollSlot = null;
        saveState(); renderGear(); syncHud();
      };
    });
    grid.querySelectorAll("[data-inspect-slot]").forEach(el => {
      el.onclick = () => {
        const k = el.dataset.inspectSlot;
        const eqItem = state.equippedGear[k];
        if (!eqItem) return;
        selectedPaperdollSlot = k;
        const clone = { ...eqItem, _equippedSlotKey: k };
        if (!clone.headline) clone.headline = `Equipped ${slotMeta[k] ? slotMeta[k].label : k}`;
        clone.verdictColor = "var(--gold-bright)";
        state.lastEvaluated = clone;
        renderGear();
      };
    });

    const box = document.getElementById("gearEvalResult");
    const item = state.lastEvaluated || state.equippedGear.Weapon || Object.values(state.equippedGear)[0];
    if (!item) return;
    const matchedEqEntry = Object.entries(state.equippedGear).find(([, eq]) => eq && eq.raw && item.raw && eq.raw === item.raw);
    const isAlreadyEq = !!matchedEqEntry;
    const eqSlotKey = item._equippedSlotKey || (matchedEqEntry ? matchedEqEntry[0] : null);
    let eqBtns = "";
    if (!isAlreadyEq) {
      if (item.slot === "Ring") eqBtns = `<button id="equipR1" class="btn btn-sm btn-green" type="button">Equip Ring 1</button> <button id="equipR2" class="btn btn-sm" type="button">Equip Ring 2</button>`;
      else if (item.slot) eqBtns = `<button id="equipSlotBtn" class="btn btn-sm btn-green" type="button">Equip ${item.slot}</button>`;
    } else {
      eqBtns = `<span class="pill pill-green pill-xs">Equipped</span>`;
    }
    if (item.isShadowLoot) {
      eqBtns += ` <button id="copyCoopPingBtn" class="btn btn-sm" type="button">Party Ping</button>`;
    }

    const rarLow = (item.rarity || "rare").toLowerCase();
    const rarCls = rarLow === "unique" ? "rarity-unique" : (rarLow === "magic" ? "rarity-magic" : (rarLow === "normal" ? "rarity-normal" : "rarity-rare"));

    const priceRow = item.price ? `<div class="poe-price-bar">
      <span style="display:inline-flex;align-items:center;gap:6px;">${icons.coin || ""}<b>${escHtml(item.price.label)}</b> <span class="dim" style="font-size:11px;">(${escHtml(item.price.league)})</span></span>
      ${item.price.tradeUrl ? `<a href="${escHtml(item.price.tradeUrl)}" target="_blank" rel="noopener" class="btn btn-sm btn-brass" style="text-decoration:none;">Trade 2 ↗</a>` : ""}
    </div>` : "";

    // Build-Aware Swap Impact & Weighted Upgrade Bar for any inspected equipped slot
    let swapImpactBox = "";
    if (eqSlotKey && eqSlotKey !== "Charms") {
      const sim = simulateUnequipSlot(eqSlotKey, sum);
      const spec = buildSlotTradeSpec(eqSlotKey, sum, { sim });
      const slotLbl = (slotMeta[eqSlotKey] && slotMeta[eqSlotKey].label) || eqSlotKey;
      const impactBits = [];
      if (sim.dFire) impactBits.push(`Fire ${sim.afterFire}% (${sim.dFire > 0 ? "+" : ""}${sim.dFire}%)`);
      if (sim.dCold) impactBits.push(`Cold ${sim.afterCold}% (${sim.dCold > 0 ? "+" : ""}${sim.dCold}%)`);
      if (sim.dLight) impactBits.push(`Light ${sim.afterLight}% (${sim.dLight > 0 ? "+" : ""}${sim.dLight}%)`);
      if (sim.dLife) impactBits.push(`Life ${sim.dLife}`);
      if (sim.dSpirit) impactBits.push(`Spirit ${sim.dSpirit}`);
      const trapsHtml = sim.traps.slice(0, 2).map(t =>
        `<div class="advisor-cliff sev-${t.sev}">${t.sev === "good" ? "✓" : "⚠"} ${escHtml(t.text)}</div>`
      ).join("");
      swapImpactBox = `
        <div class="inspector-swap-box">
          <div class="inspector-swap-hdr">
            <span class="inspector-swap-lbl">IF UNEQUIPPED (${escHtml(slotLbl.toUpperCase())})</span>
            <span class="dim num" style="font-size:11px;">${escHtml(impactBits.length ? impactBits.join(" · ") : "No resist/life drop")}</span>
          </div>
          ${trapsHtml}
          <div class="advisor-weights">${spec.chips.map(c => `<span class="adv-chip">${escHtml(c)}</span>`).join("")}</div>
          <a href="${escHtml(spec.url)}" target="_blank" rel="noopener" class="btn btn-brass poe-trade-cta" style="text-decoration:none;text-align:center;">FIND WEIGHTED ${escHtml(slotLbl.toUpperCase())} UPGRADE (${escHtml(spec.budgetLabel)}) ↗</a>
        </div>
      `;
    }

    let affixBlock = "";
    if (item.parsedMods && item.parsedMods.length > 0 && (item.rarity === "Rare" || item.rarity === "Magic")) {
      const maxAf = item.rarity === "Magic" ? 1 : 3;
      const summaryLeft = item.hasAdvancedTiers
        ? `<span>Prefixes <b class="num" style="color:var(--text);">${item.prefixCount}/${maxAf}</b> · Suffixes <b class="num" style="color:var(--text);">${item.suffixCount}/${maxAf}</b></span>
           <span class="dim">${escHtml((item.openPrefixes > 0 || item.openSuffixes > 0)
             ? `${item.openPrefixes ? `${item.openPrefixes} Open Pre` : ""}${item.openPrefixes && item.openSuffixes ? " · " : ""}${item.openSuffixes ? `${item.openSuffixes} Open Suf` : ""}`
             : "Full affixes")}</span>`
        : `<span class="dim">Press <b>Ctrl+Alt+C</b> (or <b>Ctrl+D</b>) in PoE 2 for exact T1–T10 tiers.</span>`;
      const hasSearchable = item.parsedMods.some(m => m.tradeSpec);
      let pIdx = 0, sIdx = 0;
      affixBlock = `
        <div class="affix-summary-row">${summaryLeft}</div>
        <div class="mod-check-list">
          ${item.parsedMods.map((m, idx) => {
            const tCls = m.tier === 1 ? "tier-t1" : (m.tier === 2 ? "tier-t2" : "tier-mid");
            const tLbl = m.tier > 0 ? `T${m.tier}` : "Mod";
            const kindLbl = m.kind === "Prefix" ? `P${++pIdx}` : (m.kind === "Suffix" ? `S${++sIdx}` : "M");
            const chk = m.tradeSpec ? `<input type="checkbox" class="mod-trade-chk" data-midx="${idx}" ${m.tradeSpec.defaultChecked ? "checked" : ""} />` : `<span style="width:14px;display:inline-block;"></span>`;
            return `<label class="mod-check-row ${m.isTopTier ? "top-tier" : ""}">
              ${chk}
              <span class="affix-kind">${kindLbl}</span>
              <span style="flex:1;min-width:0;color:var(--text);">${escHtml(m.text)}</span>
              <span class="tier-tag ${tCls}">${tLbl}</span>
              ${m.tradeSpec ? `<span class="dim num" style="font-size:10.5px;">≥${m.tradeSpec.min}</span>` : ""}
            </label>`;
          }).join("")}
        </div>
        ${hasSearchable ? `<button id="searchCheckedModsBtn" class="btn poe-trade-cta" type="button">Price-Check Checked Mods on Trade 2 ↗</button>` : ""}
      `;
    }

    // Extract clean Unique/Explicit modifier lines when item is Unique (so Unique cards look rich like PoE 2!)
    let uniqueModLinesHtml = "";
    if (item.rarity === "Unique" && item.raw) {
      const uLines = [];
      const rl = item.raw.split(/\r?\n/);
      for (let i = 0; i < rl.length; i++) {
        const t = rl[i].trim();
        if (/^\{\s*(?:Unique|Implicit)\s+Modifier/i.test(t)) {
          let j = i + 1;
          const acc = [];
          while (j < rl.length) {
            const nx = rl[j].trim();
            if (!nx || nx.startsWith("{") || nx.startsWith("----")) break;
            acc.push(nx.replace(/\(\-?\d+(?:\.\d+)?\-\-?\d+(?:\.\d+)?\)/g, ""));
            j++;
          }
          if (acc.length) uLines.push(acc.join(" "));
        }
      }
      if (uLines.length) {
        uniqueModLinesHtml = `<div style="border-top:1px solid #2b241d;padding-top:8px;display:flex;flex-direction:column;gap:4px;text-align:center;font-size:12px;color:#b7c6e0;">
          ${uLines.map(l => `<div>${escHtml(l)}</div>`).join("")}
        </div>`;
      }
    }

    const baseLine = [item.base || item.itemClass, item.ilvl ? `ilvl ${item.ilvl}` : "", item.isWeapon ? `${item.totalDps} Sheet DPS · ${item.aps} APS` : ""].filter(Boolean).join(" · ");
    box.innerHTML = `
      <div class="poe-tooltip-card ${rarCls}">
        <div class="poe-tt-banner">
          <div class="poe-tt-name">${escHtml(item.name || item.displayName)}</div>
          <div class="poe-tt-base">${escHtml(baseLine)}</div>
        </div>
        <div class="poe-tt-body">
          <div class="poe-verdict-row">
            <div>
              <div class="poe-verdict-text" style="color:${item.verdictColor || "var(--gold-bright)"};">${escHtml(item.headline || item.displayName)}</div>
              ${item.advisorNote ? `<div class="muted" style="font-size:11.5px;margin-top:2px;">${escHtml(item.advisorNote)}</div>` : ""}
            </div>
            <div style="display:flex;gap:5px;flex-wrap:wrap;">${eqBtns}</div>
          </div>
          ${item.tags && item.tags.length ? `<div style="display:flex;flex-wrap:wrap;gap:5px;">${item.tags.map(t => `<span class="pill">${escHtml(t)}</span>`).join("")}</div>` : ""}
          ${uniqueModLinesHtml}
          ${swapImpactBox}
          ${affixBlock}
          ${priceRow}
        </div>
      </div>
    `;
    const scm = document.getElementById("searchCheckedModsBtn");
    if (scm) {
      scm.onclick = () => {
        const chosen = [];
        box.querySelectorAll(".mod-trade-chk:checked").forEach(cb => {
          const mod = item.parsedMods[Number(cb.dataset.midx)];
          if (mod && mod.tradeSpec) chosen.push(mod.tradeSpec);
        });
        const url = buildCustomRareTradeUrl(item, chosen);
        openExternalUrl(url);
      };
    }
    const eb = document.getElementById("equipSlotBtn");
    if (eb) eb.onclick = () => equipToSlot(item, item.slot);
    const r1 = document.getElementById("equipR1");
    if (r1) r1.onclick = () => equipToSlot(item, "Ring1");
    const r2 = document.getElementById("equipR2");
    if (r2) r2.onclick = () => equipToSlot(item, "Ring2");
    const ccp = document.getElementById("copyCoopPingBtn");
    if (ccp) {
      ccp.onclick = () => {
        const summary = (item.tags || []).filter(t => !t.startsWith("Co-Op")).slice(0, 3).join(", ");
        copyText(`%Picked up a ${item.rarity} ${item.itemClass} for party: ${item.displayName}${summary ? " (" + summary + ")" : ""}`, "Copied party loot callout!");
      };
    }
  }

  function equipToSlot(item, slotKey, silent = false) {
    state.equippedGear[slotKey] = item;
    if (slotKey === "Weapon") state.equippedXbow = item;
    saveState();
    if (!silent) { renderGear(); syncHud(); showToast(`Equipped ${item.name} → ${slotKey}`); }
  }

  async function fetchPriceAsync(item) {
    if (!isLocalBridge || !item) return;
    try {
      const qs = new URLSearchParams({ name: item.name || "", type: item.base || "", rarity: item.rarity || "", itemClass: item.itemClass || "" });
      const p = await (await apiFetch(`/api/price?${qs}`, { cache: "no-store" })).json();
      if (state.lastEvaluated && state.lastEvaluated.raw === item.raw) {
        state.lastEvaluated.price = p;
        saveState(); renderGear(); syncHud();
      }
    } catch (_) {}
  }

  function evaluateItem(raw, fromClip = false) {
    const item = parsePoE2Item(raw);
    if (!item) return;
    state.lastEvaluated = item;
    lastItemAlertUntil = Date.now() + 9500;
    const eqW = state.equippedGear.Weapon || state.equippedXbow;
    let headline = item.displayName, detail = "", color = "#38bdf8";

    const icLow = (item.itemClass || "").toLowerCase();
    const lvl = state.level || 1;

    // 1. Uncut Skill / Support / Spirit Gem Advisor
    if (/uncut.*gem/i.test(item.itemClass) || /uncut (skill|support|spirit) gem/i.test(item.name)) {
      const gemLvlM = raw.match(/Level:\s*(\d+)/i);
      const gTier = gemLvlM ? Number(gemLvlM[1]) : (item.ilvl || 1);
      if (/support/i.test(item.itemClass + " " + item.name)) {
        headline = `Uncut Support Gem (Tier ${gTier})`;
        if (lvl < 20) {
          detail = "Cut #1: Rapid Attacks I (Green) · #2 Ammo Conservation I (Green) · #3 Chain II (Green) · #4 Precision II (Herald)";
        } else if (lvl < 31) {
          detail = "Cut #1: Momentum (Green) · #2 Streamlined Rounds (Green, Lvl 22) · #3 Electrocute (Green, Lvl 24) · #4 Pierce II (Galvanic)";
        } else {
          detail = "Cut #1: Nimble Reload (Green) · #2 Fresh Clip (Red, Shockburst) · #3 Primal Armament II · #4 Close Combat II (Lvl 45)";
        }
        item.advisorNote = "Keep GREEN supports most numerous across your sockets for Gemling's Gem Studded (40% less firing move penalty).";
        color = "#34d399";
      } else if (/spirit/i.test(item.itemClass + " " + item.name)) {
        headline = `Uncut Spirit Gem (Lvl ${gTier})`;
        if (lvl < 18) detail = "Priority #1: Upgrade Herald of Thunder (30 Spirit — make sure it is toggled ON in G!)";
        else if (lvl < 26) detail = "Priority #1: Herald of Thunder · #2: Cut Wind Dancer (30 Spirit — turn on at 60 Spirit in Act 3 Azak Bog)";
        else if (lvl < 58) detail = "Priority #1: Herald of Thunder · #2: Wind Dancer · #3: Combat Frenzy (turn on at 90–100 Spirit in Act 5)";
        else detail = "Priority #1: Charge Regulation (120 Spirit Overdrive) · #2: Herald of Thunder · #3: Wind Dancer · #4: Combat Frenzy";
        item.advisorNote = detail;
        color = "#38bdf8";
      } else {
        headline = `Uncut Skill Gem (Lvl ${gTier})`;
        if (lvl < 14) detail = "Pre-14: Permafrost Bolts + Fragmentation Rounds. Save a Level 5+ Uncut Gem for Rapid Shot at Level 14!";
        else if (lvl < 31) detail = "Priority #1: Rapid Shot (keep 1–2 lvls behind if mana is tight) · #2: Galvanic Rounds · STOP leveling Permafrost/Frag!";
        else if (lvl < 41) detail = "Priority #1: Rapid Shot · #2: Shockburst Shards (Boss Melter!) · #3: Galvanic Rounds";
        else detail = "Priority #1: Rapid Shot (push 20% Quality!) · #2: Shockburst Shards · #3: Galvanic Rounds · #4: Emergency Reload";
        item.advisorNote = detail;
        color = "#f5b942";
      }
    }
    // 2. Endgame Waystone Danger Scanner
    else if (/waystone/i.test(icLow)) {
      const badMods = [];
      if (/cannot leech|monsters cannot be leeched/i.test(raw)) badMods.push("CANNOT LEECH (bricks Rapid Shot mana & Voracious!)");
      if (/less recovery rate/i.test(raw)) badMods.push("Less Recovery Rate");
      if (/temporal chains/i.test(raw)) badMods.push("Temporal Chains (slows Attack Speed)");
      if (/less evasion/i.test(raw)) badMods.push("Less Evasion");
      if (/elemental weakness/i.test(raw)) badMods.push("Elemental Weakness");
      if (/penetrates.*elemental resistance/i.test(raw)) badMods.push("Monster Ele Penetration");
      if (badMods.length) {
        headline = `DANGEROUS WAYSTONE (${badMods.length} brick mod${badMods.length > 1 ? "s" : ""})`;
        detail = badMods.join(" · ");
        item.advisorNote = "Reroll or skip this Waystone for ARC Overdrive.";
        color = "#f87171";
      } else {
        headline = "SAFE WAYSTONE ✓ — Good to Run!";
        detail = `${item.displayName} — no build-breaker mods detected`;
        color = "#34d399";
      }
    }
    // 3. Flask & Charm Inspector
    else if (/life flask|mana flask|charm/i.test(icLow)) {
      const tips = [];
      if (item.rarity === "Normal") tips.push("WHITE/UNROLLED — hit with Transmutation + Augmentation!");
      if (/mana flask/i.test(icLow)) {
        if (!/charges.*per second|reduced charges/i.test(raw)) tips.push("Roll Charges/sec or Reduced Charges Used");
        if (!/increased amount/i.test(raw)) tips.push("Roll Increased Amount Recovered");
        headline = tips.length ? `Mana Flask — Needs Upgrade/Roll` : `Solid Mana Flask ✓`;
      } else if (/life flask/i.test(icLow)) {
        if (!/instant/i.test(raw)) tips.push("Roll Instant Recovery on Low Life");
        headline = tips.length ? `Life Flask — Roll for Instant Recovery` : `Solid Life Flask ✓`;
      } else {
        const isTopCharm = /thawing|stone|amethyst|grounding/i.test(item.displayName);
        headline = isTopCharm ? `Great Build Charm ✓ · ${item.displayName}` : `Charm · ${item.displayName}`;
        if (!isTopCharm) tips.push("Priority Charms: Thawing (Freeze Immune) & Stone (Stun Immune)");
      }
      if (item.ilvl && (lvl - item.ilvl >= 10) && !/charm/i.test(icLow)) tips.push(`Base ilvl ${item.ilvl} is behind Lvl ${lvl}`);
      detail = tips.length ? tips.join(" · ") : (item.tags.slice(0, 2).join(" · ") || item.displayName);
      item.advisorNote = detail;
      color = tips.length ? "#f5b942" : "#34d399";
    }
    // 4. Weapons & Equipment (uses Tree-Scaled Sustained DPS for Crossbows!)
    else if (item.isWeapon) {
      const mNew = computeEffectiveXbowMetrics(item);
      const mEq = (eqW && eqW.isWeapon) ? computeEffectiveXbowMetrics(eqW) : null;
      if (mEq && mNew && mEq.scaledDps > 0 && item.isCrossbow) {
        const pct = ((mNew.scaledDps - mEq.scaledDps) / mEq.scaledDps) * 100;
        headline = `${pct >= 0 ? "+" : ""}${pct.toFixed(1)}% ${pct >= 2 ? "Upgrade" : pct <= -2 ? "Downgrade" : "Sidegrade"} · ${mNew.scaledDps} Scaled DPS`;
        detail = `${item.displayName} (${item.totalDps} sheet · ${mNew.effAps} APS · ${mNew.effReload}s reload)`;
        color = pct >= 2 ? "#34d399" : pct <= -2 ? "#f87171" : "#f5b942";
      } else {
        headline = `${item.totalDps} Sheet DPS${mNew ? ` (${mNew.scaledDps} Scaled)` : ""}`;
        detail = `${item.displayName} (${item.aps} APS)`;
      }
    } else {
      const eqS = item.slot && item.slot !== "Ring" ? state.equippedGear[item.slot] : null;
      if (eqS) {
        const d = [];
        if ((item.moveSpeed || 0) !== (eqS.moveSpeed || 0)) d.push(`${item.moveSpeed - eqS.moveSpeed > 0 ? "+" : ""}${item.moveSpeed - eqS.moveSpeed}% MS`);
        if ((item.life || 0) !== (eqS.life || 0)) d.push(`${item.life - eqS.life > 0 ? "+" : ""}${item.life - eqS.life} HP`);
        if ((item.totalEleRes || 0) !== (eqS.totalEleRes || 0)) d.push(`${item.totalEleRes - eqS.totalEleRes > 0 ? "+" : ""}${item.totalEleRes - eqS.totalEleRes}% Res`);
        const net = (item.moveSpeed - eqS.moveSpeed) * 3 + (item.totalEleRes - eqS.totalEleRes) + (item.life - eqS.life) * 0.5;
        headline = `${net >= 10 ? "Upgrade" : net <= -10 ? "Downgrade" : "Sidegrade"} · ${item.itemClass}`;
        detail = d.length ? `vs Equipped: ${d.join(" · ")}` : (item.tags.slice(0, 3).join(" · ") || item.displayName);
        color = net >= 10 ? "#34d399" : net <= -10 ? "#f87171" : "#f5b942";
      } else {
        headline = item.isShadowLoot ? `Co-op Shadow Drop · ${item.itemClass}` : `${item.rarity} ${item.itemClass}`;
        detail = item.tags.slice(0, 3).join(" · ") || item.displayName;
      }
    }
    item.headline = headline; item.detail = detail; item.verdictColor = color;
    saveState(); renderGear(); updateTreeLiveBanner(); syncHud();
    if (fromClip) showToast(headline);
    fetchPriceAsync(item);
  }

  function autoEquipFromScan(raw) {
    const item = parsePoE2Item(raw);
    if (!item || !item.slot) return;
    let target = item.slot;
    if (target === "Ring") {
      const r1 = state.equippedGear.Ring1;
      target = (!r1 || r1.raw === item.raw) ? "Ring1" : "Ring2";
    }
    equipToSlot(item, target, true);
    const cnt = Object.keys(state.equippedGear).length;
    item.headline = `Equipped [${cnt}/10] → ${target}`;
    item.detail = `${item.displayName}${item.tags.length ? " · " + item.tags.slice(0, 2).join(" · ") : ""}`;
    item.verdictColor = "#34d399";
    state.lastEvaluated = item;
    lastItemAlertUntil = Date.now() + 7000;
    saveState(); renderGear(); updateTreeLiveBanner(); syncHud();
  }

  function importRecentLoadout(onlyMissing = false) {
    const recent = (liveServerState && liveServerState.recentClipboardItems) ? liveServerState.recentClipboardItems : [];
    if (!recent.length) {
      if (!onlyMissing) showToast("Press F6 in PoE 2 and hover equipped gear with Ctrl+C.");
      return;
    }
    let count = 0;
    for (const entry of [...recent].reverse()) {
      if (!entry || !entry.raw) continue;
      const item = parsePoE2Item(entry.raw);
      if (!item || !item.slot) continue;
      let target = item.slot;
      if (target === "Ring") target = (!state.equippedGear.Ring1 || state.equippedGear.Ring1.raw === item.raw) ? "Ring1" : "Ring2";
      const ex = state.equippedGear[target];
      const isSample = ex && ex.name === "Rust Fang" && ex.ilvl === 10;
      if (!onlyMissing || !ex || isSample) {
        state.equippedGear[target] = item;
        if (target === "Weapon") state.equippedXbow = item;
        count++;
      }
    }
    if (count > 0) {
      saveState(); renderGear(); syncHud();
      if (!onlyMissing) showToast(`Imported ${count} equipped slots`);
    }
  }

  // =========================================================================
  // SKILLS, ZONE, LIVE BOSS BANNER, ACTS, TELEMETRY & HUD SYNC
  // =========================================================================
  function renderLevelUpgradeRoadmap() {
    const listEl = document.getElementById("levelUpgradeList");
    const duePill = document.getElementById("upgradeDuePill");
    const tabPip = document.getElementById("skillsDueBadge");
    if (!listEl) return;

    const lvl = state.level || 1;
    const filter = state.upgradeFilter || "due";
    const dueItems = [];
    const currentTierDue = [];
    for (const tier of LEVEL_UPGRADE_ROADMAP) {
      for (const it of tier.items) {
        if (lvl >= tier.minLvl && !state.checkedUpgrades[it.id]) {
          dueItems.push(it);
          if (lvl <= tier.maxLvl) currentTierDue.push(it);
        }
      }
    }

    if (tabPip) {
      const pipCount = currentTierDue.length > 0 ? currentTierDue.length : dueItems.length;
      if (pipCount > 0) {
        tabPip.textContent = String(pipCount);
        tabPip.style.display = "inline-flex";
      } else {
        tabPip.style.display = "none";
      }
    }

    if (duePill) {
      if (currentTierDue.length > 0) {
        duePill.className = "pill pill-amber";
        duePill.textContent = `${currentTierDue.length} NEW at Lvl ${lvl}${dueItems.length > currentTierDue.length ? ` · ${dueItems.length} total due` : ""}`;
      } else if (dueItems.length > 0) {
        duePill.className = "pill pill-amber";
        duePill.textContent = `${dueItems.length} upgrade${dueItems.length > 1 ? "s" : ""} due`;
      } else {
        const nextTier = LEVEL_UPGRADE_ROADMAP.find(t => t.minLvl > lvl);
        duePill.className = "pill pill-green";
        duePill.textContent = nextTier ? `Caught up · Next at ${nextTier.label}` : "All Endgame Upgrades Done";
      }
    }

    // Sync filter button highlights
    const fg = document.getElementById("upgradeFilterGroup");
    if (fg) {
      fg.querySelectorAll("[data-upfilter]").forEach(b => b.classList.toggle("active", b.dataset.upfilter === filter));
    }
    const tickPastBtn = document.getElementById("tickPastUpgradesBtn");
    if (tickPastBtn) {
      const hasUntickedPast = LEVEL_UPGRADE_ROADMAP.some(t => t.maxLvl < lvl && t.items.some(it => !state.checkedUpgrades[it.id]));
      tickPastBtn.style.display = hasUntickedPast ? "inline-flex" : "none";
    }

    let tiersToShow = LEVEL_UPGRADE_ROADMAP.filter(t => {
      if (filter === "upcoming") return t.minLvl > lvl;
      if (filter === "due") return lvl >= t.minLvl && t.items.some(it => !state.checkedUpgrades[it.id]);
      return true;
    });
    // In "Due Now", put the current active level bracket at the VERY TOP so the popup you just got is front-and-center!
    if (filter === "due") {
      tiersToShow = [...tiersToShow].sort((a, b) => {
        const aCur = (lvl >= a.minLvl && lvl <= a.maxLvl) ? 1 : 0;
        const bCur = (lvl >= b.minLvl && lvl <= b.maxLvl) ? 1 : 0;
        if (aCur !== bCur) return bCur - aCur;
        return b.minLvl - a.minLvl;
      });
    }

    if (!tiersToShow.length) {
      const nextTier = LEVEL_UPGRADE_ROADMAP.find(t => t.minLvl > lvl);
      listEl.innerHTML = `<div class="up-empty"><b>All caught up at Level ${lvl}!</b> ${nextTier ? `Next skill/build upgrade unlocks at <b>${escHtml(nextTier.label)} — ${escHtml(nextTier.title)}</b>.` : "Every build upgrade milestone is complete."}</div>`;
      return;
    }

    const TAG_LABEL = { skill: "Skill Gem", support: "Support", spirit: "Spirit Buff", gear: "Gear / Link", asc: "Ascendancy" };
    listEl.innerHTML = tiersToShow.map(tier => {
      const isCurrent = lvl >= tier.minLvl && lvl <= tier.maxLvl;
      const isUpcoming = lvl < tier.minLvl;
      const allDone = tier.items.every(it => !!state.checkedUpgrades[it.id]);
      const badgeHtml = isCurrent
        ? `<span class="pill pill-amber pill-xs">NEW AT YOUR LEVEL (Lvl ${lvl})</span>`
        : isUpcoming
          ? `<span class="pill pill-xs">Unlocks in ${tier.minLvl - lvl} lvl${tier.minLvl - lvl > 1 ? "s" : ""}</span>`
          : allDone
            ? `<span class="pill pill-green pill-xs">Done</span>`
            : `<span class="pill pill-blue pill-xs">Earlier Step</span>`;

      return `<div class="up-tier ${isCurrent ? "is-current" : ""} ${allDone ? "is-done" : ""}">
        <div class="up-tier-hdr">
          <div class="up-tier-left">
            <span class="up-lvl-badge">${escHtml(tier.label)}</span>
            <span class="up-tier-title">${escHtml(tier.title)}</span>
          </div>
          ${badgeHtml}
        </div>
        <div class="up-items">
          ${tier.items.map(it => {
            const checked = !!state.checkedUpgrades[it.id];
            return `<label class="up-row ${checked ? "done" : ""}">
              <input type="checkbox" data-upid="${escHtml(it.id)}" ${checked ? "checked" : ""} />
              <div class="up-row-body">
                <div class="up-row-head">
                  <span class="up-tag ${escHtml(it.kind)}">${escHtml(TAG_LABEL[it.kind] || it.kind)}</span>
                  <span>${escHtml(it.head)}</span>
                </div>
                <div class="up-row-note">${escHtml(it.note)}</div>
              </div>
            </label>`;
          }).join("")}
        </div>
      </div>`;
    }).join("");

    listEl.querySelectorAll("input[data-upid]").forEach(cb => {
      cb.onchange = () => {
        state.checkedUpgrades[cb.dataset.upid] = cb.checked;
        saveState();
        renderLevelUpgradeRoadmap();
      };
    });
  }

  function renderSkillsAndZone(overrideKey = null) {
    renderLevelUpgradeRoadmap();
    const lvl = state.level || 1;
    const st = STAGES.find(s => lvl >= s.min && lvl <= s.max) || STAGES[STAGES.length - 1];
    document.getElementById("actBadge").textContent = st.act;
    document.getElementById("stageLoop").textContent = st.loop;

    const zl = (state.currentZone || "").toLowerCase();
    const gps = overrideKey ? ZONE_GPS.find(z => z.key === overrideKey) : (isTownZone(zl) ? null : ZONE_GPS.find(z => zoneMatches(zl, z.key)));
    document.getElementById("gpsZoneLabel").textContent = gps ? gps.name : (state.currentZone || "Select a zone");
    document.getElementById("gpsBody").innerHTML = gps ? `
      <div class="subbox"><div style="font-weight:600;color:var(--blue);margin-bottom:3px;">Objective</div><div class="muted">${escHtml(gps.goal)}</div></div>
      <div class="subbox"><div style="font-weight:600;color:var(--text);margin-bottom:3px;">Next Exit</div><div class="muted">${escHtml(gps.next)}</div></div>
      <div class="subbox"><div style="font-weight:600;color:var(--red);margin-bottom:3px;">Boss: ${escHtml(gps.boss)}</div><div class="muted">${escHtml(gps.counter)}</div></div>
    ` : `<div class="muted" style="grid-column:1/-1;">Enter any Act 1–6 combat zone (or choose one above) to see its objective and boss tip.</div>`;

    // Render Combat Playbook (Clearing vs Bossing for current level)
    const pbEl = document.getElementById("combatPlaybookBody");
    const jwEl = document.getElementById("jewellerOrderStrip");
    if (pbEl) {
      let clearSteps = [], bossSteps = [], jwNote = "";
      if (lvl < 14) {
        clearSteps = [
          "<b>Right-Click — Permafrost Bolts:</b> Freeze packs safely as you move.",
          "<b>Q — Fragmentation Rounds:</b> Shatter frozen packs &amp; tough rares."
        ];
        bossSteps = [
          "<b>Drop Frost Bomb</b> under the boss to strip Cold Resistance.",
          "<b>Freeze with Permafrost Bolts</b> → blast with <b>Fragmentation Rounds</b>."
        ];
        jwNote = "<b>Save a Level 5+ Uncut Skill Gem</b> for <b>Rapid Shot</b> &amp; <b>Galvanic Rounds</b> at Level 14!";
      } else if (lvl < 31) {
        clearSteps = [
          "<b>Hold Right-Click — Rapid Shot + WASD:</b> Your #1 full-auto hose (never overheats!). Hold it while strafing through packs.",
          "<b>Tap Q — Galvanic Rounds:</b> Tap on dense packs or tough rares to Chain lightning &amp; Shock (explodes packs with <b>Herald of Thunder</b>!).",
          "<b>Stop using</b> Permafrost Bolts, Fragmentation Rounds &amp; Frost Bomb."
        ];
        bossSteps = [
          "<b>Tap Q — Galvanic Rounds</b> first to apply <b>Shock</b> (+20% damage taken).",
          "<b>Hold Right-Click — Rapid Shot</b> while strafing boss slams (your Rampart Raptor gives 4s infinite ammo after each reload!).",
          "<b>Re-tap Q (Galvanic)</b> whenever the Shock icon fades on the boss."
        ];
        jwNote = "<b>Upgrade &amp; Jeweller's Order:</b> 1st 4-Link &amp; Quality → <b>Rapid Shot</b> (#1) · Spirit Buff ON → <b>Herald of Thunder</b> (30 Spirit) · Keep <b>GREEN supports</b> most numerous for Gemling!";
      } else if (lvl < 41) {
        clearSteps = [
          "<b>Hold Right-Click — Rapid Shot + WASD:</b> Full-auto map &amp; zone clear (Weapon Set I).",
          "<b>Tap Q — Galvanic Rounds:</b> Chain lightning + Shock/Electrocute on big packs &amp; rares."
        ];
        bossSteps = [
          "<b>Tap Q — Galvanic Rounds</b> to Shock &amp; Electrocute the boss.",
          "<b>Hold E — Shockburst Shards</b> point-blank to melt Shocked bosses (Weapon Set II)!",
          "<b>Re-tap Q</b> when Shock wears off, then finish with Shockburst."
        ];
        jwNote = "<b>Upgrade &amp; Jeweller's Order:</b> 1st 4-Link → <b>Rapid Shot</b> · 2nd 4-Link → <b>Shockburst Shards</b> · Spirit (60 in Act 3) → <b>Herald of Thunder + Wind Dancer</b>.";
      } else {
        clearSteps = [
          "<b>Hold Right-Click — Rapid Shot + WASD (Set I):</b> Zero-button full-auto clear while Wind Dancer + Combat Frenzy print charges automatically.",
          "<b>Tap Q — Galvanic Rounds:</b> Instant Electrocute/Shock on tanky rares."
        ];
        bossSteps = [
          "<b>Tap Q — Galvanic Rounds</b> to Shock + Electrocute.",
          "<b>Tap R — Emergency Reload</b> (instant empowered ammo!) + Life Flask.",
          "<b>Hold E — Shockburst Shards (Set II)</b> point-blank — instant boss delete!"
        ];
        jwNote = "<b>Upgrade &amp; Quality Order:</b> <b>#1 Rapid Shot (20% Quality first!)</b> · <b>#2 Shockburst Shards</b> · <b>#3 Galvanic Rounds</b> · Spirit: 100 (Act 5) = Herald + Wind Dancer + Combat Frenzy · 120 (Endgame) = + Charge Regulation.";
      }
      pbEl.innerHTML = `
        <div class="playbook-box">
          <div class="playbook-hdr"><b style="color:var(--blue);">Clearing Packs (95% of Gameplay)</b><span class="pill pill-blue pill-xs">Hold + Strafe</span></div>
          <div class="playbook-steps">
            ${clearSteps.map((s, idx) => `<div class="playbook-step"><span class="playbook-num">${idx + 1}</span><div>${s}</div></div>`).join("")}
          </div>
        </div>
        <div class="playbook-box">
          <div class="playbook-hdr"><b style="color:var(--red);">Bosses &amp; Tanky Rares</b><span class="pill pill-red pill-xs">Burst Loop</span></div>
          <div class="playbook-steps">
            ${bossSteps.map((s, idx) => `<div class="playbook-step"><span class="playbook-num boss">${idx + 1}</span><div>${s}</div></div>`).join("")}
          </div>
        </div>
      `;
      if (jwEl) jwEl.innerHTML = jwNote;
    }

    const skillsEl = document.getElementById("buildSkillsList");
    const upBadge = document.getElementById("buildUpcomingBadge");
    if (liveBuildData && liveBuildData.ok) {
      const SKILL_PRIORITY = {
        SkillGemRapidShot: { rank: 1, badge: "#1 Priority", cls: "pill-green", keyHint: "Right-Click" },
        SkillGemGalvanicShards: { rank: 2, badge: "#2 Boss Melter", cls: "pill-red", keyHint: "E" },
        SkillGemShockburstRounds: { rank: 3, badge: "#3 Shock / Clear", cls: "pill-blue", keyHint: "Q" },
        SkillGemEmergencyReload: { rank: 4, badge: "#4 Boss Burst", cls: "pill-amber", keyHint: "R" },
        SkillGemHeraldOfThunder: { rank: 5, badge: "Spirit #1 (30)", cls: "pill-blue", keyHint: "Toggle ON" },
        SkillGemWindDancer: { rank: 6, badge: "Spirit #2 (60)", cls: "pill-blue", keyHint: "Toggle ON" },
        SkillGemCombatFrenzy: { rank: 7, badge: "Spirit #3 (90)", cls: "pill-blue", keyHint: "Toggle ON" },
        SkillGemChargeInfusion: { rank: 8, badge: "Spirit #4 (120)", cls: "pill-blue", keyHint: "Toggle ON" },
        SkillGemAscendancyVirtuousBarrier: { rank: 9, badge: "Free 0-Spirit", cls: "pill-green", keyHint: "Passive" },
        SkillGemPermafrostBolts: { rank: 20, badge: lvl >= 14 ? "Stop Leveling" : "#1 Act 1 Opener", cls: lvl >= 14 ? "" : "pill-green", keyHint: "Old Opener" },
        SkillGemFragmentationRounds: { rank: 21, badge: lvl >= 14 ? "Stop Leveling" : "#2 Act 1 Boss", cls: lvl >= 14 ? "" : "pill-blue", keyHint: "Old Opener" },
        SkillGemFrostBomb: { rank: 22, badge: lvl >= 14 ? "Stop Leveling" : "Act 1 Helper", cls: "", keyHint: "Old Opener" }
      };
      const active = (liveBuildData.skills || [])
        .filter(sk => lvl >= sk.minLevel && lvl <= sk.maxLevel)
        .sort((a, b) => {
          const ka = String(a.id || "").split("/").pop();
          const kb = String(b.id || "").split("/").pop();
          const ra = SKILL_PRIORITY[ka] ? SKILL_PRIORITY[ka].rank : 50;
          const rb = SKILL_PRIORITY[kb] ? SKILL_PRIORITY[kb].rank : 50;
          return ra - rb;
        });
      const nextSk = (liveBuildData.skills || []).filter(sk => sk.minLevel > lvl).sort((a, b) => a.minLevel - b.minLevel)[0];
      upBadge.textContent = nextSk ? `Next unlock: Lvl ${nextSk.minLevel} → ${prettyGemName(nextSk.id)}` : "All Core Skills Active";
      const coreActive = active.filter(sk => {
        const kid = String(sk.id || "").split("/").pop();
        const r = SKILL_PRIORITY[kid] ? SKILL_PRIORITY[kid].rank : 50;
        return !(lvl >= 14 && r >= 20);
      });
      const retiredActive = active.filter(sk => {
        const kid = String(sk.id || "").split("/").pop();
        const r = SKILL_PRIORITY[kid] ? SKILL_PRIORITY[kid].rank : 50;
        return (lvl >= 14 && r >= 20);
      });
      skillsEl.innerHTML = coreActive.map(sk => {
        const keyId = String(sk.id || "").split("/").pop();
        const prio = SKILL_PRIORITY[keyId] || { rank: 50, badge: `Lvl ${sk.minLevel}+`, cls: "", keyHint: "—" };
        const sups = (sk.supports || []).filter(sp => lvl >= sp.minLevel && lvl <= sp.maxLevel);
        const nextSup = (sk.supports || []).filter(sp => sp.minLevel > lvl).sort((a, b) => a.minLevel - b.minLevel)[0];
        const gemOrbClass = (name) => {
          const n = (name || "").toLowerCase();
          if (/fresh clip|primal|close combat|fire|brutal|heavy|heft|rage|inspiration|life/.test(n)) return "orb-r";
          if (/lightning|shock|innervate|concentrated|elemental focus|arcane|energy|clarity|mana/.test(n)) return "orb-b";
          return "orb-g";
        };
        const keycapTxt = (prio.keyHint || "—").replace("Right-Click", "RMB").replace("Toggle ON", "ON");
        const socketHtml = sups.map((sp, i) =>
          `${i > 0 ? `<span class="socket-link"></span>` : ""}<span class="socket-node" title="${escHtml(stripBuildMarkup(sp.text))}"><span class="socket-orb ${gemOrbClass(prettyGemName(sp.id))}"></span>${escHtml(prettyGemName(sp.id))}</span>`
        ).join("");
        return `<div class="skill-chain-card ${prio.rank === 1 ? "prio-1" : ""}">
          <div class="skill-chain-top">
            <div class="skill-chain-left">
              <span class="keycap">${escHtml(keycapTxt)}</span>
              <div>
                <div class="skill-chain-name">${escHtml(prettyGemName(sk.id))}</div>
                <div class="dim num" style="font-size:10.5px;">Lvl ${sk.minLevel}–${sk.maxLevel}</div>
              </div>
            </div>
            <span class="pill ${prio.cls} pill-xs">${escHtml(prio.badge)}</span>
          </div>
          <div class="socket-chain">
            ${socketHtml || `<span class="dim" style="font-size:11.5px;">No linked supports yet</span>`}
            ${nextSup ? `<span class="socket-link" style="opacity:.45;"></span><span class="socket-node" style="border-style:dashed;color:var(--gold);"><span class="socket-orb orb-w"></span>+Lv${nextSup.minLevel} ${escHtml(prettyGemName(nextSup.id))}</span>` : ""}
          </div>
        </div>`;
      }).join("") + (retiredActive.length ? `<div class="subbox dim" style="grid-column:1/-1;font-size:11.5px;padding:7px 11px;"><b>Retired Act 1 Openers (Stop Leveling):</b> ${retiredActive.map(s => escHtml(prettyGemName(s.id))).join(" · ")}</div>` : "");

      const slotSel = document.getElementById("buildSlotSelect");
      const slotNames = [...new Set((liveBuildData.slots || []).map(s => s.slot))];
      if (slotSel.options.length !== slotNames.length) {
        slotSel.innerHTML = slotNames.map(sn => `<option value="${escHtml(sn)}">${escHtml(sn)}</option>`).join("");
        slotSel.value = selectedBuildSlot;
        slotSel.onchange = () => { selectedBuildSlot = slotSel.value; renderSkillsAndZone(); };
      }
      const mSlot = (liveBuildData.slots || []).find(s => s.slot === selectedBuildSlot && lvl >= s.minLevel && lvl <= s.maxLevel)
        || (liveBuildData.slots || []).find(s => s.slot === selectedBuildSlot);
      document.getElementById("buildSlotNote").innerHTML = mSlot ? formatPoE2BuildText(mSlot.text) : "";
    }
  }

  function getPrimaryZoneAlert() {
    const zl = (state.currentZone || "").toLowerCase();
    if (!zl) return null;
    for (const act of ACTS) {
      for (const item of act.items) {
        if (!state.checked[item.id] && (item.matchZones || []).some(mz => zoneMatches(zl, mz))) {
          return { title: `Don't miss in ${state.currentZone}`, body: `${item.reward} — ${item.task}`, item };
        }
      }
    }
    if (!isTownZone(zl)) {
      const gps = ZONE_GPS.find(z => zoneMatches(zl, z.key));
      if (gps) return { title: `Boss · ${gps.boss}`, body: gps.counter, item: null };
    }
    return null;
  }

  function updateTreeLiveBanner() {
    const b = document.getElementById("treeLiveBanner");
    if (!b) return;
    if (state.lastEvaluated && Date.now() < lastItemAlertUntil) {
      b.style.display = "block";
      b.innerHTML = `<div style="font-weight:600;color:${state.lastEvaluated.verdictColor}">${escHtml(state.lastEvaluated.headline)}</div><div class="muted" style="font-size:11.5px;margin-top:2px;">${escHtml(state.lastEvaluated.detail)}${state.lastEvaluated.price && state.lastEvaluated.price.found ? ` · ${escHtml(state.lastEvaluated.price.label)}` : ""}</div>`;
      return;
    }
    const p = getPrimaryZoneAlert();
    if (p && p.item) {
      b.style.display = "block";
      b.innerHTML = `
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;">
          <div style="min-width:0;">
            <div style="font-weight:600;color:var(--amber);">${escHtml(p.title)}</div>
            <div class="muted" style="font-size:11.5px;margin-top:2px;">${escHtml(p.body)}</div>
          </div>
          <button id="markZoneBonusBtn" class="btn btn-sm btn-green" type="button" title="Mark this zone bonus completed (or press F7 in PoE 2)">Done ✓</button>
        </div>
      `;
      const mzb = document.getElementById("markZoneBonusBtn");
      if (mzb) {
        mzb.onclick = () => {
          state.checked[p.item.id] = true;
          saveState(); renderAll(); syncHud();
          showToast(`Marked done: ${p.item.reward}`);
        };
      }
    } else {
      b.style.display = "none";
    }
  }

  function renderBossBanner() {
    const banner = document.getElementById("bossBanner");
    if (!banner) return;
    const boss = liveServerState && liveServerState.bossEncounter;
    if (!boss || !boss.name || (boss.expiresAt && Date.now() >= Number(boss.expiresAt))) {
      banner.style.display = "none";
      return;
    }
    const bossKey = `${boss.name}|${boss.startedAt || ""}`;
    if (bossKey === dismissedBossKey) {
      banner.style.display = "none";
      return;
    }
    document.getElementById("bossBannerName").textContent = boss.name;
    document.getElementById("bossBannerElement").textContent = boss.element || "Boss";
    document.getElementById("bossBannerTip").textContent = boss.tip || "";
    const deathsEl = document.getElementById("bossBannerDeaths");
    if (Number(boss.deaths) > 0) {
      deathsEl.style.display = "inline-flex";
      deathsEl.textContent = `${boss.deaths} death${boss.deaths === 1 ? "" : "s"}`;
    } else {
      deathsEl.style.display = "none";
    }
    banner.style.display = "block";
  }

  function renderTopbarAutomations() {
    const ch = liveServerState && liveServerState.character;
    const vendorBtn = document.getElementById("vendorRefreshBtn");
    if (vendorBtn) vendorBtn.style.display = (ch && ch.vendorCheckPending) ? "inline-flex" : "none";

    const afkEl = document.getElementById("afkPill");
    if (afkEl) afkEl.style.display = (ch && ch.isAfk) ? "inline-flex" : "none";

    const badge = document.getElementById("syncStatusBadge");
    const dot = document.getElementById("syncDot");
    const stText = document.getElementById("syncStatusText");
    if (isLocalBridge && liveStatusInfo) {
      badge.classList.add("live");
      dot.classList.add("live");
      stText.textContent = `Live v${liveStatusInfo.version || "3.0"}`;
      badge.title = `Streaming Client.txt (${fmtBytes(liveStatusInfo.size)}) · Updated ${shortTime(liveStatusInfo.lastModifiedUtc)} · ${liveStatusInfo.path}`;
    } else {
      badge.classList.remove("live");
      dot.classList.remove("live");
      stText.textContent = "Offline";
      badge.title = "Run Start_ARC_Suite.bat to stream live PoE 2 Client.txt telemetry";
    }

    updateInstanceTimerDisplay();
  }

  function updateInstanceTimerDisplay() {
    const pill = document.getElementById("instanceTimerPill");
    const activeInfo = document.getElementById("activeInstanceInfo");
    const instBadge = document.getElementById("instanceBadge");
    const info = getActiveInstanceSeconds();

    if (pill) {
      if (state.currentZone && info.active) {
        pill.style.display = "inline-block";
        pill.textContent = fmtSec(info.sec);
        pill.classList.toggle("resumed", info.resumed);
        pill.title = info.resumed
          ? `Resumed combat instance: ${info.zone} (${fmtSec(info.sec)})`
          : `Combat instance timer: ${info.zone} (${fmtSec(info.sec)})`;
      } else {
        pill.style.display = "none";
      }
    }

    if (activeInfo) {
      if (info.zone) {
        if (instBadge) {
          instBadge.style.display = info.resumed ? "inline-flex" : "none";
          instBadge.className = "pill pill-blue pill-xs";
          instBadge.textContent = "Resumed";
        }
        activeInfo.innerHTML = `
          <div class="instance-card-top">
            <div>
              <b>${escHtml(info.zone)}</b>
              <div class="dim" style="font-size:11px;margin-top:2px;">
                ${info.areaLevel ? `Area Lvl ${info.areaLevel} · ` : ""}${info.active ? "Active combat timer" : "Paused in town"} · Deaths: ${info.deaths}
              </div>
            </div>
            <span class="instance-time num">${fmtSec(info.sec)}</span>
          </div>
        `;
      } else {
        if (instBadge) instBadge.style.display = "none";
        activeInfo.innerHTML = `<div class="dim">Enter a combat zone to start instance timing (auto-resumes after town portals).</div>`;
      }
    }

    const totalTracked = (state.townSeconds || 0) + (state.combatSeconds || 0);
    const townPctEl = document.getElementById("townIdlePct");
    if (townPctEl) {
      const pct = totalTracked >= 10 ? Math.round(((state.townSeconds || 0) / totalTracked) * 100) : 0;
      townPctEl.textContent = `Town: ${pct}%`;
    }
  }

  function renderTelemetry() {
    const metaEl = document.getElementById("telemetryMetaLine");
    const streamBadge = document.getElementById("telemetryStreamBadge");
    if (metaEl && liveStatusInfo) {
      metaEl.textContent = `v${liveStatusInfo.version || "3.0"} · Client.txt ${fmtBytes(liveStatusInfo.size)} · ${liveStatusInfo.league || ""}`;
    }
    if (streamBadge) {
      streamBadge.className = isLocalBridge ? "pill pill-green pill-xs" : "pill pill-xs";
      streamBadge.textContent = isLocalBridge ? "Client.txt Live" : "Offline";
    }

    const stats = (liveServerState && liveServerState.sessionStats) ? liveServerState.sessionStats : {};
    const statsRow = document.getElementById("sessionStatsRow");
    if (statsRow) {
      statsRow.innerHTML = `
        <div class="stat-tile"><div class="stat-tile-lbl">Instances Cleared</div><div class="stat-tile-val">${Number(stats.instancesCleared) || 0}</div></div>
        <div class="stat-tile"><div class="stat-tile-lbl">Trades Accepted</div><div class="stat-tile-val" style="color:var(--green)">${Number(stats.tradesAccepted) || 0}</div></div>
        <div class="stat-tile"><div class="stat-tile-lbl">Trades Cancelled</div><div class="stat-tile-val" style="color:var(--text-2)">${Number(stats.tradesCancelled) || 0}</div></div>
        <div class="stat-tile"><div class="stat-tile-lbl">Total Deaths</div><div class="stat-tile-val" style="color:${Number(stats.totalDeaths) > 0 ? "var(--red)" : "var(--text)"}">${Number(stats.totalDeaths) || 0}</div></div>
      `;
    }

    // Live Whispers
    const whispers = (liveServerState && Array.isArray(liveServerState.recentWhispers)) ? liveServerState.recentWhispers : [];
    const wBadge = document.getElementById("whispersCountBadge");
    if (wBadge) wBadge.textContent = String(whispers.length);
    const wList = document.getElementById("whispersList");
    if (wList) {
      wList.innerHTML = whispers.length ? whispers.map(w => `
        <div class="feed-row">
          <div class="feed-row-main">
            <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
              <b style="color:var(--text);">${escHtml(w.from)}</b>
              ${w.isTrade ? `<span class="pill pill-amber pill-xs">Trade</span>` : ""}
              <button type="button" class="btn btn-sm btn-ghost copy-whisper-btn" data-from="${escHtml(w.from)}" style="padding:1px 5px;font-size:10.5px;">Copy @</button>
            </div>
            <div class="muted" style="margin-top:2px;word-break:break-word;">${escHtml(w.message)}</div>
          </div>
          <span class="feed-ts">${escHtml(shortTime(w.ts))}</span>
        </div>
      `).join("") : `<div class="feed-empty">No incoming whispers yet — @From messages appear here live.</div>`;

      wList.querySelectorAll(".copy-whisper-btn").forEach(btn => {
        btn.onclick = () => copyText(`@${btn.dataset.from} `, `Copied @${btn.dataset.from}`);
      });
    }

    // Recent Events
    const events = (liveServerState && Array.isArray(liveServerState.recentEvents)) ? liveServerState.recentEvents : [];
    const eBadge = document.getElementById("eventsCountBadge");
    if (eBadge) eBadge.textContent = String(events.length);
    const eList = document.getElementById("recentEventsList");
    if (eList) {
      eList.innerHTML = events.length ? events.slice(0, 18).map(ev => {
        const k = String(ev.kind || "zone").toLowerCase().replace(/[^a-z]/g, "");
        return `<div class="feed-row">
          <div class="feed-row-main"><span class="ev-dot ev-${k}"></span>${escHtml(ev.text)}</div>
          <span class="feed-ts">${escHtml(shortTime(ev.ts))}</span>
        </div>`;
      }).join("") : `<div class="feed-empty">Client.txt events (zones, levels, bosses, rewards) appear here live.</div>`;
    }

    // Recent Instance Runs
    const runs = (liveServerState && Array.isArray(liveServerState.recentRuns)) ? liveServerState.recentRuns : [];
    const rBadge = document.getElementById("runsCountBadge");
    if (rBadge) rBadge.textContent = String(runs.length);
    const rList = document.getElementById("recentRunsList");
    if (rList) {
      rList.innerHTML = runs.length ? runs.map(run => `
        <div class="feed-row">
          <div class="feed-row-main">
            <b>${escHtml(run.zone)}</b>
            <span class="muted"> ${run.areaLevel ? `· Lvl ${run.areaLevel}` : ""}${Number(run.deaths) > 0 ? ` · <span style="color:var(--red)">${run.deaths} death${run.deaths === 1 ? "" : "s"}</span>` : ""}</span>
          </div>
          <span class="feed-ts" style="color:var(--blue);font-weight:600;">${fmtSec(run.durationSec)}</span>
        </div>
      `).join("") : `<div class="feed-empty">Completed combat instance runs will be logged automatically.</div>`;
    }

    updateInstanceTimerDisplay();
  }

  function renderActsAndTools() {
    const all = ACTS.flatMap(a => a.items);
    document.getElementById("overallProgress").textContent = `${all.filter(i => state.checked[i.id]).length}/${all.length}`;

    const autoCntEl = document.getElementById("autoBonusCount");
    const autoCount = all.filter(i => autoCheckedSet.has(i.id)).length;
    if (autoCntEl) {
      autoCntEl.style.display = autoCount > 0 ? "inline-flex" : "none";
      autoCntEl.textContent = `${autoCount} Auto`;
    }

    const bar = document.getElementById("actFilterBar");
    bar.innerHTML = ["ALL", ...ACTS.map(a => a.act)].map(o =>
      `<button type="button" data-act="${o}" class="btn btn-sm ${state.actFilter === o ? "btn-blue active" : ""}">${o === "ALL" ? "All" : o}</button>`
    ).join("");
    bar.querySelectorAll("button").forEach(btn => {
      btn.onclick = () => { state.actFilter = btn.dataset.act; saveState(); renderActsAndTools(); };
    });

    const visible = state.actFilter === "ALL" ? ACTS : ACTS.filter(a => a.act === state.actFilter);
    const wrap = document.getElementById("actsContainer");
    wrap.innerHTML = visible.map(a => {
      const rows = a.items.filter(i => !(state.hideDone && state.checked[i.id])).map(i => {
        const d = !!state.checked[i.id];
        const isAuto = autoCheckedSet.has(i.id);
        return `<label class="subbox check-card" style="opacity:${d ? 0.54 : 1};">
          <input type="checkbox" data-id="${i.id}" ${d ? "checked" : ""} />
          <div style="flex:1;min-width:0;">
            <b style="${d ? "text-decoration:line-through;" : "color:var(--text);"}">${escHtml(i.reward)}</b>
            ${isAuto ? `<span class="pill pill-green pill-xs" style="margin-left:5px;" title="Auto-detected from PoE 2 Client.txt">Auto</span>` : ""}
            <span class="muted"> · ${escHtml(i.zone)}: ${escHtml(i.task)}</span>
          </div>
        </label>`;
      }).join("");
      return `<div><div style="font-weight:600;color:var(--text-2);font-size:12px;margin-bottom:6px;">${a.act}</div><div style="display:flex;flex-direction:column;gap:5px;">${rows || '<div class="dim">All checked</div>'}</div></div>`;
    }).join("");
    wrap.querySelectorAll('input[type="checkbox"]').forEach(cb => {
      cb.onchange = () => { state.checked[cb.dataset.id] = cb.checked; saveState(); renderAll(); syncHud(); };
    });

    const rWrap = document.getElementById("regexCards");
    rWrap.innerHTML = REGEXES.map((r, i) => `
      <div class="subbox" style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;">
        <div style="min-width:0;flex:1;"><div style="font-weight:600;margin-bottom:4px;">${escHtml(r.title)}</div><code style="display:block;overflow-x:auto;">${escHtml(r.str)}</code></div>
        <button type="button" data-ridx="${i}" class="btn btn-sm btn-blue copy-r-btn">Copy</button>
      </div>
    `).join("");
    rWrap.querySelectorAll(".copy-r-btn").forEach(b => {
      b.onclick = () => copyText(REGEXES[Number(b.dataset.ridx)].str);
    });
  }

  function renderSplitsAndCoop() {
    const splits = (liveServerState && liveServerState.campaignSplits) ? liveServerState.campaignSplits : {};
    document.getElementById("campaignSplitsList").innerHTML = ["Act 1", "Act 2", "Act 3", "Act 4", "Act 5", "Act 6", "Endgame"].map(ak => {
      const sp = splits[ak];
      if (!sp) return `<div style="display:flex;justify-content:space-between;opacity:.45;"><span>${ak}</span><span>—</span></div>`;
      return `<div style="display:flex;justify-content:space-between;"><b>${ak}</b><span class="muted">Lvl ${sp.maxLevel || "?"} · Deaths: ${sp.deaths || 0}</span></div>`;
    }).join("");

    const partners = (liveServerState && liveServerState.coopPartners)
      ? Object.values(liveServerState.coopPartners).sort((a, b) => {
          const inDiff = (b.inArea ? 1 : 0) - (a.inArea ? 1 : 0);
          if (inDiff !== 0) return inDiff;
          return String(b.lastSeen || "").localeCompare(String(a.lastSeen || ""));
        })
      : [];

    const cp = document.getElementById("coopPill");
    const cpDot = document.getElementById("coopDot");
    const cpTxt = document.getElementById("coopPillText");
    if (partners.length && cp && cpDot && cpTxt) {
      const lead = partners[0];
      cp.style.display = "inline-flex";
      cpDot.classList.toggle("live", !!lead.inArea);
      cpTxt.textContent = `${lead.name} Lvl ${lead.level}`;
      cp.title = `${lead.name} (${lead.class}) · ${lead.inArea ? "In your area" : (lead.lastZone ? `Last seen: ${lead.lastZone}` : "Party member")} · Deaths: ${lead.deaths || 0}`;
    } else if (cp) {
      cp.style.display = "none";
    }

    document.getElementById("coopPartyList").innerHTML = [
      `<div class="coop-row">
        <div><span class="coop-dot live" style="display:inline-block;margin-right:6px;"></span><b>${escHtml(state.charName || "Character")}</b> <span class="muted">(You)</span></div>
        <span class="num">Lvl ${state.level}</span>
      </div>`,
      ...partners.map(p => `<div class="coop-row">
        <div style="min-width:0;">
          <div>
            <span class="coop-dot ${p.inArea ? "live" : ""}" style="display:inline-block;margin-right:6px;"></span>
            <b>${escHtml(p.name)}</b> <span class="muted">(${escHtml(p.class || "Party")})</span>
            ${p.inArea ? `<span class="pill pill-green pill-xs" style="margin-left:4px;">In Area</span>` : ""}
          </div>
          <div class="dim" style="font-size:11px;margin-top:1px;">
            ${p.lastZone ? `Last: ${escHtml(p.lastZone)} · ` : ""}Deaths: ${Number(p.deaths) || 0}
          </div>
        </div>
        <span class="num">Lvl ${p.level || "?"}</span>
      </div>`)
    ].join("");
  }

  function compactItemForState(it) {
    if (!it) return null;
    return {
      displayName: it.displayName, name: it.name, base: it.base, itemClass: it.itemClass,
      rarity: it.rarity, slot: it.slot, ilvl: it.ilvl, totalDps: it.totalDps,
      physDps: it.physDps, eleDps: it.eleDps, aps: it.aps,
      fireRes: it.fireRes, coldRes: it.coldRes, lightRes: it.lightRes, chaosRes: it.chaosRes,
      life: it.life, spirit: it.spirit, moveSpeed: it.moveSpeed,
      headline: it.headline || "", detail: it.detail || "", raw: it.raw
    };
  }

  function syncHud() {
    if (!isLocalBridge) return;
    const instInfo = getActiveInstanceSeconds();
    const elapsed = (instInfo.active && instInfo.zone)
      ? fmtSec(instInfo.sec)
      : (state.zoneEnteredAt ? fmtSec((Date.now() - state.zoneEnteredAt) / 1000) : "00:00");
    const primary = getPrimaryZoneAlert();
    const hasItem = state.lastEvaluated && Date.now() < lastItemAlertUntil;
    const gSum = computeGearSummary();
    const compactGear = {};
    for (const s of GEAR_SLOTS) {
      if (state.equippedGear[s.key]) compactGear[s.key] = compactItemForState(state.equippedGear[s.key]);
    }
    apiFetch("/api/hud", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        zone: state.currentZone || `Lvl ${state.level}`,
        level: state.level,
        zoneTimer: elapsed,
        alertTitle: primary ? primary.title : "",
        alertBody: primary ? primary.body : "",
        itemHeadline: hasItem ? state.lastEvaluated.headline : "",
        itemDetail: hasItem ? state.lastEvaluated.detail : "",
        itemPrice: (hasItem && state.lastEvaluated.price && state.lastEvaluated.price.found)
          ? `${state.lastEvaluated.price.label} (${state.lastEvaluated.price.league})` : "",
        itemColor: hasItem ? state.lastEvaluated.verdictColor : "#38bdf8",
        itemExpiresAt: lastItemAlertUntil,
        weaknessNote: gSum.weaknessNote,
        passiveHint: latestPassiveHint,
        stepPct: latestStepPct,
        stepLabel: latestStepLabel,
        allocatedCount: getAllocatedCount(),
        ascAllocatedCount: state.ascAllocatedCount || 0,
        charName: state.charName || "",
        areaLevel: state.currentAreaLevel,
        zoneDeaths: state.zoneDeaths || 0,
        checkedBonuses: Object.keys(state.checked || {}).filter(k => state.checked[k]),
        equippedXbow: compactItemForState(state.equippedGear.Weapon || state.equippedXbow),
        equippedGear: compactGear,
        gearSummary: gSum,
        lastEvaluatedItem: compactItemForState(state.lastEvaluated)
      })
    }).catch(() => {});
  }

  function renderAll() {
    document.getElementById("charLabel").textContent = state.charName || "Auto-Detect";
    document.getElementById("lvlDisplay").textContent = `Lvl ${state.level}`;
    document.getElementById("zonePill").textContent = state.currentZone
      ? `${state.currentZone}${state.currentAreaLevel ? ` · Area ${state.currentAreaLevel}` : ""}`
      : "Waiting for PoE 2...";
    renderTopbarAutomations();
    renderBossBanner();
    updateTreeDirective();
    updateTreeLiveBanner();
    drawTree();
    renderSkillsAndZone();
    renderGear();
    renderActsAndTools();
    renderTelemetry();
    renderSplitsAndCoop();
  }

  function setTab(name) {
    const valid = ["tree", "skills", "gear", "tools"];
    const resolved = valid.includes(name) ? name : "tree";
    state.activeTab = resolved;
    saveState();
    document.querySelectorAll(".tab-btn").forEach(b => b.setAttribute("aria-selected", String(b.dataset.tab === resolved)));
    valid.forEach(t => document.getElementById(`tab-${t}`).classList.toggle("active", t === resolved));
    if (resolved === "tree") { resizeTreeCanvas(); drawTree(); }
    if (resolved === "gear") { renderUpgradeAdvisor(computeGearSummary()); }
  }

  function mergeServerAutoBonuses(stObj) {
    if (!stObj || !Array.isArray(stObj.autoCheckedBonuses)) return false;
    let added = false;
    for (const bid of stObj.autoCheckedBonuses) {
      if (!bid) continue;
      autoCheckedSet.add(bid);
      if (!state.checked[bid]) {
        state.checked[bid] = true;
        added = true;
      }
    }
    return added;
  }

  function processLogChunk(text, isBackfill = false) {
    let changed = false;
    for (const raw of text.split(/\r?\n/)) {
      if (!raw) continue;
      const gm = raw.match(/Generating level (\d+) area "([^"]+)"/i);
      if (gm) { state.currentAreaLevel = Number(gm[1]); changed = true; continue; }

      let zoneName = null;
      const em = raw.match(/:\s+You have entered ([^.\r\n]+)\./);
      const lm2 = raw.match(/\[LOADING SCREEN\]\s*\(([^)]+)\)/);
      const sm = raw.match(/\[SCENE\]\s+Set Source \[([^\]]+)\]/);
      if (em) zoneName = em[1].trim();
      else if (lm2 && !/^(login|character|loading|splash|\(null\)|\(unknown\)|act\s*\d+|world\s*map)$/i.test(lm2[1].trim())) zoneName = lm2[1].trim();
      else if (sm && !/^(login|character|loading|splash|\(null\)|\(unknown\)|act\s*\d+|world\s*map)$/i.test(sm[1].trim())) zoneName = sm[1].trim();
      if (zoneName && zoneName !== state.currentZone) {
        state.currentZone = zoneName;
        state.zoneEnteredAt = Date.now();
        state.zoneDeaths = 0;
        changed = true;
        continue;
      }
      const lm = raw.match(/:\s+([^\s:(]+)\s*\(([^)]+)\)\s+is now level (\d+)/i);
      if (lm) {
        const [, who, cls, nl] = lm;
        const wanted = (state.charName || "").toLowerCase();
        if (wanted ? who.toLowerCase() === wanted : /mercenary|gemling|witchhunter|tactician/i.test(cls)) {
          if (!state.charName) state.charName = who;
          if (Number(nl) !== state.level) {
            state.level = Number(nl);
            changed = true;
            if (!isBackfill) showToast(`Level ${state.level}! +1 passive point added automatically.`);
          }
        }
      }
    }
    if (changed) { saveState(); renderAll(); syncHud(); }
  }

  // =========================================================================
  // LOCAL BRIDGE CONNECTION & LIVE POLLING
  // =========================================================================
  let fileOffset = 0;
  let bridgeRetryCount = 0;
  async function connectBridge() {
    const inv = getTauriInvoke();
    if (inv) {
      try {
        const port = await inv("get_api_port");
        if (port) API_BASE = `http://127.0.0.1:${port}`;
      } catch (_) {
        API_BASE = "http://127.0.0.1:8765";
      }
    } else if (/tauri\.localhost/i.test(window.location.href)) {
      API_BASE = "http://127.0.0.1:8765";
    } else if (!/^https?:\/\/(localhost|127\.0\.0\.1)/i.test(window.location.href)) {
      return;
    }
    try {
      const info = await (await apiFetch("/api/status", { cache: "no-store" })).json();
      if (!info || !info.ok) throw new Error("status not ok");
      isLocalBridge = true;
      liveStatusInfo = info;
      renderTopbarAutomations();

      // Load local instant endpoints first (<5ms!) so the Skill Tree renders immediately without waiting on remote pricing
      const [treeRes, buildRes, stRes, ovRes, chRes] = await Promise.all([
        apiFetch("/api/tree", { cache: "no-store" }).then(r => r.json()).catch(() => null),
        apiFetch("/api/build", { cache: "no-store" }).then(r => r.json()).catch(() => null),
        apiFetch("/api/state", { cache: "no-store" }).then(r => r.json()).catch(() => null),
        apiFetch("/api/overrides", { cache: "no-store" }).then(r => r.json()).catch(() => null),
        apiFetch("/api/config-health", { cache: "no-store" }).then(r => r.json()).catch(() => null)
      ]);

      // Fetch live league pricing asynchronously in background (never blocks tree!)
      apiFetch("/api/league", { cache: "no-store" }).then(r => r.json()).then(lgRes => {
        if (lgRes && lgRes.league) {
          const lp = document.getElementById("leaguePill");
          if (lp) {
            lp.style.display = "inline-flex";
            lp.innerHTML = `${(window.ARC_ICONS && window.ARC_ICONS.coin) || ""}<span>1 Div = ${Math.round(lgRes.divinePrice)} Ex</span>`;
          }
        }
      }).catch(() => {});

      if (treeRes && treeRes.ok) {
        liveTreeData = treeRes;
        treeState.nodeByKey = {}; treeState.mainNodes = []; treeState.ascNodes = [];
        for (const n of treeRes.nodes) {
          treeState.nodeByKey[n.key] = n;
          if (n.asc === "Mercenary3") treeState.ascNodes.push(n);
          else treeState.mainNodes.push(n);
        }
      }
      if (buildRes && buildRes.ok) liveBuildData = buildRes;
      if (stRes) {
        liveServerState = stRes;
        if (stRes.character) {
          if (stRes.character.name) state.charName = stRes.character.name;
          if (stRes.character.level > 1) state.level = stRes.character.level;
          // Sync persisted allocatedCount / ascAllocatedCount from server ONLY if local has never been initialized
          if (typeof stRes.character.allocatedCount === "number" && !hasLocalAllocated) {
            const n = Math.max(0, Math.min(94, stRes.character.allocatedCount));
            setAllocatedOrderSet(new Set(Array.from({ length: n }, (_, i) => i + 1)));
          }
          if (typeof stRes.character.ascAllocatedCount === "number" && (!hasLocalAscAllocated || (state.ascAllocatedCount === 0 && stRes.character.ascAllocatedCount > 0))) {
            state.ascAllocatedCount = Math.max(0, Math.min(8, stRes.character.ascAllocatedCount));
          }
        }
        if (stRes.location && stRes.location.zone) state.currentZone = stRes.location.zone;
        if (stRes.location && stRes.location.areaLevel) state.currentAreaLevel = stRes.location.areaLevel;
        mergeServerAutoBonuses(stRes);
        if (stRes.pobImport && stRes.pobImport.ok) applyPobImportData(stRes.pobImport);
        importRecentLoadout(true);
        saveState();
      }
      if (ovRes) {
        document.getElementById("ovCrossbows").checked = !!ovRes.campaignCrossbows;
        document.getElementById("ovEndgameT4").checked = !!ovRes.endgameTier4;
        document.getElementById("ovBossRings").checked = !!ovRes.bossResRings;
        document.getElementById("ovSpiritGear").checked = !!ovRes.spiritGear;
        document.getElementById("ovCoopPartner").checked = !!ovRes.coopPartner;
        document.getElementById("ovSquad").checked = !!ovRes.squadWeapons;
        document.getElementById("ovSalvage").checked = !!ovRes.campaignSalvage;
        document.getElementById("medalSafeBadge").textContent = ovRes.medalDetected ? "Medal.tv Hooks Preserved" : "Medal.tv Safe";
        document.getElementById("overridesNotice").textContent = `Editing: ${ovRes.path}`;
      }
      if (chRes && chRes.exists) {
        document.getElementById("configHealthList").innerHTML = chRes.checks.map(c =>
          `<div class="subbox" style="display:flex;justify-content:space-between;align-items:center;gap:6px;">
            <div><div style="font-weight:600;">${escHtml(c.label)}</div><div class="dim" style="font-size:11px;">${escHtml(c.key)}=${escHtml(c.current ?? "default")}</div></div>
            <span class="pill ${c.ok ? "pill-green" : "pill-amber"}">${c.ok ? "OK" : "Tweak"}</span>
          </div>`
        ).join("");
      }

      fileOffset = info.size || 0;
      if (state.level >= 55 && !treeState.showWeaponSets) {
        treeState.showWeaponSets = true;
        const wsBtn = document.getElementById("toggleWsBtn");
        wsBtn.classList.add("btn-blue");
        wsBtn.classList.remove("btn-ghost");
        document.getElementById("wsLegendSpan").style.display = "inline";
      }
      resizeTreeCanvas();
      if (!treeState.initializedCamera) { focusNextPassiveNode(false); }
      renderAll();
      syncHud();

      // Stream Client.txt tail
      setInterval(async () => {
        try {
          const d = await (await apiFetch(`/api/tail?offset=${fileOffset}`, { cache: "no-store" })).json();
          if (d.text) processLogChunk(d.text, false);
          if (typeof d.nextOffset === "number") fileOffset = d.nextOffset;
        } catch (_) {}
      }, 1100);

      // Fast FIFO Clipboard poll (300ms)
      setInterval(async () => {
        try {
          const c = await (await apiFetch("/api/clipboard", { cache: "no-store" })).json();
          if (c && c.changed) {
            const batch = (Array.isArray(c.items) && c.items.length) ? c.items : (c.text ? [c.text] : []);
            for (const raw of batch) {
              if (scanMode) autoEquipFromScan(raw);
              else evaluateItem(raw, true);
            }
          }
        } catch (_) {}
      }, 300);

      // Overlay action queue poll (500ms)
      setInterval(async () => {
        try {
          const a = await (await apiFetch("/api/actions", { cache: "no-store" })).json();
          for (const act of (a && a.actions) || []) {
            if (act.action === "set_scan_mode") {
              scanMode = !!act.value;
              const btn = document.getElementById("toggleScanModeBtn");
              btn.textContent = scanMode ? "Scanning (F6): ON — Hover Gear" : "Scan Loadout (F6): OFF";
              btn.classList.toggle("active", scanMode);
            } else if (act.action === "mark_zone_done") {
              const zl = (state.currentZone || "").toLowerCase();
              for (const a2 of ACTS) for (const it of a2.items) {
                if (!state.checked[it.id] && (it.matchZones || []).some(mz => zoneMatches(zl, mz))) state.checked[it.id] = true;
              }
              saveState(); renderAll(); syncHud();
            }
          }
        } catch (_) {}
      }, 500);

      // Live full state poll (2.5s): quest books, auto-checked bonuses, bosses, whispers, runs, vendor pending, co-op
      setInterval(async () => {
        try {
          const prevQ = (liveServerState && liveServerState.character) ? Number(liveServerState.character.questPassivePoints || 0) : 0;
          const prevL = state.level;
          const st = await (await apiFetch("/api/state", { cache: "no-store" })).json();
          if (st) {
            liveServerState = st;
            const newL = st.character && st.character.level ? Number(st.character.level) : prevL;
            const newQ = st.character ? Number(st.character.questPassivePoints || 0) : prevQ;
            const newAuto = mergeServerAutoBonuses(st);
            if (newL > state.level) state.level = newL;
            if (st.location && st.location.zone && st.location.zone !== state.currentZone) {
              state.currentZone = st.location.zone;
              if (st.location.areaLevel) state.currentAreaLevel = st.location.areaLevel;
            }
            if (newAuto || newQ !== prevQ || newL !== prevL) {
              saveState();
              renderAll();
              syncHud();
              if (newQ > prevQ) showToast(`+${newQ - prevQ} Quest Passive Points detected automatically!`);
            } else {
              renderTopbarAutomations();
              renderBossBanner();
              updateTreeDirective();
              renderTelemetry();
              renderSplitsAndCoop();
            }
          }
        } catch (_) {}
      }, 2500);

      // Periodic /api/status heartbeat (15s) to refresh Client.txt size & lastModifiedUtc
      setInterval(async () => {
        try {
          const infoFresh = await (await apiFetch("/api/status", { cache: "no-store" })).json();
          if (infoFresh && infoFresh.ok) {
            liveStatusInfo = infoFresh;
            renderTopbarAutomations();
            renderTelemetry();
          }
        } catch (_) {}
      }, 15000);

      setInterval(syncHud, 2000);
    } catch (err) {
      if (bridgeRetryCount < 25) {
        bridgeRetryCount++;
        setTimeout(connectBridge, 450);
      } else {
        const dir = document.getElementById("treeNextDirective");
        if (dir) dir.innerHTML = `<div class="muted">Reconnect error: ${escHtml(String(err || "Engine unreachable"))}</div>`;
      }
    }
  }

  // 1-second UI tick for instance timer, town ratio & boss banner expiration
  setInterval(() => {
    if (state.currentZone) {
      if (isTownZone(state.currentZone)) state.townSeconds = (state.townSeconds || 0) + 1;
      else state.combatSeconds = (state.combatSeconds || 0) + 1;
    }
    updateInstanceTimerDisplay();
    renderBossBanner();
  }, 1000);

  // =========================================================================
  // GLOBAL KEYBOARD SHORTCUTS
  // =========================================================================
  window.addEventListener("keydown", (e) => {
    const tag = (e.target && e.target.tagName) ? e.target.tagName.toUpperCase() : "";
    const inEditable = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || (e.target && e.target.isContentEditable);
    if (e.ctrlKey || e.metaKey || e.altKey) return;

    if (e.key === "Escape") {
      if (searchInput.value || searchResultsEl.style.display === "block" || treeState.searchHighlight) {
        clearTreeSearch();
        searchInput.blur();
      }
      return;
    }
    if (inEditable) return;

    if (e.key === "1") setTab("tree");
    else if (e.key === "2") setTab("skills");
    else if (e.key === "3") setTab("gear");
    else if (e.key === "4") setTab("tools");
    else if (e.key === "/") {
      e.preventDefault();
      if (state.activeTab !== "tree") setTab("tree");
      searchInput.focus();
      searchInput.select();
    } else if ((e.key === "c" || e.key === "C") && state.activeTab === "tree") {
      e.preventDefault();
      focusNextPassiveNode(true);
    } else if ((e.key === "f" || e.key === "F") && state.activeTab === "tree") {
      e.preventDefault();
      fitBuildNodes(true);
    }
  });

  // =========================================================================
  // WIRE UI CONTROLS
  // =========================================================================
  document.querySelectorAll(".tab-btn").forEach(b => { b.onclick = () => setTab(b.dataset.tab); });

  document.getElementById("vendorRefreshBtn").onclick = () => {
    if (liveServerState && liveServerState.character) liveServerState.character.vendorCheckPending = false;
    renderTopbarAutomations();
    if (isLocalBridge) {
      apiFetch("/api/action", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "copy_vendor_regex" })
      }).then(() => showToast("Vendor regex copied! Ctrl+F → Ctrl+V at any town vendor."))
        .catch(() => copyText(VENDOR_REGEX));
    } else {
      copyText(VENDOR_REGEX);
    }
  };

  document.getElementById("bossBannerClose").onclick = () => {
    const boss = liveServerState && liveServerState.bossEncounter;
    if (boss) dismissedBossKey = `${boss.name}|${boss.startedAt || ""}`;
    document.getElementById("bossBanner").style.display = "none";
  };

  document.getElementById("lvlMinus").onclick = () => { state.level = Math.max(1, state.level - 1); saveState(); renderAll(); syncHud(); };
  document.getElementById("lvlPlus").onclick = () => { state.level = Math.min(100, state.level + 1); saveState(); renderAll(); syncHud(); };

  document.getElementById("allocMinusBtn").onclick = () => {
    if (treeState.mode === "asc") {
      state.ascAllocatedCount = Math.max(0, (state.ascAllocatedCount || 0) - 1);
    } else {
      const s = getAllocatedOrderSet();
      if (s.size > 0) {
        const arr = [...s].sort((a, b) => a - b);
        s.delete(arr[arr.length - 1]);
        setAllocatedOrderSet(s);
      }
    }
    saveState(); updateTreeDirective(); drawTree(); renderGear(); syncHud();
  };
  document.getElementById("allocPlusBtn").onclick = () => {
    if (treeState.mode === "asc") {
      state.ascAllocatedCount = Math.min(8, (state.ascAllocatedCount || 0) + 1);
    } else {
      const nxt = getNextUnallocatedOrders(1);
      if (nxt.length) {
        const s = getAllocatedOrderSet();
        s.add(nxt[0]);
        setAllocatedOrderSet(s);
      }
    }
    saveState(); updateTreeDirective(); drawTree(); renderGear(); syncHud();
  };
  document.getElementById("allocResetBtn").onclick = () => {
    if (treeState.mode === "asc") state.ascAllocatedCount = 0;
    else setAllocatedOrderSet(new Set());
    saveState(); focusNextPassiveNode(true); renderGear(); syncHud();
    showToast(treeState.mode === "asc" ? "Ascendancy reset to 0" : "Spent points reset to 0");
  };
  document.getElementById("allocAllBtn").onclick = () => {
    if (treeState.mode === "asc") {
      state.ascAllocatedCount = 8;
    } else {
      const s = getAllocatedOrderSet();
      const target = Math.min(94, getTotalEarnedPoints().total);
      if (target > s.size) {
        for (const o of getNextUnallocatedOrders(target - s.size)) s.add(o);
      } else if (target < s.size) {
        const arr = [...s].sort((a, b) => a - b);
        while (arr.length > target) s.delete(arr.pop());
      }
      setAllocatedOrderSet(s);
    }
    saveState(); updateTreeDirective(); drawTree(); renderGear(); syncHud();
    showToast("Synced remaining points along next unallocated steps");
  };

  document.getElementById("toggleWsBtn").onclick = (e) => {
    treeState.showWeaponSets = !treeState.showWeaponSets;
    e.currentTarget.classList.toggle("btn-blue", treeState.showWeaponSets);
    e.currentTarget.classList.toggle("btn-ghost", !treeState.showWeaponSets);
    document.getElementById("wsLegendSpan").style.display = treeState.showWeaponSets ? "inline" : "none";
    drawTree();
  };
  document.getElementById("rescanNowBtn").onclick = async () => {
    const btn = document.getElementById("rescanNowBtn");
    if (!isLocalBridge) { showToast("Waiting for local companion engine..."); return; }
    btn.classList.add("spinning");
    btn.disabled = true;
    try {
      const r = await (await apiFetch("/api/rescan", { method: "POST", cache: "no-store" })).json();
      if (r && r.ok) {
        if (r.status) liveStatusInfo = r.status;
        if (r.build && r.build.ok) liveBuildData = r.build;
        if (r.state) {
          liveServerState = r.state;
          if (r.state.character) {
            if (r.state.character.name) state.charName = r.state.character.name;
            if (r.state.character.level > 1) state.level = r.state.character.level;
          }
          if (r.state.location && r.state.location.zone) state.currentZone = r.state.location.zone;
          if (r.state.location && r.state.location.areaLevel) state.currentAreaLevel = r.state.location.areaLevel;
          mergeServerAutoBonuses(r.state);
          if (r.state.pobImport && r.state.pobImport.ok) applyPobImportData(r.state.pobImport);
          importRecentLoadout(true);
        }
        if (r.status && typeof r.status.size === "number") fileOffset = r.status.size;
        saveState();
        renderAll();
        syncHud();
        const pts = getTotalEarnedPoints().total;
        showToast(`Synced! Lvl ${state.level} · ${pts} pts · ${state.currentZone || "Ready"}`);
      } else {
        showToast("Sync failed — check companion status.");
      }
    } catch (_) {
      showToast("Could not reach local companion.");
    } finally {
      btn.classList.remove("spinning");
      btn.disabled = false;
    }
  };

  document.getElementById("moveHudBtn").onclick = () => {
    if (!isLocalBridge) { showToast("Waiting for local companion engine..."); return; }
    apiFetch("/api/action", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ action: "toggle_move_mode" })
    }).then(() => showToast("Overlay unlocked — drag it anywhere, then press F11 or click Lock."))
      .catch(() => {});
  };

  document.getElementById("viewMainBtn").onclick = () => {
    treeState.mode = "main"; treeState.focusedStepIdx = null;
    document.getElementById("viewMainBtn").classList.add("active");
    document.getElementById("viewAscBtn").classList.remove("active");
    focusNextPassiveNode(true); updateTreeDirective(); drawTree();
  };
  document.getElementById("viewAscBtn").onclick = () => {
    treeState.mode = "asc"; treeState.focusedStepIdx = null;
    document.getElementById("viewAscBtn").classList.add("active");
    document.getElementById("viewMainBtn").classList.remove("active");
    fitNodesInView(getActiveTreeNodes(), 100, true); updateTreeDirective(); drawTree();
  };
  document.getElementById("focusNextBtn").onclick = () => { focusNextPassiveNode(true); drawTree(); };
  document.getElementById("fitBuildBtn").onclick = () => fitBuildNodes(true);
  document.getElementById("zoomInBtn").onclick = () => {
    setCameraTarget(treeState.camX, treeState.camY, Math.min(0.85, treeState.zoom * 1.28), true);
  };
  document.getElementById("zoomOutBtn").onclick = () => {
    setCameraTarget(treeState.camX, treeState.camY, Math.max(0.05, treeState.zoom * 0.78), true);
  };

  const upFilterGrp = document.getElementById("upgradeFilterGroup");
  if (upFilterGrp) {
    upFilterGrp.querySelectorAll("[data-upfilter]").forEach(b => {
      b.onclick = () => {
        state.upgradeFilter = b.dataset.upfilter;
        saveState();
        renderLevelUpgradeRoadmap();
      };
    });
  }
  const tickPastUpBtn = document.getElementById("tickPastUpgradesBtn");
  if (tickPastUpBtn) {
    tickPastUpBtn.onclick = () => {
      const lvl = state.level || 1;
      for (const tier of LEVEL_UPGRADE_ROADMAP) {
        if (tier.maxLvl < lvl) {
          for (const it of tier.items) state.checkedUpgrades[it.id] = true;
        }
      }
      saveState();
      renderLevelUpgradeRoadmap();
      showToast("Marked earlier level upgrades done!");
    };
  }

  document.getElementById("quickCopyRegexBtn").onclick = () => copyText(VENDOR_REGEX);
  const gpsSel = document.getElementById("gpsManualSelect");
  ZONE_GPS.forEach(z => {
    const o = document.createElement("option");
    o.value = z.key;
    o.textContent = z.name;
    gpsSel.appendChild(o);
  });
  gpsSel.onchange = () => { if (gpsSel.value) renderSkillsAndZone(gpsSel.value); };

  document.getElementById("toggleScanModeBtn").onclick = () => {
    scanMode = !scanMode;
    const btn = document.getElementById("toggleScanModeBtn");
    btn.textContent = scanMode ? "Scanning (F6): ON — Hover Gear" : "Scan Loadout (F6): OFF";
    btn.classList.toggle("active", scanMode);
    if (isLocalBridge) {
      apiFetch("/api/action", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "toggle_scan_mode", value: scanMode })
      }).catch(() => {});
    }
  };
  document.getElementById("importRecentGearBtn").onclick = async () => {
    if (isLocalBridge) {
      try { liveServerState = await (await apiFetch("/api/state", { cache: "no-store" })).json(); } catch (_) {}
    }
    importRecentLoadout(false);
  };
  function setInspectorTab(which) {
    const rD = document.getElementById("routeListDrawer");
    const sD = document.getElementById("treeStatsDrawer");
    const pD = document.getElementById("pobDiffDrawer");
    const rB = document.getElementById("toggleRouteTabBtn");
    const sB = document.getElementById("toggleTreeStatsBtn");
    const pB = document.getElementById("togglePobDiffBtn");
    if (rD) rD.style.display = which === "route" ? "block" : "none";
    if (sD) sD.style.display = which === "stats" ? "block" : "none";
    if (pD) pD.style.display = which === "pob" ? "block" : "none";
    if (rB) rB.classList.toggle("active", which === "route");
    if (sB) sB.classList.toggle("active", which === "stats");
    if (pB) pB.classList.toggle("active", which === "pob");
    if (which === "stats") renderTreeStats();
    if (which === "pob") renderPobDiff();
  }
  const routeTabBtn = document.getElementById("toggleRouteTabBtn");
  if (routeTabBtn) routeTabBtn.onclick = () => setInspectorTab("route");
  document.getElementById("toggleTreeStatsBtn").onclick = () => setInspectorTab("stats");
  document.getElementById("togglePobDiffBtn").onclick = () => setInspectorTab("pob");

  document.getElementById("importPobBtn").onclick = async () => {
    const code = (document.getElementById("pobCodeInput").value || "").trim();
    if (!code) { showToast("Paste a PoB2 share code, pobb.in link, or XML first."); return; }
    if (!isLocalBridge) { showToast("Waiting for local companion engine..."); return; }
    const btn = document.getElementById("importPobBtn");
    btn.disabled = true; btn.textContent = "Decoding...";
    try {
      const r = await (await apiFetch("/api/pob-import", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ code })
      })).json();
      if (r && r.ok) {
        applyPobImportData(r);
        showToast(`Imported PoB2 tree (${r.nodeCount} nodes)! Gold = matched, Red = refund.`);
      } else {
        showToast((r && r.error) || "Could not decode PoB2 code.");
      }
    } catch (_) {
      showToast("Failed to reach local PoB2 decoder.");
    } finally {
      btn.disabled = false; btn.textContent = "Compare My Tree";
    }
  };

  document.getElementById("clearPobDiffBtn").onclick = async () => {
    applyPobImportData(null);
    document.getElementById("pobCodeInput").value = "";
    if (isLocalBridge) {
      apiFetch("/api/pob-import", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ clear: true }) }).catch(() => {});
    }
    showToast("Cleared PoB2 diff — back to step guide.");
  };

  document.getElementById("exportPobGearBtn").onclick = () => {
    const blocks = [];
    for (const s of GEAR_SLOTS) {
      const it = state.equippedGear[s.key];
      if (it && it.raw) blocks.push(it.raw.trim());
    }
    if (!blocks.length) { showToast("No equipped gear scanned yet — press F6 in PoE 2 first!"); return; }
    copyText(blocks.join("\n\n"), `Copied ${blocks.length} items for Path of Building 2!`);
  };

  document.getElementById("clearAllGearBtn").onclick = () => {
    state.equippedGear = {}; state.equippedXbow = null;
    saveState(); renderGear(); syncHud();
  };
  document.getElementById("evalManualBtn").onclick = () => {
    const t = document.getElementById("manualItemPaste").value.trim();
    if (!t.includes("Item Class:")) { showToast("Paste PoE 2 Ctrl+C item text"); return; }
    evaluateItem(t, true);
  };

  document.getElementById("hideDoneToggle").onclick = (e) => {
    state.hideDone = !state.hideDone;
    e.currentTarget.textContent = state.hideDone ? "Show Checked" : "Hide Checked";
    saveState(); renderActsAndTools();
  };
  document.getElementById("resetChecks").onclick = () => { state.checked = {}; saveState(); renderAll(); syncHud(); };

  document.getElementById("saveOverridesBtn").onclick = async () => {
    const body = {
      campaignCrossbows: document.getElementById("ovCrossbows").checked,
      endgameTier4: document.getElementById("ovEndgameT4").checked,
      bossResRings: document.getElementById("ovBossRings").checked,
      spiritGear: document.getElementById("ovSpiritGear").checked,
      coopPartner: document.getElementById("ovCoopPartner").checked,
      squadWeapons: document.getElementById("ovSquad").checked,
      campaignSalvage: document.getElementById("ovSalvage").checked
    };
    try {
      await apiFetch("/api/overrides", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
      showToast("Saved (Medal-safe)! Reload filter in PoE 2.");
    } catch (_) {}
  };
  const pickLogBtn = document.getElementById("pickClientLogBtn");
  if (pickLogBtn) {
    pickLogBtn.onclick = async () => {
      if (!isLocalBridge) { showToast("Waiting for local companion engine..."); return; }
      try {
        const r = await (await apiFetch("/api/pick-client-log", { method: "POST" })).json();
        if (r && r.ok) {
          showToast(`Connected Client.txt: ${r.path}`);
          const rs = document.getElementById("rescanNowBtn");
          if (rs) rs.click();
        }
      } catch (_) { showToast("Could not open file picker."); }
    };
  }
  const openDocsBtn = document.getElementById("openDocsFolderBtn");
  if (openDocsBtn) {
    openDocsBtn.onclick = () => {
      if (!isLocalBridge) return;
      apiFetch("/api/open-docs-folder", { method: "POST" }).catch(() => {});
    };
  }

  document.getElementById("backupConfigBtn").onclick = async () => {
    try {
      const r = await (await apiFetch("/api/backup-config", { method: "POST" })).json();
      showToast(r.ok ? "INI backup saved" : "Backup failed");
    } catch (_) {}
  };

  const ci = document.getElementById("charNameInput");
  ci.value = state.charName || "";
  ci.onchange = () => { state.charName = ci.value.trim(); saveState(); renderAll(); syncHud(); };

  // Re-hydrate stored gear & lastEvaluated with latest PoE 2 parser
  for (const s of GEAR_SLOTS) {
    const it = state.equippedGear[s.key];
    if (it && it.raw) {
      const fresh = parsePoE2Item(it.raw);
      if (fresh) {
        fresh.price = it.price || null;
        state.equippedGear[s.key] = fresh;
        if (s.key === "Weapon") state.equippedXbow = fresh;
      }
    }
  }
  if (state.lastEvaluated && state.lastEvaluated.raw) {
    const freshLast = parsePoE2Item(state.lastEvaluated.raw);
    if (freshLast) {
      freshLast.headline = state.lastEvaluated.headline || freshLast.displayName;
      freshLast.detail = state.lastEvaluated.detail || "";
      freshLast.verdictColor = state.lastEvaluated.verdictColor || "var(--text)";
      freshLast.advisorNote = state.lastEvaluated.advisorNote || "";
      freshLast.price = state.lastEvaluated.price || null;
      state.lastEvaluated = freshLast;
    }
  }

  // Inject Wraeclast Forged SVG crest, icons & engraved dividers
  if (window.ARC_ICONS) {
    const bc = document.getElementById("brandCrestSlot");
    if (bc) bc.innerHTML = window.ARC_ICONS.crest;
    const si = document.getElementById("syncSpinIcon");
    if (si) si.innerHTML = window.ARC_ICONS.sync;
    const d1 = document.getElementById("divTotalsSlot");
    if (d1) d1.innerHTML = window.ARC_ICONS.divider;
    const d2 = document.getElementById("divRouteSlot");
    if (d2) d2.innerHTML = window.ARC_ICONS.divider;
  }

  // Keep Passive Tree canvas sized & centered whenever window appears or resizes
  if (typeof ResizeObserver !== "undefined" && treeWrap) {
    new ResizeObserver(() => {
      const r = treeWrap.getBoundingClientRect();
      if (r.width > 40 && r.height > 40) {
        resizeTreeCanvas();
        if (liveTreeData && !treeState.initializedCamera) {
          focusNextPassiveNode(false);
        } else {
          drawTree();
        }
      }
    }).observe(treeWrap);
  }

  // Initialize UI
  document.getElementById("hideDoneToggle").textContent = state.hideDone ? "Show Checked" : "Hide Checked";
  const qaParams = new URLSearchParams(window.location.search);
  const initialTab = qaParams.get("qaTab");
  const initialAdv = qaParams.get("qaAdvisor");
  if (["top", "all", "uniques"].includes(initialAdv)) state.advisorView = initialAdv;
  setTab(["tree", "skills", "gear", "tools"].includes(initialTab) ? initialTab : "tree");
  resizeTreeCanvas();
  renderAll();
  connectBridge();
})();
