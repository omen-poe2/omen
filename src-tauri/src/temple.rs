//! PoE 2 `1.0.1` Vaal Temple (Atziri's Temple) Data-Mined Catalog,
//! Live Economy Valuation, Client.txt Awareness, Unique Lookup & Atomic Persistence.
//!
//! 100% GGG ToS compliant: zero screen capture, zero OCR, zero memory reading,
//! strictly read-only Client.txt state inspection and local JSON persistence.

use crate::paths::temple_state_path;
use crate::pricing::{build_trade2_url, classify_exchange_category, lookup_currency_ex_sync};
use crate::roi_tracker::{is_vaal_temple_hub, is_vaal_temple_run};
use crate::state::{write_file_atomic, AppPaths, LiveState, PriceCache, PriceItemRecord};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

/// Maximum serialized size (512 KB) accepted by `POST /api/temple/state`.
pub const MAX_TEMPLE_STATE_BYTES: usize = 512 * 1024;

#[inline]
fn round1(v: f64) -> f64 {
    if v.is_finite() {
        (v * 10.0).round() / 10.0
    } else {
        0.0
    }
}

#[inline]
fn round2(v: f64) -> f64 {
    if v.is_finite() {
        (v * 100.0).round() / 100.0
    } else {
        0.0
    }
}

#[inline]
fn round3(v: f64) -> f64 {
    if v.is_finite() {
        (v * 1000.0).round() / 1000.0
    } else {
        0.0
    }
}

#[inline]
fn round_ex(v: f64) -> f64 {
    if !v.is_finite() || v <= 0.0 {
        0.0
    } else if v < 1.0 {
        (v * 10000.0).round() / 10000.0
    } else if v < 100.0 {
        round2(v)
    } else {
        round1(v)
    }
}

#[inline]
fn safe_div_rate(cache: &PriceCache) -> f64 {
    if cache.divine_price.is_finite() && cache.divine_price > 0.5 {
        cache.divine_price
    } else {
        300.0
    }
}

/// Live-priced or offline-fallback Vaal Temple currency / reward item.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplePricedItem {
    pub key: String,
    pub name: String,
    pub ex: f64,
    pub div: f64,
    pub live: bool,
    pub change_7d_pct: Option<f64>,
    pub volume: Option<u64>,
    pub icon_url: String,
    pub trade_url: String,
    pub role: String,
}

/// Dynamic EV & destabilisation rule metadata for one Vaal Temple room.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempleRoomValue {
    pub id: String,
    pub name: String,
    pub tier_cap: u8,
    pub est_ex: f64,
    pub est_div: f64,
    pub live_priced: bool,
    pub destabilises_on_use: bool,
    pub anchor_item: String,
    pub bench_note: String,
}

/// Compact market entry for Soul Cores and Lineage Support Gems.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempleMarketEntry {
    pub name: String,
    pub ex: f64,
    pub div: f64,
    pub change_7d_pct: Option<f64>,
    pub volume: Option<u64>,
    pub icon_url: String,
    pub trade_url: String,
}

/// One of the 4 PoE 2 `1.0.1` Ancient Theses (socketable Vaal Soul Cores).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempleThesisEntry {
    pub name: String,
    pub internal_id: String,
    pub ex: f64,
    pub div: f64,
    pub live: bool,
    pub icon_url: String,
    pub trade_url: String,
    pub slot_effects: Vec<String>,
}

/// PoE 2 `1.0.1` Biome Mastery / Adept / Local Knowledge metadata for Terraforming Research rooms.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempleBiomeInfo {
    pub id: String,
    pub name: String,
    pub mastery: Vec<String>,
    pub adept: Vec<String>,
    pub local_knowledge: String,
    pub best_for: String,
}

/// One of the 12 PoE 2 `1.0.1` Transcendent Limbs (6 Arms, 6 Legs from `incursionlimb.lua`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscendentLimbInfo {
    pub id: String,
    pub name: String,
    pub slot: String,
    pub implicit: String,
    pub tags: Vec<String>,
}

/// Key PoE 2 `1.0.1` Incursion / Atziri's Temple Atlas Passive Notable.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempleAtlasNotable {
    pub id: String,
    pub name: String,
    pub effect: String,
    pub priority: String,
    pub synergy: String,
}

/// Economy-driven room priority weights fed directly into Omen's Temple Solver:
/// - `smithy`: multiplier around `1.0` (`0.75..=1.80`) consumed by `engine.mjs:smithyValue/farmValue`
/// - restricted vaults & crafting benches: `4.0..=64.0` scale aligned with `rewardWorth` (`reward=32`, Rush detour `>=16`)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempleSolverWeights {
    pub extraction: f64,
    pub corruption: f64,
    pub sacrifice: f64,
    pub alchemy: f64,
    pub thaumaturge: f64,
    pub tablets: f64,
    pub smithy: f64,
    pub gems: f64,
    pub augments: f64,
    pub reward: f64,
}

/// Read-only Client.txt zone status for Vaal Ruins Hub and Atziri's Temple runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientTempleStatus {
    pub in_temple: bool,
    pub in_hub: bool,
    pub last_zone: String,
    pub recently_finished_temple: bool,
}

/// Full response returned by `GET /api/temple/economy`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempleEconomySnapshot {
    pub ok: bool,
    pub league: String,
    pub divine_ex: f64,
    pub loaded: bool,
    pub items: BTreeMap<String, TemplePricedItem>,
    pub room_values: BTreeMap<String, TempleRoomValue>,
    pub top_soul_cores: Vec<TempleMarketEntry>,
    pub top_lineage_gems: Vec<TempleMarketEntry>,
    pub top_theses: Vec<TempleThesisEntry>,
    pub biomes: Vec<TempleBiomeInfo>,
    pub limbs: Vec<TranscendentLimbInfo>,
    pub atlas_notables: Vec<TempleAtlasNotable>,
    pub solver_weights: TempleSolverWeights,
    pub client_temple: ClientTempleStatus,
}

/// Atomic persistence envelope saved to `%APPDATA%\Omen\omen_temple_state.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplePersistedEnvelope {
    pub saved_at_utc: String,
    pub state: Value,
}

/// Single ranked unique item match for the Ancient Reliquary Vault lookup helper.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempleUniqueMatch {
    pub name: String,
    pub base_type: String,
    pub ex: f64,
    pub div: f64,
    pub trade_url: String,
    pub icon_url: String,
}

struct TrackedTempleItemSpec {
    key: &'static str,
    name: &'static str,
    aliases: &'static [&'static str],
    fallback_div: f64,
    is_gem: bool,
    role: &'static str,
}

const TRACKED_TEMPLE_ITEMS: &[TrackedTempleItemSpec] = &[
    TrackedTempleItemSpec {
        key: "orb_of_extraction",
        name: "Orb of Extraction",
        aliases: &[],
        fallback_div: 2.38,
        is_gem: false,
        role: "Destroys an item to recover socketed Runes, Soul Cores, or Augments intact.",
    },
    TrackedTempleItemSpec {
        key: "architects_orb",
        name: "Architect's Orb",
        aliases: &["architects orb"],
        fallback_div: 1.88,
        is_gem: false,
        role: "Double-corrupts corrupted equipment or jewels (50% second implicit, 50% destroy).",
    },
    TrackedTempleItemSpec {
        key: "vaal_cultivation_orb",
        name: "Vaal Cultivation Orb",
        aliases: &[],
        fallback_div: 1.13,
        is_gem: false,
        role: "Replaces up to two modifiers on a corrupted Unique with exclusive Vaal modifiers.",
    },
    TrackedTempleItemSpec {
        key: "core_destabiliser",
        name: "Core Destabiliser",
        aliases: &["core destabilizer"],
        fallback_div: 0.84,
        is_gem: false,
        role: "Unpredictably modifies a Soul Core (duplicate, transform, upgrade to Ancient, or destroy).",
    },
    TrackedTempleItemSpec {
        key: "crystallised_corruption",
        name: "Crystallised Corruption",
        aliases: &["crystallized corruption"],
        fallback_div: 0.51,
        is_gem: false,
        role: "Unpredictably modifies a corrupted Skill Gem for extra level/quality or destroys it.",
    },
    TrackedTempleItemSpec {
        key: "ancient_infuser",
        name: "Ancient Infuser",
        aliases: &[],
        fallback_div: 0.17,
        is_gem: false,
        role: "Unpredictably upgrades a Precursor Tablet (extra mod, +10 uses, transform, or destroy).",
    },
    TrackedTempleItemSpec {
        key: "vaal_catalysing_infuser",
        name: "Vaal Catalysing Infuser",
        aliases: &["vaal catalyzing infuser"],
        fallback_div: 1.98,
        is_gem: false,
        role: "Pushes Ring/Amulet quality up to 30% with a chance to corrupt the item.",
    },
    TrackedTempleItemSpec {
        key: "vaal_blacksmiths_infuser",
        name: "Vaal Blacksmith's Infuser",
        aliases: &["vaal blacksmiths infuser"],
        fallback_div: 1.11,
        is_gem: false,
        role: "Pushes Martial Weapon quality up to 30% with a chance to corrupt the item.",
    },
    TrackedTempleItemSpec {
        key: "vaal_armourers_infuser",
        name: "Vaal Armourer's Infuser",
        aliases: &["vaal armourers infuser", "vaal armorer's infuser"],
        fallback_div: 0.16,
        is_gem: false,
        role: "Pushes Armour/Shield quality up to 30% with a chance to corrupt the item.",
    },
    TrackedTempleItemSpec {
        key: "vaal_arcanists_infuser",
        name: "Vaal Arcanist's Infuser",
        aliases: &["vaal arcanists infuser"],
        fallback_div: 0.01,
        is_gem: false,
        role: "Pushes Wand/Staff/Sceptre quality up to 30% with a chance to corrupt the item.",
    },
    TrackedTempleItemSpec {
        key: "vaal_siphoner",
        name: "Vaal Siphoner",
        aliases: &[],
        fallback_div: 0.45,
        is_gem: false,
        role: "Incubates on corrupted Rare Jewellery; lowers one mod tier to boost remaining rolls.",
    },
    TrackedTempleItemSpec {
        key: "atziris_communion",
        name: "Atziri's Communion",
        aliases: &["atziris communion"],
        fallback_div: 3.5,
        is_gem: true,
        role: "Lineage Support: Persistent skills reserve Life instead of Spirit (non-minion).",
    },
    TrackedTempleItemSpec {
        key: "zerphis_infamy",
        name: "Zerphi's Infamy",
        aliases: &["zerphis infamy"],
        fallback_div: 2.2,
        is_gem: true,
        role: "Lineage Support: Self-used Attacks/Warcries build Glory from Life spent for big AoE/damage.",
    },
];

struct ThesisSpec {
    name: &'static str,
    internal_id: &'static str,
    fallback_div: f64,
    slot_effects: &'static [&'static str],
}

const ANCIENT_THESES: &[ThesisSpec] = &[
    ThesisSpec {
        name: "Guatelitzi's Thesis",
        internal_id: "ThesisOfBlood",
        fallback_div: 1.4,
        slot_effects: &[
            "Helmet: Gain Armour equal to 35% of Life lost from hits in the past 8 seconds",
            "Body Armour: 10% of Physical Damage prevented Recouped as Life",
            "Boots: 25% increased Movement Speed while Sprinting (lose 5% max Life/sec while Sprinting)",
        ],
    },
    ThesisSpec {
        name: "Jiquani's Thesis",
        internal_id: "ThesisOfSouls",
        fallback_div: 1.6,
        slot_effects: &[
            "Helmet: +1 to maximum Mana per 3 Item Armour on Equipped Helmet",
            "Gloves: Energy Shield Recharge starts after spending 2000 total Mana (2s cooldown)",
            "Boots: Increases and reductions to Movement Speed also apply to Energy Shield Recharge Rate",
        ],
    },
    ThesisSpec {
        name: "Quipolatl's Thesis",
        internal_id: "ThesisOfScience",
        fallback_div: 1.3,
        slot_effects: &[
            "Helmet: Random Glory skill generates 50% of max Glory when your Marks activate",
            "Body Armour: +75% of Armour also applies to Chaos Damage while on full Energy Shield",
            "Gloves: Energy Shield Recharge starts when your Minions revive by timer",
        ],
    },
    ThesisSpec {
        name: "Citaqualotl's Thesis",
        internal_id: "ThesisOfSacrifice",
        fallback_div: 1.2,
        slot_effects: &[
            "Body Armour: Recoup 50% of Damage taken by your Offerings as Life",
            "Gloves: One Persistent Minion revives when an Offering expires",
            "Boots: Sacrifice 10% of max Life to gain that much Guard when you Dodge Roll",
        ],
    },
];

/// Canonical PoE 2 `1.0.1` Biomes for Terraforming Research rooms and Atlas planning.
pub fn canonical_temple_biomes() -> Vec<TempleBiomeInfo> {
    vec![
        TempleBiomeInfo {
            id: "forest".to_string(),
            name: "Forest".to_string(),
            mastery: vec![
                "60% increased chance to find Uncut Gems".to_string(),
                "60% increased chance to find Lineage Supports".to_string(),
                "18% increased Rare Monsters".to_string(),
            ],
            adept: vec![
                "100% increased chance of Rogue Exiles".to_string(),
                "10% chance to be a Rogue Exile Hunting Ground".to_string(),
                "30% increased Rare Monsters".to_string(),
                "Possessed Beasts have a chance per empowerment to release Spirits on death".to_string(),
            ],
            local_knowledge: "40% increased chance to drop Jewels".to_string(),
            best_for: "Lineage Support Gems, Uncut Gems, Jewels & Rogue Exile farming".to_string(),
        },
        TempleBiomeInfo {
            id: "grass".to_string(),
            name: "Grass".to_string(),
            mastery: vec![
                "12% chance Basic Currencies are upgraded to Greater Currencies".to_string(),
                "6% chance Greater Currencies are upgraded to Perfect Currencies".to_string(),
                "20% increased Effectiveness of Monsters".to_string(),
            ],
            adept: vec![
                "100% increased chance of Azmeri Spirits".to_string(),
                "6% increased Pack Size".to_string(),
                "20% increased chance for Azmeri Spirits to be Sacred Spirits".to_string(),
                "10% chance Summoning Circles also summon an Azmeri Spirit".to_string(),
            ],
            local_knowledge: "40% increased chance to drop Socket Currency".to_string(),
            best_for: "Greater/Perfect Currency upgrades, Pack Size & Socket Currency".to_string(),
        },
        TempleBiomeInfo {
            id: "swamp".to_string(),
            name: "Swamp".to_string(),
            mastery: vec![
                "30% chance Chaos Orbs drop as Exalted Orbs".to_string(),
                "15% chance Exalted Orbs drop as Chaos Orbs".to_string(),
                "8% increased Pack Size".to_string(),
            ],
            adept: vec![
                "100% increased chance of Summoning Circles".to_string(),
                "15% chance a Rare Monster is replaced by a random Map Boss".to_string(),
                "5% increased Rarity from Unique Monsters per Monster Modifier".to_string(),
            ],
            local_knowledge: "40% increased chance to drop Basic Currency (including Divine Orbs)".to_string(),
            best_for: "Raw Basic Currency (Divine/Chaos/Exalted) & extra Map Boss loot".to_string(),
        },
        TempleBiomeInfo {
            id: "water".to_string(),
            name: "Water".to_string(),
            mastery: vec![
                "Chests contain 20% increased Currency".to_string(),
                "Chests contain 20% increased Jewellery".to_string(),
                "60% increased Gold found".to_string(),
            ],
            adept: vec![
                "100% increased chance of Shrines".to_string(),
                "25% chance Magic Packs have an additional Modifier".to_string(),
                "20% increased Magic Monsters".to_string(),
                "Shrines are worshipped by 1 additional Pack of Monsters".to_string(),
            ],
            local_knowledge: "40% increased chance to drop Basic Currency (including Divine Orbs)".to_string(),
            best_for: "Basic Currency, Temple Treasure Chests, Jewellery & Gold sustain".to_string(),
        },
        TempleBiomeInfo {
            id: "mountain".to_string(),
            name: "Mountain".to_string(),
            mastery: vec![
                "60% increased Quantity of Tablets found".to_string(),
                "60% increased Quantity of Runes found".to_string(),
                "8% increased Rarity of Items found".to_string(),
            ],
            adept: vec![
                "100% increased chance of Strongboxes".to_string(),
                "20% increased Quantity of Items found in Chests".to_string(),
                "60% increased Effect of Buffs granted by Shrines".to_string(),
                "Strongboxes grant a random Shrine Buff".to_string(),
            ],
            local_knowledge: "40% increased chance to drop Gold".to_string(),
            best_for: "Precursor Tablets, Runes, Chest Quantity & Strongbox bursts".to_string(),
        },
        TempleBiomeInfo {
            id: "desert".to_string(),
            name: "Desert".to_string(),
            mastery: vec![
                "20% chance Regal Orbs drop as Alchemy Orbs".to_string(),
                "20% chance Alchemy Orbs drop as Regal Orbs".to_string(),
                "10-15% increased Effectiveness of Monsters".to_string(),
            ],
            adept: vec![
                "100% increased chance of Essences".to_string(),
                "30% increased chance for Essences to be Perfect Essences".to_string(),
                "15% increased chance Rare Packs have an Additional Rare Monster".to_string(),
                "20% increased chance of Monster Modifiers on Rare Monsters".to_string(),
            ],
            local_knowledge: "40% increased chance to drop Baryas and Inscribed Ultimatums".to_string(),
            best_for: "Perfect Essences, Rare Monster density & Trial keys (Baryas / Ultimatums)".to_string(),
        },
    ]
}

/// Canonical 12 PoE 2 `1.0.1` Transcendent Limbs (6 Arms, 6 Legs from `Bases/incursionlimb.lua`).
pub fn canonical_transcendent_limbs() -> Vec<TranscendentLimbInfo> {
    vec![
        TranscendentLimbInfo {
            id: "Arm1".to_string(),
            name: "Guarding Arm".to_string(),
            slot: "Arm".to_string(),
            implicit: "(8-12)% increased Block chance".to_string(),
            tags: vec!["block".to_string()],
        },
        TranscendentLimbInfo {
            id: "Arm2".to_string(),
            name: "Combat Arm".to_string(),
            slot: "Arm".to_string(),
            implicit: "(6-10)% increased Attack Speed".to_string(),
            tags: vec!["attack".to_string(), "speed".to_string()],
        },
        TranscendentLimbInfo {
            id: "Arm3".to_string(),
            name: "Caster Arm".to_string(),
            slot: "Arm".to_string(),
            implicit: "(6-10)% increased Cast Speed".to_string(),
            tags: vec!["caster".to_string(), "speed".to_string()],
        },
        TranscendentLimbInfo {
            id: "Arm4".to_string(),
            name: "Decrepifying Arm".to_string(),
            slot: "Arm".to_string(),
            implicit: "(12-16)% increased Curse Magnitudes".to_string(),
            tags: vec!["caster".to_string(), "curse".to_string()],
        },
        TranscendentLimbInfo {
            id: "Arm5".to_string(),
            name: "Deflective Arm".to_string(),
            slot: "Arm".to_string(),
            implicit: "(6-10)% increased Deflection Rating".to_string(),
            tags: vec!["defences".to_string(), "evasion".to_string()],
        },
        TranscendentLimbInfo {
            id: "Arm6".to_string(),
            name: "Commanding Arm".to_string(),
            slot: "Arm".to_string(),
            implicit: "(15-25)% increased Presence Area of Effect".to_string(),
            tags: vec!["aura".to_string()],
        },
        TranscendentLimbInfo {
            id: "Leg1".to_string(),
            name: "Evasive Leg".to_string(),
            slot: "Leg".to_string(),
            implicit: "(20-30)% increased Evasion Rating".to_string(),
            tags: vec!["defences".to_string(), "evasion".to_string()],
        },
        TranscendentLimbInfo {
            id: "Leg2".to_string(),
            name: "Sprinters Leg".to_string(),
            slot: "Leg".to_string(),
            implicit: "(6-10)% increased Movement Speed while Sprinting".to_string(),
            tags: vec!["speed".to_string()],
        },
        TranscendentLimbInfo {
            id: "Leg3".to_string(),
            name: "Sturdy Leg".to_string(),
            slot: "Leg".to_string(),
            implicit: "(15-25)% increased Stun Threshold".to_string(),
            tags: vec!["stun".to_string()],
        },
        TranscendentLimbInfo {
            id: "Leg4".to_string(),
            name: "Surefooted Leg".to_string(),
            slot: "Leg".to_string(),
            implicit: "(5-10)% reduced Movement Speed Penalty from using Skills while moving".to_string(),
            tags: vec!["speed".to_string()],
        },
        TranscendentLimbInfo {
            id: "Leg5".to_string(),
            name: "Calm Leg".to_string(),
            slot: "Leg".to_string(),
            implicit: "(20-30)% increased Mana Regeneration Rate while moving".to_string(),
            tags: vec!["resource".to_string(), "mana".to_string()],
        },
        TranscendentLimbInfo {
            id: "Leg6".to_string(),
            name: "Restorative Leg".to_string(),
            slot: "Leg".to_string(),
            implicit: "(6-10)% of Damage taken Recouped as Life".to_string(),
            tags: vec!["resource".to_string(), "life".to_string()],
        },
    ]
}

/// Key PoE 2 `1.0.1` Incursion / Atziri's Temple Atlas Passive Notables.
pub fn canonical_temple_atlas_notables() -> Vec<TempleAtlasNotable> {
    vec![
        TempleAtlasNotable {
            id: "transcendent_progress".to_string(),
            name: "Transcendent Progress".to_string(),
            effect: "Allows Temple Rooms to be upgraded further, up to Tier 4.".to_string(),
            priority: "core".to_string(),
            synergy: "Mandatory for T4 Alchemy Boss, T4 Extraction, T4 Corruption, and peak room rewards.".to_string(),
        },
        TempleAtlasNotable {
            id: "royal_prerogative".to_string(),
            name: "Royal Prerogative".to_string(),
            effect: "Restricted Rooms have a 15% chance to avoid Destabilisation.".to_string(),
            priority: "core".to_string(),
            synergy: "Protects high-value T3/T4 chambers and preserves long upgrade chains between runs.".to_string(),
        },
        TempleAtlasNotable {
            id: "riches_of_the_empire".to_string(),
            name: "Riches of the Empire".to_string(),
            effect: "Temple Currency found inside Atziri's Temple has a 15% chance to be duplicated.".to_string(),
            priority: "core".to_string(),
            synergy: "Directly multiplies Orbs of Extraction, Architect's Orbs, Infusers, and Vaal Siphoners.".to_string(),
        },
        TempleAtlasNotable {
            id: "expanded_designs".to_string(),
            name: "Expanded Designs".to_string(),
            effect: "Defeating Xipocado, Royal Architect allows placing an additional Restricted Room.".to_string(),
            priority: "core".to_string(),
            synergy: "Accelerates temple construction and increases the density of top-tier payoff chambers.".to_string(),
        },
        TempleAtlasNotable {
            id: "protected_treasures".to_string(),
            name: "Protected Treasures".to_string(),
            effect: "Restricted Rooms have a 50% chance to contain additional chests or drop additional items.".to_string(),
            priority: "high".to_string(),
            synergy: "Pairs with Water/Mountain biome chest scaling and Treasure/Augment Vault rooms.".to_string(),
        },
        TempleAtlasNotable {
            id: "secrets_of_the_ancients".to_string(),
            name: "Secrets of the Ancients".to_string(),
            effect: "Adds Terraforming Research Restricted Rooms that apply Biome bonuses to the Temple.".to_string(),
            priority: "high".to_string(),
            synergy: "Unlocks Forest (Lineage Gems), Swamp/Water (Currency), Mountain (Tablets/Runes) targeting.".to_string(),
        },
        TempleAtlasNotable {
            id: "atziris_assets".to_string(),
            name: "Atziri's Assets".to_string(),
            effect: "Multi-choice specialization (Designs, Heirlooms, Offerings, Wealth) biasing Temple reward pools.".to_string(),
            priority: "high".to_string(),
            synergy: "Tune toward whichever Temple room reward class has the strongest live league prices.".to_string(),
        },
        TempleAtlasNotable {
            id: "training_and_preparation".to_string(),
            name: "Training and Preparation".to_string(),
            effect: "Atziri's Temple has +1 Area Level.".to_string(),
            priority: "high".to_string(),
            synergy: "Pushes Temple monster and item level into top endgame base and drop brackets.".to_string(),
        },
        TempleAtlasNotable {
            id: "stolen_authority".to_string(),
            name: "Stolen Authority".to_string(),
            effect: "35% increased Medallions found inside Atziri's Temple.".to_string(),
            priority: "high".to_string(),
            synergy: "Provides more room locks, swaps, and reconfiguration tools per Temple run.".to_string(),
        },
        TempleAtlasNotable {
            id: "power_relays".to_string(),
            name: "Power Relays".to_string(),
            effect: "10% increased effect of Room Temple Modifiers.".to_string(),
            priority: "high".to_string(),
            synergy: "Global multiplier across Thaumaturge, Corruption, Alchemy, and Vault room bonuses.".to_string(),
        },
        TempleAtlasNotable {
            id: "xipocados_machinations".to_string(),
            name: "Xipocado's Machinations".to_string(),
            effect: "1% increased effect of Room Temple Modifiers for each different Room in the Temple.".to_string(),
            priority: "high".to_string(),
            synergy: "Rewards diverse, wide Temple layouts with stacked global modifier scaling.".to_string(),
        },
        TempleAtlasNotable {
            id: "efficient_arteries".to_string(),
            name: "Efficient Arteries".to_string(),
            effect: "Increased effect of Room Temple Modifiers from Rooms with 4 adjacent connected Rooms.".to_string(),
            priority: "high".to_string(),
            synergy: "Rewards central 4-neighbor hubs (Generator/Thaumaturge intersections) in the grid.".to_string(),
        },
        TempleAtlasNotable {
            id: "bloodrite_vestments".to_string(),
            name: "Bloodrite Vestments".to_string(),
            effect: "Atziri's Vault drops a Sacrificial Regalia base item.".to_string(),
            priority: "situational".to_string(),
            synergy: "Take when farming high-ilvl Sacrificial Regalia crafting bases from Atziri kills.".to_string(),
        },
    ]
}

fn find_price_record<'a>(
    cache: &'a PriceCache,
    name: &str,
    aliases: &[&str],
) -> Option<&'a PriceItemRecord> {
    let primary = name.trim().to_ascii_lowercase();
    if let Some(rec) = cache
        .by_name
        .get(&primary)
        .or_else(|| cache.by_text.get(&primary))
    {
        if rec.current_price.is_finite() && rec.current_price > 0.0 {
            return Some(rec);
        }
    }
    for alias in aliases {
        let k = alias.trim().to_ascii_lowercase();
        if let Some(rec) = cache.by_name.get(&k).or_else(|| cache.by_text.get(&k)) {
            if rec.current_price.is_finite() && rec.current_price > 0.0 {
                return Some(rec);
            }
        }
    }
    None
}

fn resolve_tracked_item(
    cache: &PriceCache,
    league: &str,
    div_ex: f64,
    spec: &TrackedTempleItemSpec,
) -> TemplePricedItem {
    let rec_opt = find_price_record(cache, spec.name, spec.aliases);
    let live_ex = rec_opt
        .map(|r| r.current_price)
        .or_else(|| lookup_currency_ex_sync(cache, spec.name))
        .filter(|v| v.is_finite() && *v > 0.0);

    let (ex_raw, live) = match live_ex {
        Some(v) => (v, true),
        None => (spec.fallback_div * div_ex, false),
    };

    let trade_url = if spec.is_gem {
        build_trade2_url(league, spec.name, spec.name, "Gem", "Support Gems")
    } else {
        build_trade2_url(league, spec.name, "", "Currency", "Currency")
    };

    TemplePricedItem {
        key: spec.key.to_string(),
        name: spec.name.to_string(),
        ex: round_ex(ex_raw),
        div: round3(ex_raw / div_ex),
        live,
        change_7d_pct: rec_opt.and_then(|r| r.change_7d_pct),
        volume: rec_opt.and_then(|r| r.volume),
        icon_url: rec_opt.map(|r| r.icon_url.clone()).unwrap_or_default(),
        trade_url,
        role: spec.role.to_string(),
    }
}

fn collect_top_soul_cores(cache: &PriceCache, league: &str, div_ex: f64) -> Vec<TempleMarketEntry> {
    let mut seen = HashSet::new();
    let mut rows: Vec<&PriceItemRecord> = Vec::new();
    for rec in cache.by_name.values() {
        if !rec.current_price.is_finite() || rec.current_price <= 0.0 {
            continue;
        }
        let cat_lo = rec.category_api_id.trim().to_ascii_lowercase();
        let name_lo = rec.name.trim().to_ascii_lowercase();
        let text_lo = rec.text.trim().to_ascii_lowercase();
        let is_thesis = (name_lo.contains("thesis") || text_lo.contains("thesis"))
            && !name_lo.contains("synthesis")
            && !text_lo.contains("synthesis");
        if is_thesis {
            continue;
        }
        let is_soul_core = name_lo.contains("soul core")
            || text_lo.contains("soul core")
            || cat_lo == "soul_cores"
            || cat_lo == "soulcores"
            || cat_lo.contains("soul_core");
        if !is_soul_core || name_lo.is_empty() || !seen.insert(name_lo) {
            continue;
        }
        rows.push(rec);
    }
    rows.sort_by(|a, b| {
        b.current_price
            .partial_cmp(&a.current_price)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
    });
    rows.truncate(8);
    rows.into_iter()
        .map(|rec| TempleMarketEntry {
            name: rec.name.clone(),
            ex: round_ex(rec.current_price),
            div: round3(rec.current_price / div_ex),
            change_7d_pct: rec.change_7d_pct,
            volume: rec.volume,
            icon_url: rec.icon_url.clone(),
            trade_url: build_trade2_url(league, &rec.name, "", "Currency", "Soul Cores"),
        })
        .collect()
}

fn collect_top_lineage_gems(
    cache: &PriceCache,
    league: &str,
    div_ex: f64,
) -> Vec<TempleMarketEntry> {
    let mut seen = HashSet::new();
    let mut rows: Vec<&PriceItemRecord> = Vec::new();
    for rec in cache.by_name.values() {
        if !rec.current_price.is_finite() || rec.current_price <= 0.0 {
            continue;
        }
        let cat_lo = rec.category_api_id.trim().to_ascii_lowercase();
        let name_lo = rec.name.trim().to_ascii_lowercase();
        let is_lineage = cat_lo.contains("lineage")
            || name_lo == "atziri's communion"
            || name_lo == "zerphi's infamy";
        if !is_lineage || name_lo.is_empty() || !seen.insert(name_lo) {
            continue;
        }
        rows.push(rec);
    }
    rows.sort_by(|a, b| {
        b.current_price
            .partial_cmp(&a.current_price)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
    });
    rows.truncate(8);
    rows.into_iter()
        .map(|rec| TempleMarketEntry {
            name: rec.name.clone(),
            ex: round_ex(rec.current_price),
            div: round3(rec.current_price / div_ex),
            change_7d_pct: rec.change_7d_pct,
            volume: rec.volume,
            icon_url: rec.icon_url.clone(),
            trade_url: build_trade2_url(league, &rec.name, &rec.name, "Gem", "Support Gems"),
        })
        .collect()
}

fn collect_top_theses(cache: &PriceCache, league: &str, div_ex: f64) -> Vec<TempleThesisEntry> {
    let mut out: Vec<TempleThesisEntry> = ANCIENT_THESES
        .iter()
        .map(|spec| {
            let rec_opt = find_price_record(cache, spec.name, &[]);
            let live_ex = rec_opt
                .map(|r| r.current_price)
                .or_else(|| lookup_currency_ex_sync(cache, spec.name))
                .filter(|v| v.is_finite() && *v > 0.0);
            let (ex_raw, live) = match live_ex {
                Some(v) => (v, true),
                None => (spec.fallback_div * div_ex, false),
            };
            TempleThesisEntry {
                name: spec.name.to_string(),
                internal_id: spec.internal_id.to_string(),
                ex: round_ex(ex_raw),
                div: round3(ex_raw / div_ex),
                live,
                icon_url: rec_opt.map(|r| r.icon_url.clone()).unwrap_or_default(),
                trade_url: build_trade2_url(league, spec.name, "", "Currency", "Soul Cores"),
                slot_effects: spec.slot_effects.iter().map(|s| (*s).to_string()).collect(),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.ex.partial_cmp(&a.ex)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

fn item_div_and_live(items: &BTreeMap<String, TemplePricedItem>, key: &str, fallback: f64) -> (f64, bool) {
    items
        .get(key)
        .map(|it| (it.div, it.live))
        .unwrap_or((fallback, false))
}

fn scale_room_weight(est_div: f64) -> f64 {
    if !est_div.is_finite() || est_div <= 0.0 {
        return 4.0;
    }
    round1((est_div * 24.0).clamp(4.0, 64.0))
}

fn build_room_values_and_weights(
    items: &BTreeMap<String, TemplePricedItem>,
    top_soul_cores: &[TempleMarketEntry],
    top_lineage_gems: &[TempleMarketEntry],
    _top_theses: &[TempleThesisEntry],
    div_ex: f64,
) -> (BTreeMap<String, TempleRoomValue>, TempleSolverWeights) {
    let (ext_div, ext_live) = item_div_and_live(items, "orb_of_extraction", 2.38);
    let (arch_div, arch_live) = item_div_and_live(items, "architects_orb", 1.88);
    let (cult_div, cult_live) = item_div_and_live(items, "vaal_cultivation_orb", 1.13);
    let (destab_div, destab_live) = item_div_and_live(items, "core_destabiliser", 0.84);
    let (cryst_div, cryst_live) = item_div_and_live(items, "crystallised_corruption", 0.51);
    let (anc_inf_div, anc_inf_live) = item_div_and_live(items, "ancient_infuser", 0.17);
    let (cat_inf_div, cat_inf_live) = item_div_and_live(items, "vaal_catalysing_infuser", 1.98);
    let (bs_inf_div, bs_inf_live) = item_div_and_live(items, "vaal_blacksmiths_infuser", 1.11);
    let (arm_inf_div, arm_inf_live) = item_div_and_live(items, "vaal_armourers_infuser", 0.16);
    let (arc_inf_div, arc_inf_live) = item_div_and_live(items, "vaal_arcanists_infuser", 0.01);
    let (siph_div, siph_live) = item_div_and_live(items, "vaal_siphoner", 0.45);
    let (comm_div, comm_live) = item_div_and_live(items, "atziris_communion", 3.5);
    let (zerp_div, zerp_live) = item_div_and_live(items, "zerphis_infamy", 2.2);

    // Smithy (Masterwork Forge): equal-pool average across the 4 Vaal Infusers, reusable every run!
    let smithy_div = (cat_inf_div + bs_inf_div + arm_inf_div + arc_inf_div) / 4.0;
    let smithy_live = cat_inf_live || bs_inf_live || arm_inf_live || arc_inf_live;

    // Alchemy Lab (Grand/Decorous Phylactory): Soul Core Infuser -> Core Destabiliser (+ safe T4 Soul Core boss)
    let soul_avg_div = if !top_soul_cores.is_empty() {
        let take_n = top_soul_cores.len().min(4);
        let sum: f64 = top_soul_cores.iter().take(take_n).map(|s| s.div).sum();
        sum / take_n as f64
    } else {
        0.35
    };
    let alchemy_div = destab_div + (soul_avg_div * 0.15).min(0.45);
    let alchemy_live = destab_live || !top_soul_cores.is_empty();

    // Thaumaturge (Cathedral/Culmination): Gem Corrupter -> Crystallised Corruption
    let thaum_div = cryst_div;
    let thaum_live = cryst_live;

    // Flesh Surgeon (Transcension Device): non-tradeable Transcendent Limb mods (T3=1, T4=2)
    let surgeon_div = (siph_div * 0.55).max(0.35);
    let surgeon_live = siph_live;

    // Vault of Reverence (gems): restricted Historic Chest dropping 1 random Lineage Support Gem
    let lineage_avg_div = if !top_lineage_gems.is_empty() {
        let take_n = top_lineage_gems.len().min(4);
        let sum: f64 = top_lineage_gems.iter().take(take_n).map(|g| g.div).sum();
        sum / take_n as f64
    } else {
        (comm_div + zerp_div) * 0.5
    };
    let gems_div = (0.85 + lineage_avg_div * 0.04).clamp(0.85, 1.85);
    let gems_live = !top_lineage_gems.is_empty() || comm_live || zerp_live;

    // Jiquani's Vault (augments): restricted Rune Cache (Greater / Perfect Runes, NOT Soul Cores or Ancient Theses)
    let augments_div = 0.85;
    let augments_live = false;

    // Kishara's Vault (reward): restricted Currency & Jewellery chests (baseline upstream worth = 32)
    let reward_div = 1.33;
    let reward_live = false;

    let atziri_div =
        0.8 + comm_div * 0.22 + zerp_div * 0.22 + ext_div * 0.35 + arch_div * 0.35;
    let atziri_live = comm_live || zerp_live || ext_live || arch_live;

    let mut rooms = BTreeMap::new();
    let mut insert_room = |id: &str,
                           name: &str,
                           tier_cap: u8,
                           est_div: f64,
                           live_priced: bool,
                           destabilises_on_use: bool,
                           anchor_item: &str,
                           bench_note: &str| {
        let clean_div = if est_div.is_finite() && est_div > 0.0 {
            est_div
        } else {
            0.0
        };
        rooms.insert(
            id.to_string(),
            TempleRoomValue {
                id: id.to_string(),
                name: name.to_string(),
                tier_cap,
                est_ex: round_ex(clean_div * div_ex),
                est_div: round3(clean_div),
                live_priced,
                destabilises_on_use,
                anchor_item: anchor_item.to_string(),
                bench_note: bench_note.to_string(),
            },
        );
    };

    insert_room(
        "extraction",
        "Extraction Chamber",
        1,
        ext_div,
        ext_live,
        true,
        "Orb of Extraction",
        "Restricted Vault: destroys an item to recover socketed Runes, Soul Cores, or Ancient Theses; using the bench destabilises the room.",
    );
    insert_room(
        "smithy",
        "Smithy / Masterwork Forge",
        4,
        smithy_div,
        smithy_live,
        false,
        "Vaal Infuser (4-type avg)",
        "Reusable crafting room: T3/T4 Masterwork Forge grants one of the 4 Vaal Infusers (Catalysing, Blacksmith's, Armourer's, Arcanist's) and does NOT destabilise the room.",
    );
    insert_room(
        "corruption",
        "Corruption Chamber",
        4,
        arch_div,
        arch_live,
        true,
        "Architect's Orb",
        "Double-corrupts already-corrupted gear or jewels for a second implicit (50/50 destroy risk); using the altar destabilises the room.",
    );
    insert_room(
        "sacrifice",
        "Sacrificial Chamber",
        4,
        cult_div,
        cult_live,
        true,
        "Vaal Cultivation Orb",
        "Cultivates corrupted Vaal Uniques by replacing up to two mods with exclusive Vaal modifiers; using the bench destabilises the room.",
    );
    insert_room(
        "alchemy",
        "Alchemy Lab (Phylactory)",
        4,
        alchemy_div,
        alchemy_live,
        true,
        "Core Destabiliser",
        "Fighting the T4 Alchemy boss is safe (drops bonus Soul Cores and does NOT destabilise the room); clicking the Soul Core Infuser bench grants Core Destabiliser and destabilises the room.",
    );
    insert_room(
        "thaumaturge",
        "Thaumaturge (Cathedral)",
        4,
        thaum_div,
        thaum_live,
        true,
        "Crystallised Corruption",
        "Amplifies connected Corruption, Sacrifice, and Vault rooms; clicking the Gem Corrupter bench grants Crystallised Corruption (double-corrupts a Skill Gem) and destabilises the room.",
    );
    insert_room(
        "tablets",
        "Tablet Research Vault",
        1,
        anc_inf_div,
        anc_inf_live,
        true,
        "Ancient Infuser",
        "Restricted Vault: houses the Corrupted Precursor Machine for Precursor Tablets and Ancient Infuser rolls; using the machine destabilises the room.",
    );
    insert_room(
        "surgeon",
        "Flesh Surgeon",
        4,
        surgeon_div,
        surgeon_live,
        false,
        "Transcendent Limb",
        "Safe limb-crafting room: T3 Transcension Device grants 1 Transcendent Limb mod (T4 grants 2, non-tradeable) and does NOT destabilise the room.",
    );
    insert_room(
        "gems",
        "Vault of Reverence (Lineage Gem)",
        1,
        gems_div,
        gems_live,
        true,
        "Lineage Support Gem",
        "Restricted Historic Chest dropping 1 random Lineage Support Gem (high-variance jackpots); looting the vault destabilises the room.",
    );
    insert_room(
        "augments",
        "Jiquani's Vault (Rune Cache)",
        1,
        augments_div,
        augments_live,
        true,
        "Greater / Perfect Rune",
        "Restricted Rune Cache dropping Greater and Perfect Runes (NOT Soul Cores or Ancient Theses); looting the vault destabilises the room.",
    );
    insert_room(
        "reward",
        "Kishara's Vault (Currency)",
        1,
        reward_div,
        reward_live,
        true,
        "Currency & Jewellery Chests",
        "Restricted Currency and Jewellery chest vault that scales hard with Water/Grass biomes and Protected Treasures; looting destabilises it.",
    );
    insert_room(
        "atziri",
        "Atziri's Chamber",
        1,
        atziri_div,
        atziri_live,
        true,
        "Atziri's Communion",
        "Pinnacle Red Queen encounter dropping Lineage Supports, Royal Trove currency, and Sacrificial Regalia bases.",
    );

    // Calibrated to engine.mjs / encounters.mjs units:
    // - smithy: multiplier around 1.0 (0.75..=1.80) for smithyValue/farmValue
    // - vaults & benches: 4.0..=64.0 (reward=32.0 baseline, Rush detour >= 16.0)
    let weights = TempleSolverWeights {
        extraction: scale_room_weight(ext_div),
        corruption: scale_room_weight(arch_div),
        sacrifice: scale_room_weight(cult_div),
        alchemy: scale_room_weight(alchemy_div),
        thaumaturge: scale_room_weight(thaum_div),
        tablets: scale_room_weight(anc_inf_div),
        smithy: round2((smithy_div / 0.80).clamp(0.75, 1.80)),
        gems: round1((gems_div * 24.0).clamp(20.0, 42.0)),
        augments: round1((augments_div * 24.0).clamp(16.0, 28.0)),
        reward: 32.0,
    };

    (rooms, weights)
}

/// Read-only inspection of `LiveState` for Vaal Ruins Hub / Atziri's Temple presence.
pub fn detect_client_temple_status(live: &LiveState) -> ClientTempleStatus {
    let zone = live.location.zone.trim();
    let area_code = live.location.area_code.trim();
    let in_hub = is_vaal_temple_hub(zone, area_code);
    let in_temple = is_vaal_temple_run(zone, area_code);

    let in_other_combat_zone =
        !zone.is_empty() && !in_hub && !in_temple && !crate::log_parser::is_town_zone(zone);

    let recently_finished_temple = if in_temple || in_other_combat_zone {
        false
    } else if is_vaal_temple_run(
        &live.location.last_combat_zone,
        &live.location.last_combat_area_code,
    ) {
        true
    } else {
        let mut found = false;
        for z in live.recent_zones.iter().skip(1).take(3) {
            if is_vaal_temple_run(z, "") {
                found = true;
                break;
            }
            if !crate::log_parser::is_town_zone(z) && !is_vaal_temple_hub(z, "") {
                break;
            }
        }
        found
    };

    ClientTempleStatus {
        in_temple,
        in_hub,
        last_zone: zone.to_string(),
        recently_finished_temple,
    }
}

/// Builds the full Vaal Temple economy + catalog + live Client.txt status snapshot.
pub fn build_temple_economy_snapshot(
    cache: &PriceCache,
    live: &LiveState,
    active_league: &str,
) -> TempleEconomySnapshot {
    let league = if !active_league.trim().is_empty() {
        active_league.trim().to_string()
    } else if !cache.league.trim().is_empty() {
        cache.league.trim().to_string()
    } else {
        "Conquerors of Wraeclast".to_string()
    };
    let div_ex = safe_div_rate(cache);

    let mut items = BTreeMap::new();
    for spec in TRACKED_TEMPLE_ITEMS {
        let priced = resolve_tracked_item(cache, &league, div_ex, spec);
        items.insert(spec.key.to_string(), priced);
    }

    let top_soul_cores = collect_top_soul_cores(cache, &league, div_ex);
    let top_lineage_gems = collect_top_lineage_gems(cache, &league, div_ex);
    let top_theses = collect_top_theses(cache, &league, div_ex);

    let (room_values, solver_weights) = build_room_values_and_weights(
        &items,
        &top_soul_cores,
        &top_lineage_gems,
        &top_theses,
        div_ex,
    );

    TempleEconomySnapshot {
        ok: true,
        league,
        divine_ex: round1(div_ex),
        loaded: cache.loaded,
        items,
        room_values,
        top_soul_cores,
        top_lineage_gems,
        top_theses,
        biomes: canonical_temple_biomes(),
        limbs: canonical_transcendent_limbs(),
        atlas_notables: canonical_temple_atlas_notables(),
        solver_weights,
        client_temple: detect_client_temple_status(live),
    }
}

/// Loads saved Vaal Temple planner state from `%APPDATA%\Omen\omen_temple_state.json`.
pub fn load_temple_state(paths: &AppPaths) -> Option<TemplePersistedEnvelope> {
    let path = temple_state_path(paths);
    let raw = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str::<TemplePersistedEnvelope>(&raw).ok()
}

/// Validates and atomically saves Vaal Temple planner state to `%APPDATA%\Omen\omen_temple_state.json`.
pub fn save_temple_state(
    paths: &AppPaths,
    state: Value,
) -> Result<TemplePersistedEnvelope, String> {
    if !state.is_object() {
        return Err("Temple state payload must be a JSON object.".to_string());
    }
    let state_bytes = serde_json::to_vec(&state)
        .map_err(|e| format!("Failed to serialize temple state: {}", e))?;
    if state_bytes.len() > MAX_TEMPLE_STATE_BYTES {
        return Err(format!(
            "Temple state exceeds 512 KB limit ({} bytes).",
            state_bytes.len()
        ));
    }

    let envelope = TemplePersistedEnvelope {
        saved_at_utc: Utc::now().to_rfc3339(),
        state,
    };
    let envelope_bytes = serde_json::to_vec_pretty(&envelope)
        .map_err(|e| format!("Failed to encode temple state envelope: {}", e))?;

    let path = temple_state_path(paths);
    write_file_atomic(&path, &envelope_bytes)
        .map_err(|e| format!("Failed to save temple state atomically: {}", e))?;
    Ok(envelope)
}

fn extract_unique_base_type(name: &str, text: &str) -> String {
    let n = name.trim();
    let t = text.trim();
    if t.len() <= n.len() {
        return String::new();
    }
    let n_lo = n.to_ascii_lowercase();
    let t_lo = t.to_ascii_lowercase();
    if t_lo.starts_with(&n_lo) {
        t[n.len()..].trim().to_string()
    } else {
        String::new()
    }
}

/// Ranks top 8 matching Unique items from `PriceCache` for the Ancient Reliquary Vault card helper.
/// Sorted by match quality ascending (exact > prefix > word-prefix > name-contains > text-contains > all-tokens),
/// then Exalted price descending.
pub fn lookup_temple_unique(
    cache: &PriceCache,
    query: &str,
    league: &str,
) -> Vec<TempleUniqueMatch> {
    let effective_league = if !league.trim().is_empty() {
        league.trim()
    } else if !cache.league.trim().is_empty() {
        cache.league.trim()
    } else {
        "Conquerors of Wraeclast"
    };
    let div_ex = safe_div_rate(cache);
    let q = query.trim().to_ascii_lowercase();
    let tokens: Vec<&str> = q.split_whitespace().collect();

    let mut seen = HashSet::new();
    let mut ranked: Vec<(u8, &PriceItemRecord)> = Vec::new();

    for rec in cache.by_name.values() {
        if !rec.current_price.is_finite() || rec.current_price <= 0.0 {
            continue;
        }
        // Filter out exchange currencies, runes, soul cores, omens, essences, fragments, and lineage gems.
        if classify_exchange_category(rec).is_some() {
            continue;
        }
        let name_lo = rec.name.trim().to_ascii_lowercase();
        if name_lo.is_empty() || !seen.insert(name_lo.clone()) {
            continue;
        }
        let text_lo = rec.text.trim().to_ascii_lowercase();

        let match_rank: Option<u8> = if q.is_empty() {
            Some(0)
        } else if name_lo == q || text_lo == q {
            Some(0)
        } else if name_lo.starts_with(&q) {
            Some(1)
        } else if name_lo
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| !w.is_empty() && w.starts_with(&q))
        {
            Some(2)
        } else if name_lo.contains(&q) {
            Some(3)
        } else if text_lo.contains(&q) {
            Some(4)
        } else if tokens.len() > 1
            && tokens
                .iter()
                .all(|tok| name_lo.contains(tok) || text_lo.contains(tok))
        {
            Some(5)
        } else {
            None
        };

        if let Some(rank) = match_rank {
            ranked.push((rank, rec));
        }
    }

    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| {
                b.1.current_price
                    .partial_cmp(&a.1.current_price)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.1.name.cmp(&b.1.name))
    });
    ranked.truncate(8);

    ranked
        .into_iter()
        .map(|(_, rec)| {
            let base_type = extract_unique_base_type(&rec.name, &rec.text);
            let trade_url = build_trade2_url(
                effective_league,
                &rec.name,
                &base_type,
                "Unique",
                "",
            );
            TempleUniqueMatch {
                name: rec.name.clone(),
                base_type,
                ex: round_ex(rec.current_price),
                div: round3(rec.current_price / div_ex),
                trade_url,
                icon_url: rec.icon_url.clone(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log_parser::{is_endgame_map_area, is_town_zone};
    use crate::roi_tracker::{is_campaign_or_non_map_zone, SessionLedger};
    use serde_json::json;
    use std::path::PathBuf;

    fn mk_rec(name: &str, text: &str, ex: f64, cat: &str) -> PriceItemRecord {
        PriceItemRecord {
            name: name.to_string(),
            text: text.to_string(),
            current_price: ex,
            category_api_id: cat.to_string(),
            icon_url: format!("https://web.poecdn.com/{}.png", name.replace(' ', "_")),
            item_id: None,
            chaos_price: ex / 15.0,
            divine_price: ex / 300.0,
            sparkline_7d: Vec::new(),
            change_7d_pct: Some(4.5),
            volume: Some(42),
            source: "poe2scout".to_string(),
        }
    }

    fn insert_cache(cache: &mut PriceCache, rec: PriceItemRecord) {
        let nk = rec.name.to_ascii_lowercase();
        let tk = rec.text.to_ascii_lowercase();
        cache.by_name.insert(nk, rec.clone());
        cache.by_text.insert(tk, rec);
    }

    #[test]
    fn economy_snapshot_live_and_empty_cache_room_values_and_dynamic_solver_weights() {
        // 1. Offline / empty PriceCache produces clean fallbacks, zero NaNs, full catalog
        let empty_cache = PriceCache::default();
        let live = LiveState::default();
        let offline = build_temple_economy_snapshot(&empty_cache, &live, "Conquerors of Wraeclast");
        assert!(offline.ok);
        assert!(!offline.loaded);
        assert_eq!(offline.league, "Conquerors of Wraeclast");
        assert_eq!(offline.items.len(), 13);
        assert_eq!(offline.room_values.len(), 12);
        assert_eq!(offline.top_theses.len(), 4);
        assert_eq!(offline.biomes.len(), 6);
        assert_eq!(offline.limbs.len(), 12);
        assert_eq!(offline.limbs.iter().filter(|l| l.slot == "Arm").count(), 6);
        assert_eq!(offline.limbs.iter().filter(|l| l.slot == "Leg").count(), 6);
        assert_eq!(offline.atlas_notables.len(), 13);
        assert!(!offline.room_values["smithy"].destabilises_on_use);
        assert!(!offline.room_values["surgeon"].destabilises_on_use);
        assert!(offline.room_values["alchemy"].destabilises_on_use);
        assert_eq!(offline.room_values["alchemy"].anchor_item, "Core Destabiliser");
        assert_eq!(offline.room_values["thaumaturge"].anchor_item, "Crystallised Corruption");
        assert_eq!(offline.room_values["extraction"].tier_cap, 1);
        assert_eq!(offline.room_values["gems"].tier_cap, 1);
        assert_eq!(offline.room_values["augments"].tier_cap, 1);
        assert_eq!(offline.room_values["tablets"].tier_cap, 1);
        assert_eq!(offline.room_values["reward"].tier_cap, 1);
        assert!(offline.solver_weights.smithy >= 0.75 && offline.solver_weights.smithy <= 1.80);
        // Cheap 0.17 Div Ancient Infuser stays safely below the 16.0 Rush-detour threshold!
        assert!(offline.solver_weights.tablets < 16.0);
        assert!(offline.room_values["alchemy"]
            .bench_note
            .to_ascii_lowercase()
            .contains("t4 alchemy boss is safe"));
        for rv in offline.room_values.values() {
            assert!(rv.est_ex.is_finite() && rv.est_ex > 0.0);
            assert!(rv.est_div.is_finite() && rv.est_div > 0.0);
        }

        // 2. Live PriceCache with spiked Extraction Orb dynamically pushes extraction solver weight to #1!
        let mut live_cache = PriceCache::default();
        live_cache.loaded = true;
        live_cache.divine_price = 300.0;
        insert_cache(&mut live_cache, mk_rec("Orb of Extraction", "Orb of Extraction", 3000.0, "incursion"));
        insert_cache(&mut live_cache, mk_rec("Architect's Orb", "Architect's Orb", 450.0, "incursion"));
        insert_cache(&mut live_cache, mk_rec("Vaal Cultivation Orb", "Vaal Cultivation Orb", 360.0, "vaal"));
        insert_cache(&mut live_cache, mk_rec("Core Destabiliser", "Core Destabiliser", 300.0, "incursion"));
        insert_cache(&mut live_cache, mk_rec("Crystallised Corruption", "Crystallised Corruption", 270.0, "incursion"));
        insert_cache(&mut live_cache, mk_rec("Ancient Infuser", "Ancient Infuser", 60.0, "incursion"));
        insert_cache(&mut live_cache, mk_rec("Vaal Catalysing Infuser", "Vaal Catalysing Infuser", 510.0, "incursion"));
        insert_cache(&mut live_cache, mk_rec("Vaal Siphoner", "Vaal Siphoner", 330.0, "vaal"));
        insert_cache(&mut live_cache, mk_rec("Atziri's Communion", "Atziri's Communion", 1500.0, "lineagesupportgems"));
        insert_cache(&mut live_cache, mk_rec("Zerphi's Infamy", "Zerphi's Infamy", 900.0, "lineagesupportgems"));
        insert_cache(&mut live_cache, mk_rec("Soul Core of Azcapa", "Soul Core of Azcapa", 420.0, "soul_cores"));
        insert_cache(&mut live_cache, mk_rec("Soul Core of Jiquani", "Soul Core of Jiquani", 180.0, "soul_cores"));
        insert_cache(&mut live_cache, mk_rec("Guatelitzi's Thesis", "Guatelitzi's Thesis", 750.0, "incursion"));
        insert_cache(&mut live_cache, mk_rec("Jiquani's Thesis", "Jiquani's Thesis", 900.0, "incursion"));

        let snap = build_temple_economy_snapshot(&live_cache, &live, "Conquerors of Wraeclast");
        assert!(snap.loaded);
        assert!(snap.items["orb_of_extraction"].live);
        assert!((snap.items["orb_of_extraction"].div - 10.0).abs() < 0.01);
        assert!((snap.room_values["extraction"].est_div - 10.0).abs() < 0.01);
        assert_eq!(snap.solver_weights.extraction, 64.0);
        assert!(snap.solver_weights.extraction > snap.solver_weights.corruption);
        assert!(snap.solver_weights.extraction > snap.solver_weights.sacrifice);
        assert!(snap.solver_weights.extraction > snap.solver_weights.alchemy);
        assert!(snap.solver_weights.tablets < 16.0);
        assert!(snap.solver_weights.smithy >= 0.75 && snap.solver_weights.smithy <= 1.80);
        assert_eq!(snap.top_soul_cores.len(), 2);
        assert_eq!(snap.top_soul_cores[0].name, "Soul Core of Azcapa");
        assert_eq!(snap.top_lineage_gems.len(), 2);
        assert_eq!(snap.top_lineage_gems[0].name, "Atziri's Communion");
        assert_eq!(snap.top_theses[0].name, "Jiquani's Thesis");
        assert!(snap.top_theses[0].live);
        assert!(snap.items["orb_of_extraction"].trade_url.contains("securable"));
    }

    #[test]
    fn vaal_ruins_not_billed_and_atziris_temple_recognized_with_client_status() {
        // Vaal Ruins is Level 65 Temple Console Hub -> town/non-map, 0 Waystone cost!
        assert!(is_town_zone("Vaal Ruins"));
        assert!(!is_endgame_map_area("Vaal Ruins", "IncursionHubEndgame", Some(65)));
        assert!(!is_endgame_map_area("Vaal Ruins", "IncursionHub", Some(65)));
        assert!(is_campaign_or_non_map_zone("Vaal Ruins", "IncursionHubEndgame"));
        assert!(is_vaal_temple_hub("Vaal Ruins", "IncursionHubEndgame"));
        assert!(!is_vaal_temple_run("Vaal Ruins", "IncursionHubEndgame"));

        // Atziri's Temple / Lost Temple / IncursionTemple -> Vaal Temple run, 0 Waystone cost!
        assert!(!is_town_zone("Atziri's Temple"));
        assert!(is_vaal_temple_run("Atziri's Temple", "IncursionTemple"));
        assert!(is_vaal_temple_run("Lost Temple", "IncursionTempleEndgame"));
        assert!(!is_endgame_map_area("Atziri's Temple", "IncursionTemple", Some(80)));
        assert!(!is_endgame_map_area("Lost Temple", "IncursionTemple", Some(79)));

        let t0 = 1_700_000_000_000i64;
        let mut ledger = SessionLedger::new(t0);
        let hub_run = ledger.on_map_entered("Vaal Ruins", "IncursionHubEndgame", Some(65), "h1", 5.0, t0);
        assert!(!hub_run.is_endgame_map);
        assert_eq!(hub_run.cost_ex, 0.0);
        let temple_run = ledger.on_map_entered("Atziri's Temple", "IncursionTemple", Some(80), "h2", 5.0, t0 + 10_000);
        assert!(!temple_run.is_endgame_map);
        assert_eq!(temple_run.cost_ex, 0.0);

        // Client.txt status progression: Hub -> Active Temple -> Back in Hub -> Next Map
        let mut live = LiveState::default();
        live.location.zone = "Vaal Ruins".to_string();
        live.location.area_code = "IncursionHubEndgame".to_string();
        let st_hub = detect_client_temple_status(&live);
        assert!(st_hub.in_hub);
        assert!(!st_hub.in_temple);
        assert!(!st_hub.recently_finished_temple);

        live.location.zone = "Atziri's Temple".to_string();
        live.location.area_code = "IncursionTemple".to_string();
        live.location.last_combat_zone = "Atziri's Temple".to_string();
        live.location.last_combat_area_code = "IncursionTemple".to_string();
        live.recent_zones = vec!["Atziri's Temple".to_string(), "Vaal Ruins".to_string()];
        let st_in = detect_client_temple_status(&live);
        assert!(st_in.in_temple);
        assert!(!st_in.in_hub);
        assert!(!st_in.recently_finished_temple);

        live.location.zone = "Vaal Ruins".to_string();
        live.location.area_code = "IncursionHubEndgame".to_string();
        live.recent_zones = vec!["Vaal Ruins".to_string(), "Atziri's Temple".to_string()];
        let st_done = detect_client_temple_status(&live);
        assert!(st_done.in_hub);
        assert!(!st_done.in_temple);
        assert!(st_done.recently_finished_temple);

        live.location.zone = "Savannah".to_string();
        live.location.area_code = "MapSavannah".to_string();
        live.location.last_combat_zone = "Savannah".to_string();
        live.location.last_combat_area_code = "MapSavannah".to_string();
        let st_map = detect_client_temple_status(&live);
        assert!(!st_map.in_hub);
        assert!(!st_map.in_temple);
        assert!(!st_map.recently_finished_temple);
    }

    #[test]
    fn classify_exchange_category_handles_vaal_incursion_thesis_and_lineage_gems() {
        assert_eq!(
            classify_exchange_category(&mk_rec("Guatelitzi's Thesis", "Guatelitzi's Thesis", 600.0, "incursion")),
            Some("soul_cores")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Jiquani's Thesis", "Jiquani's Thesis", 500.0, "")),
            Some("soul_cores")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Soul Core of Azcapa", "Soul Core of Azcapa", 300.0, "vaal")),
            Some("soul_cores")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Core Destabiliser", "Core Destabiliser", 250.0, "incursion")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Core Destabiliser", "Core Destabiliser", 250.0, "")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Crystallised Corruption", "Crystallised Corruption", 220.0, "")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Orb of Extraction", "Orb of Extraction", 450.0, "")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Vaal Siphoner", "Vaal Siphoner", 310.0, "")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Orb of Sacrifice", "Orb of Sacrifice", 280.0, "")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Vaal Catalysing Infuser", "Vaal Catalysing Infuser", 320.0, "")),
            Some("currency")
        );
        assert_eq!(
            classify_exchange_category(&mk_rec("Atziri's Communion", "Atziri's Communion", 1200.0, "lineagesupportgems")),
            Some("lineage_gems")
        );
        // Synthesis unique must NOT false-positive as a Thesis!
        assert_eq!(
            classify_exchange_category(&mk_rec("Circle of Nostalgia Synthesis Ring", "Circle of Nostalgia", 400.0, "unique")),
            None
        );
    }

    #[test]
    fn atomic_temple_state_save_load_roundtrip_and_guards() {
        let root = std::env::temp_dir().join(format!(
            "omen_temple_state_test_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths {
            app_data_dir: root.clone(),
            resource_dir: PathBuf::new(),
            poe2_docs_dir: root.clone(),
            build_planner_dir: root.clone(),
            ini_path: root.join("ini"),
            overrides_path: root.join("overrides"),
            config_path: root.join("config.json"),
            state_path: root.join("state.json"),
        };

        assert!(load_temple_state(&paths).is_none());

        // Reject non-object JSON
        assert!(save_temple_state(&paths, json!([1, 2, 3])).is_err());

        // Reject oversized payload (> 512 KB)
        let huge = "x".repeat(MAX_TEMPLE_STATE_BYTES + 1024);
        assert!(save_temple_state(&paths, json!({ "blob": huge })).is_err());

        // Valid save + load round-trip
        let payload = json!({
            "version": 1,
            "biome": "forest",
            "grid": { "r0c0": { "room": "extraction", "tier": 4 } }
        });
        let saved = save_temple_state(&paths, payload.clone()).expect("atomic save");
        assert!(!saved.saved_at_utc.is_empty());
        assert!(temple_state_path(&paths).is_file());

        let loaded = load_temple_state(&paths).expect("reload saved state");
        assert_eq!(loaded.saved_at_utc, saved.saved_at_utc);
        assert_eq!(loaded.state, payload);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn lookup_temple_unique_ranks_by_match_quality_then_price_and_caps_at_8() {
        let mut cache = PriceCache::default();
        cache.loaded = true;
        cache.divine_price = 300.0;

        // Exchange currency should be excluded from unique results
        insert_cache(&mut cache, mk_rec("Atziri's Orb", "Atziri's Orb", 9999.0, "currency"));

        // Uniques with varying match qualities and prices
        insert_cache(&mut cache, mk_rec("Atziri's Acuity", "Atziri's Acuity Moulded Mitts", 900.0, "unique"));
        insert_cache(&mut cache, mk_rec("Atziri's Disfavour", "Atziri's Disfavour Vaal Axe", 1800.0, "unique"));
        insert_cache(&mut cache, mk_rec("Atziri's Step", "Atziri's Step Slink Boots", 60.0, "unique"));
        insert_cache(&mut cache, mk_rec("Mask of Atziri", "Mask of Atziri Gold Mask", 3000.0, "unique"));
        insert_cache(&mut cache, mk_rec("Headhunter", "Headhunter Heavy Belt", 9000.0, "unique"));
        for i in 0..10 {
            let nm = format!("Atziri's Relic {}", i);
            let tx = format!("{} Ring", nm);
            insert_cache(&mut cache, mk_rec(&nm, &tx, 100.0 + i as f64 * 10.0, "unique"));
        }

        let matches = lookup_temple_unique(&cache, "Atziri's", "Conquerors of Wraeclast");
        assert_eq!(matches.len(), 8);
        // Prefix matches ("Atziri's ...") rank BEFORE word/substring match ("Mask of Atziri"), sorted by price desc!
        assert_eq!(matches[0].name, "Atziri's Disfavour");
        assert_eq!(matches[0].base_type, "Vaal Axe");
        assert!((matches[0].div - 6.0).abs() < 0.01);
        assert!(matches[0].trade_url.contains("Atziri"));
        assert_eq!(matches[1].name, "Atziri's Acuity");
        assert_eq!(matches[1].base_type, "Moulded Mitts");

        // Exact match wins immediately
        let exact = lookup_temple_unique(&cache, "Atziri's Step", "Conquerors of Wraeclast");
        assert_eq!(exact[0].name, "Atziri's Step");
        assert_eq!(exact[0].base_type, "Slink Boots");
    }
}
