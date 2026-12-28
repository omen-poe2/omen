//! PoE 2 `1.0.1.1` 9-Category Crafting Method Engine, 27 Omens & Kalguuran Sagas,
//! Interactive Unveil Picker, and Deep Item Editor.

use super::{
    compute_local_stats, diff_items, find_tier_in_pool, format_num, is_non_homog_tag,
    CraftAffix, CraftDiffLine, CraftItemState, CraftLocalStats, CraftPendingUnveil,
    CraftPriceTable, CraftUnveilOption, FastRng,
};
use crate::pob_engine::{
    CraftBaseEntry, CraftStudioModGroup, CraftStudioModPool, CraftStudioModTier,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CraftMethodCatalogEntry {
    pub id: String,
    pub name: String,
    pub category: String,
    pub short_desc: String,
    pub currency_name: String,
    pub compatible_omens: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CraftOmenCatalogEntry {
    pub name: String,
    pub group: String,
    pub short_desc: String,
    pub applies_to: Vec<String>,
    pub is_saga: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftEmulateRequest {
    pub item: CraftItemState,
    pub action: String,
    #[serde(default)]
    pub omens: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
    #[serde(default)]
    pub bypass_limits: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftEmulateOutcome {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub item: CraftItemState,
    pub raw_text: String,
    pub raw_text_advanced: String,
    pub local_stats: CraftLocalStats,
    pub diff: Vec<CraftDiffLine>,
    pub consumed: Vec<String>,
    pub cost_ex: f64,
    pub cost_div: f64,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CraftEditRequest {
    pub item: CraftItemState,
    /// `"toggle_mod"`, `"set_values"`, `"toggle_flag"`, `"set_meta"`, `"set_rarity"`,
    /// `"set_socket_rune"`, `"clear_affixes"`, `"add_custom_implicit"`
    pub op: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affix_index: Option<usize>,
    #[serde(default)]
    pub values: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub str_val: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_val: Option<u32>,
    #[serde(default)]
    pub bypass_limits: bool,
}

/// Complete 9-category PoE 2 `1.0.1.1` method catalog for Craft Studio UI.
pub fn build_method_catalog() -> Vec<CraftMethodCatalogEntry> {
    vec![
        // 1. Currencies
        m("transmute", "Orb of Transmutation", "Currencies", "Upgrade Normal to Magic (1 mod)", "Orb of Transmutation", &["Aldur's Saga"]),
        m("greater_transmute", "Greater Transmutation", "Currencies", "Normal -> Magic (min iLvl 55)", "Greater Orb of Transmutation", &["Aldur's Saga"]),
        m("perfect_transmute", "Perfect Transmutation", "Currencies", "Normal -> Magic (min iLvl 70)", "Perfect Orb of Transmutation", &["Aldur's Saga"]),
        m("augment", "Orb of Augmentation", "Currencies", "Add 1 mod to Magic item", "Orb of Augmentation", &["Aldur's Saga"]),
        m("greater_augment", "Greater Augmentation", "Currencies", "Add Magic mod (min iLvl 55)", "Greater Orb of Augmentation", &["Aldur's Saga"]),
        m("perfect_augment", "Perfect Augmentation", "Currencies", "Add Magic mod (min iLvl 70)", "Perfect Orb of Augmentation", &["Aldur's Saga"]),
        m("regal", "Regal Orb", "Currencies", "Upgrade Magic to Rare (+1 mod)", "Regal Orb", &["Omen of Sinistral Coronation", "Omen of Dextral Coronation", "Omen of Homogenising Coronation"]),
        m("greater_regal", "Greater Regal Orb", "Currencies", "Magic -> Rare (min iLvl 35)", "Greater Regal Orb", &["Omen of Sinistral Coronation", "Omen of Dextral Coronation", "Omen of Homogenising Coronation"]),
        m("perfect_regal", "Perfect Regal Orb", "Currencies", "Magic -> Rare (min iLvl 50)", "Perfect Regal Orb", &["Omen of Sinistral Coronation", "Omen of Dextral Coronation", "Omen of Homogenising Coronation"]),
        m("alchemy", "Orb of Alchemy", "Currencies", "Upgrade Normal to Rare (4 mods)", "Orb of Alchemy", &["Omen of Sinistral Alchemy", "Omen of Dextral Alchemy", "Medved's Saga"]),
        m("exalt", "Exalted Orb", "Currencies", "Add 1 random modifier to Rare", "Exalted Orb", &["Omen of Sinistral Exaltation", "Omen of Dextral Exaltation", "Omen of Greater Exaltation", "Omen of Homogenising Exaltation", "Omen of Catalysing Exaltation", "Olroth's Saga"]),
        m("greater_exalt", "Greater Exalted Orb", "Currencies", "Add Rare mod (min iLvl 35)", "Greater Exalted Orb", &["Omen of Sinistral Exaltation", "Omen of Dextral Exaltation", "Omen of Greater Exaltation", "Omen of Homogenising Exaltation", "Omen of Catalysing Exaltation", "Olroth's Saga"]),
        m("perfect_exalt", "Perfect Exalted Orb", "Currencies", "Add Rare mod (min iLvl 50)", "Perfect Exalted Orb", &["Omen of Sinistral Exaltation", "Omen of Dextral Exaltation", "Omen of Greater Exaltation", "Omen of Homogenising Exaltation", "Omen of Catalysing Exaltation", "Olroth's Saga"]),
        m("chaos", "Chaos Orb", "Currencies", "Remove 1 random mod, add 1 random mod", "Chaos Orb", &["Omen of Whittling", "Omen of Sinistral Erasure", "Omen of Dextral Erasure", "Uhtred's Saga"]),
        m("greater_chaos", "Greater Chaos Orb", "Currencies", "Remove 1 mod, add 1 mod (min iLvl 35)", "Greater Chaos Orb", &["Omen of Whittling", "Omen of Sinistral Erasure", "Omen of Dextral Erasure", "Uhtred's Saga"]),
        m("perfect_chaos", "Perfect Chaos Orb", "Currencies", "Remove 1 mod, add 1 mod (min iLvl 50)", "Perfect Chaos Orb", &["Omen of Whittling", "Omen of Sinistral Erasure", "Omen of Dextral Erasure", "Uhtred's Saga"]),
        m("annul", "Orb of Annulment", "Currencies", "Remove 1 random modifier", "Orb of Annulment", &["Omen of Sinistral Annulment", "Omen of Dextral Annulment", "Omen of Greater Annulment", "Omen of Light"]),
        m("divine", "Divine Orb", "Currencies", "Reroll numeric values of modifiers", "Divine Orb", &["Omen of the Blessed", "Omen of Sanctification", "Vorana's Saga"]),
        m("fracture", "Fracturing Orb", "Currencies", "Lock 1 random mod on 4+ mod Rare", "Fracturing Orb", &[]),
        m("vaal", "Vaal Orb", "Currencies", "Corrupt unpredictably (implicit / socket / reroll / nothing)", "Vaal Orb", &["Omen of Corruption"]),
        m("artificer", "Artificer's Orb", "Currencies", "Add 1 Rune/Soul Core socket up to limit", "Artificer's Orb", &[]),
        m("quality_max", "Max Quality (+20%)", "Currencies", "Apply Blacksmith/Armourer/Arcanist quality to 20%", "Blacksmith's Whetstone", &[]),

        // 2. Essences (selected via param = essenceName in UI)
        m("essence", "Apply Essence", "Essences", "Magic->Rare (Lesser..Greater) or Rare mod swap (Perfect/Corrupted)", "Essence", &["Omen of Sinistral Crystallisation", "Omen of Dextral Crystallisation"]),

        // 3. Desecrate
        m("gnawed_bone", "Gnawed Bone (<=64)", "Desecrate", "Add 1-of-3 Desecrated mod (max iLvl 64)", "Gnawed Jawbone", &["Omen of Sinistral Necromancy", "Omen of Dextral Necromancy", "Omen of Abyssal Echoes", "Omen of Putrefaction", "Omen of the Liege", "Omen of the Sovereign", "Omen of the Blackblooded"]),
        m("preserved_bone", "Preserved Bone", "Desecrate", "Add 1-of-3 Desecrated mod (full iLvl)", "Preserved Jawbone", &["Omen of Sinistral Necromancy", "Omen of Dextral Necromancy", "Omen of Abyssal Echoes", "Omen of Putrefaction", "Omen of the Liege", "Omen of the Sovereign", "Omen of the Blackblooded"]),
        m("ancient_bone", "Ancient Bone (40+)", "Desecrate", "Add 1-of-3 Desecrated mod (min iLvl 40)", "Ancient Jawbone", &["Omen of Sinistral Necromancy", "Omen of Dextral Necromancy", "Omen of Abyssal Echoes", "Omen of Putrefaction", "Omen of the Liege", "Omen of the Sovereign", "Omen of the Blackblooded"]),

        // 4. Socketables
        m("socket_augment", "Socket Rune / Soul Core", "Socketables", "Insert chosen Rune, Idol, or Soul Core into an open socket", "Rune", &[]),

        // 5. Temple
        m("architect_orb", "Architect's Orb", "Temple", "Double-corrupt item (extra implicit, socket, or Vaal reroll)", "Architect's Orb", &["Omen of Corruption"]),
        m("sanctify", "Omen of Sanctification", "Temple", "Sanctify rolls (0.80x - 1.22x) and permanently lock item", "Omen of Sanctification", &[]),
        m("vaal_cultivation", "Vaal Cultivation Orb", "Temple", "Mutate corrupted item implicit or socket", "Vaal Cultivation Orb", &[]),
        m("orb_of_sacrifice", "Orb of Sacrifice", "Temple", "Transfer/reroll corrupted mod via Atziri altar", "Orb of Sacrifice", &[]),

        // 6. Fluxes (Expedition Arcane Fluxes)
        m("blazing_flux", "Blazing Flux (Fire)", "Fluxes", "Reforge/add mod heavily weighted toward Fire (5x)", "Blazing Flux", &[]),
        m("chilling_flux", "Chilling Flux (Cold)", "Fluxes", "Reforge/add mod heavily weighted toward Cold (5x)", "Chilling Flux", &[]),
        m("crackling_flux", "Crackling Flux (Light)", "Fluxes", "Reforge/add mod heavily weighted toward Lightning (5x)", "Crackling Flux", &[]),
        m("void_flux", "Void Flux (Chaos)", "Fluxes", "Reforge/add mod heavily weighted toward Chaos (5x)", "Void Flux", &[]),

        // 7. Marking (Conquerors of Wraeclast 1.0)
        m("forgemark_gold", "Gold Forgemark", "Marking", "Mark Rare for Varric's Reforge fractured swap", "Gold Forgemark", &[]),
        m("varric_reforge", "Varric's Reforge", "Marking", "Swap/fracture Forgemarked item (leaves mark if no mod added)", "Gold Forgemark", &[]),
        m("sanguar_oil", "Sanguar Oil (+1 Tier)", "Marking", "Upgrade 1 random explicit mod by +1 tier (toward T1)", "Sanguar Oil", &[]),
        m("bloodvial_eldra", "Bloodvial of Eldra", "Marking", "Add Ezomyte Bloodmarked Suffix (fractured)", "Bloodvial of Eldra", &[]),
        m("bloodvial_komaki", "Bloodvial of Komaki", "Marking", "Add Karui Bloodmarked Suffix (fractured)", "Bloodvial of Komaki", &[]),
        m("bloodvial_rithva", "Bloodvial of Rithva", "Marking", "Add Maraketh Bloodmarked Suffix (fractured)", "Bloodvial of Rithva", &[]),
        m("bloodvial_sevira", "Bloodvial of Sevira", "Marking", "Add Vampire Bloodmarked Suffix (fractured)", "Bloodvial of Sevira", &[]),

        // 8. Generate
        m("generate_normal", "Reset Normal Base", "Generate", "Fresh Normal base (clears affixes & locks)", "Reset", &[]),
        m("generate_magic", "Roll Random Magic", "Generate", "Generate fresh 1-2 mod Magic item", "Orb of Transmutation", &[]),
        m("generate_rare", "Roll Random Rare", "Generate", "Generate fresh 4-6 mod Rare item", "Orb of Alchemy", &[]),

        // 9. Misc
        m("catalyst", "Apply Catalyst (+20%)", "Misc", "Apply Jewellery Catalyst quality (50% on Breach Ring)", "Adaptive Catalyst", &[]),
        m("hinekora_lock", "Hinekora's Lock", "Misc", "Preview next currency roll deterministically before committing", "Hinekora's Lock", &[]),
    ]
}

fn m(
    id: &str,
    name: &str,
    category: &str,
    short_desc: &str,
    currency_name: &str,
    compatible_omens: &[&str],
) -> CraftMethodCatalogEntry {
    CraftMethodCatalogEntry {
        id: id.to_string(),
        name: name.to_string(),
        category: category.to_string(),
        short_desc: short_desc.to_string(),
        currency_name: currency_name.to_string(),
        compatible_omens: compatible_omens.iter().map(|s| s.to_string()).collect(),
    }
}

/// Complete 27-item PoE 2 `1.0.1.1` Omen & Kalguuran Saga roster.
pub fn build_omen_catalog() -> Vec<CraftOmenCatalogEntry> {
    vec![
        o("Omen of Sinistral Exaltation", "Exalt", "Next Exalted Orb adds only a Prefix", &["exalt", "greater_exalt", "perfect_exalt"], false),
        o("Omen of Dextral Exaltation", "Exalt", "Next Exalted Orb adds only a Suffix", &["exalt", "greater_exalt", "perfect_exalt"], false),
        o("Omen of Greater Exaltation", "Exalt", "Next Exalted Orb adds 2 modifiers", &["exalt", "greater_exalt", "perfect_exalt"], false),
        o("Omen of Homogenising Exaltation", "Exalt", "Next Exalted Orb matches an existing mod tag", &["exalt", "greater_exalt", "perfect_exalt"], false),
        o("Omen of Catalysing Exaltation", "Exalt", "Consumes Catalyst quality to massively boost matching tags", &["exalt", "greater_exalt", "perfect_exalt"], false),
        o("Omen of Sinistral Annulment", "Annul", "Next Orb of Annulment removes only a Prefix", &["annul"], false),
        o("Omen of Dextral Annulment", "Annul", "Next Orb of Annulment removes only a Suffix", &["annul"], false),
        o("Omen of Greater Annulment", "Annul", "Next Orb of Annulment removes 2 modifiers", &["annul"], false),
        o("Omen of Light", "Annul", "Next Orb of Annulment removes ONLY a Desecrated modifier", &["annul"], false),
        o("Omen of Whittling", "Chaos", "Next Chaos Orb removes the lowest-iLvl modifier", &["chaos", "greater_chaos", "perfect_chaos"], false),
        o("Omen of Sinistral Erasure", "Chaos", "Next Chaos Orb removes only a Prefix", &["chaos", "greater_chaos", "perfect_chaos"], false),
        o("Omen of Dextral Erasure", "Chaos", "Next Chaos Orb removes only a Suffix", &["chaos", "greater_chaos", "perfect_chaos"], false),
        o("Omen of Sinistral Coronation", "Regal", "Next Regal Orb adds only a Prefix", &["regal", "greater_regal", "perfect_regal"], false),
        o("Omen of Dextral Coronation", "Regal", "Next Regal Orb adds only a Suffix", &["regal", "greater_regal", "perfect_regal"], false),
        o("Omen of Homogenising Coronation", "Regal", "Next Regal Orb matches an existing mod tag", &["regal", "greater_regal", "perfect_regal"], false),
        o("Omen of Sinistral Alchemy", "Alchemy", "Next Orb of Alchemy guarantees maximum Prefixes", &["alchemy"], false),
        o("Omen of Dextral Alchemy", "Alchemy", "Next Orb of Alchemy guarantees maximum Suffixes", &["alchemy"], false),
        o("Omen of Sinistral Crystallisation", "Essence", "Perfect/Corrupted Essence removes only a Prefix", &["essence"], false),
        o("Omen of Dextral Crystallisation", "Essence", "Perfect/Corrupted Essence removes only a Suffix", &["essence"], false),
        o("Omen of Sinistral Necromancy", "Desecrate", "Next Bone Desecration adds only a Prefix", &["gnawed_bone", "preserved_bone", "ancient_bone"], false),
        o("Omen of Dextral Necromancy", "Desecrate", "Next Bone Desecration adds only a Suffix", &["gnawed_bone", "preserved_bone", "ancient_bone"], false),
        o("Omen of Abyssal Echoes", "Desecrate", "Allows rerolling Desecration Unveil choices once (1-of-6)", &["gnawed_bone", "preserved_bone", "ancient_bone"], false),
        o("Omen of Putrefaction", "Desecrate", "Desecration converts all normal affixes into Desecrated mods", &["gnawed_bone", "preserved_bone", "ancient_bone"], false),
        o("Omen of the Liege", "Desecrate", "Forces Amanamu Desecrated pool (Weapons & Jewellery only)", &["gnawed_bone", "preserved_bone", "ancient_bone"], false),
        o("Omen of the Sovereign", "Desecrate", "Forces Ulaman Desecrated pool (Weapons & Jewellery only)", &["gnawed_bone", "preserved_bone", "ancient_bone"], false),
        o("Omen of the Blackblooded", "Desecrate", "Forces Kurgal Desecrated pool (Weapons & Jewellery only)", &["gnawed_bone", "preserved_bone", "ancient_bone"], false),
        o("Omen of the Blessed", "Divine", "Next Divine Orb rerolls Implicit values instead of Explicits", &["divine"], false),
        o("Omen of Sanctification", "Divine", "Next Divine Orb Sanctifies rolls (0.80x-1.22x) and locks item", &["divine"], false),
        o("Omen of Corruption", "Vaal", "Removes 'no change' outcome from Vaal / Architect's Orb", &["vaal", "architect_orb"], false),
        // 5 Kalguuran Sagas (PoE 2 1.0.1.1)
        o("Aldur's Saga", "Saga", "Kalguuran Saga: Lucky tier roll on next Transmute/Augment", &["transmute", "greater_transmute", "perfect_transmute", "augment", "greater_augment", "perfect_augment"], true),
        o("Medved's Saga", "Saga", "Kalguuran Saga: Lucky tier floor on next Alchemy", &["alchemy"], true),
        o("Olroth's Saga", "Saga", "Kalguuran Saga: Rolls Exalt twice and keeps higher tier", &["exalt", "greater_exalt", "perfect_exalt"], true),
        o("Uhtred's Saga", "Saga", "Kalguuran Saga: Rolls Chaos addition twice and keeps higher tier", &["chaos", "greater_chaos", "perfect_chaos"], true),
        o("Vorana's Saga", "Saga", "Kalguuran Saga: Lucky Divine roll (rolls values twice, keeps higher)", &["divine"], true),
    ]
}

fn o(name: &str, group: &str, short_desc: &str, applies_to: &[&str], is_saga: bool) -> CraftOmenCatalogEntry {
    CraftOmenCatalogEntry {
        name: name.to_string(),
        group: group.to_string(),
        short_desc: short_desc.to_string(),
        applies_to: applies_to.iter().map(|s| s.to_string()).collect(),
        is_saga,
    }
}

fn has_omen(omens: &[String], name: &str) -> bool {
    omens.iter().any(|o| o.eq_ignore_ascii_case(name))
}

fn is_weapon_or_jewellery(item_type: &str) -> bool {
    matches!(
        item_type,
        "Ring"
            | "Amulet"
            | "Belt"
            | "Crossbow"
            | "Bow"
            | "Wand"
            | "Staff"
            | "Quarterstaff"
            | "Sceptre"
            | "One Hand Sword"
            | "Two Hand Sword"
            | "One Hand Axe"
            | "Two Hand Axe"
            | "One Hand Mace"
            | "Two Hand Mace"
            | "Dagger"
            | "Claw"
            | "Spear"
            | "Flail"
            | "Talisman"
            | "Trap"
    )
}

pub fn catalyst_matches_tags(cat_type: &str, mod_tags: &[String]) -> bool {
    let lo = cat_type.to_lowercase();
    for mt in mod_tags {
        let t = mt.as_str();
        let hit = match lo.as_str() {
            "attack" | "reaver" => t == "attack",
            "attribute" | "adaptive" => t == "attribute",
            "caster" | "sibilant" => matches!(t, "caster" | "caster_damage" | "caster_speed" | "caster_critical"),
            "chaos" | "chayula" => matches!(t, "chaos" | "chaos_damage" | "chaos_resistance"),
            "cold" | "tul" => matches!(t, "cold" | "cold_damage" | "cold_resistance"),
            "defence" | "defences" | "carapace" => matches!(t, "defences" | "armour" | "evasion" | "energy_shield"),
            "elemental" | "prismatic" => matches!(t, "elemental" | "elemental_damage" | "elemental_resistance" | "fire" | "cold" | "lightning"),
            "fire" | "xoph" => matches!(t, "fire" | "fire_damage" | "fire_resistance"),
            "life" | "flesh" => t == "life",
            "lightning" | "esh" => matches!(t, "lightning" | "lightning_damage" | "lightning_resistance"),
            "mana" | "neural" => t == "mana",
            "minion" => matches!(t, "minion" | "minion_damage" | "minion_speed" | "minion_resistance"),
            "physical" | "uul-netol" => matches!(t, "physical" | "physical_damage"),
            "resistance" => matches!(t, "resistance" | "elemental_resistance" | "chaos_resistance"),
            "speed" | "skittering" => matches!(t, "speed" | "caster_speed" | "minion_speed"),
            _ => t == lo,
        };
        if hit {
            return true;
        }
    }
    false
}

/// Filters eligible tiers from `pool` for adding 1 mod to `item`.
pub fn collect_eligible_draw_tiers<'a>(
    item: &CraftItemState,
    pool: &'a CraftStudioModPool,
    pool_filter: &str,
    min_level: u32,
    max_level: u32,
    force_kind: Option<&str>,
    homog_only: bool,
    lord_tag_filter: Option<&str>,
    bloodvial_filter: Option<&str>,
    catalyst_boost: Option<(&str, u32)>,
    flux_tag: Option<&str>,
) -> Vec<(&'a CraftStudioModGroup, &'a CraftStudioModTier, f64)> {
    let occupied = item.occupied_groups();
    let lockouts = item.lockout_tags();
    let homog_tags = item.existing_homog_tags();
    let open_p = item.open_prefixes();
    let open_s = item.open_suffixes();

    let mut out = Vec::new();
    for grp in &pool.groups {
        let pool_ok = match pool_filter {
            "normal" => grp.pool == "normal",
            "desecrate_all" => grp.pool == "normal" || grp.pool == "desecrated",
            "desecrated_only" => grp.pool == "desecrated",
            "bloodmarked" => grp.pool == "bloodmarked",
            "corrupted" => grp.pool == "corrupted",
            _ => grp.pool == pool_filter,
        };
        if !pool_ok {
            continue;
        }
        if pool_filter != "corrupted" {
            if let Some(fk) = force_kind {
                if !grp.kind.eq_ignore_ascii_case(fk) {
                    continue;
                }
            }
            if grp.kind.eq_ignore_ascii_case("Prefix") && open_p == 0 {
                continue;
            }
            if grp.kind.eq_ignore_ascii_case("Suffix") && open_s == 0 {
                continue;
            }
            if occupied.contains(&grp.group) {
                continue;
            }
        }
        if let Some(lt) = lord_tag_filter {
            if grp.lord_tag.as_deref() != Some(lt) {
                continue;
            }
        }
        if let Some(bv) = bloodvial_filter {
            if grp.bloodvial.as_deref() != Some(bv) {
                continue;
            }
        }
        if homog_only && !homog_tags.is_empty() {
            let matches = grp
                .mod_tags
                .iter()
                .any(|mt| !is_non_homog_tag(mt) && homog_tags.contains(mt));
            if !matches {
                continue;
            }
        }

        // Check caster lockout tags (`no_fire_spell_mods` etc.)
        if !lockouts.is_empty() {
            let blocked = grp.mod_tags.iter().any(|mt| {
                (mt == "fire" && lockouts.contains("no_fire_spell_mods"))
                    || (mt == "cold" && lockouts.contains("no_cold_spell_mods"))
                    || (mt == "lightning" && lockouts.contains("no_lightning_spell_mods"))
                    || (mt == "chaos" && lockouts.contains("no_chaos_spell_mods"))
                    || (mt == "physical" && lockouts.contains("no_physical_spell_mods"))
            });
            if blocked && grp.mod_tags.iter().any(|t| t == "caster" || t == "gem") {
                continue;
            }
        }

        for tier in &grp.tiers {
            if tier.level < min_level || tier.level > max_level || tier.level > item.item_level {
                continue;
            }
            let mut w = tier.weight.max(0.0);
            if w <= 0.0 {
                continue;
            }
            if let Some((cat_type, cat_q)) = catalyst_boost {
                if cat_q > 0 && catalyst_matches_tags(cat_type, &tier.mod_tags) {
                    let mult = 1.0 + 9.0 * ((cat_q as f64) / 20.0).min(2.5);
                    w *= mult;
                }
            }
            if let Some(ft) = flux_tag {
                if tier.mod_tags.iter().any(|mt| mt == ft) {
                    w *= 5.0;
                }
            }
            out.push((grp, tier, w));
        }
    }
    out
}

fn roll_affix_from_tier(
    grp: &CraftStudioModGroup,
    tier: &CraftStudioModTier,
    rng: &mut FastRng,
    lucky_roll: bool,
) -> CraftAffix {
    let mut vals = Vec::with_capacity(tier.ranges.len());
    for r in &tier.ranges {
        let mut v = rng.roll_range(r.lo, r.hi);
        if lucky_roll {
            let v2 = rng.roll_range(r.lo, r.hi);
            if v2 > v {
                v = v2;
            }
        }
        vals.push(v);
    }
    let mut af = CraftAffix::from_tier(tier, &grp.kind, &grp.pool, vals);
    af.group = grp.group.clone();
    af
}

fn pick_one_tier<'a>(
    cands: &[(&'a CraftStudioModGroup, &'a CraftStudioModTier, f64)],
    rng: &mut FastRng,
    lucky_tier: bool,
) -> Option<(&'a CraftStudioModGroup, &'a CraftStudioModTier)> {
    let i1 = rng.weighted_index(cands, |c| c.2)?;
    let pick1 = (cands[i1].0, cands[i1].1);
    if lucky_tier && cands.len() > 1 {
        if let Some(i2) = rng.weighted_index(cands, |c| c.2) {
            let pick2 = (cands[i2].0, cands[i2].1);
            if pick2.1.level > pick1.1.level {
                return Some(pick2);
            }
        }
    }
    Some(pick1)
}

fn pool_rare_caps(pool: &CraftStudioModPool) -> (u32, u32) {
    if pool.max_prefixes == 0 && pool.max_suffixes == 0 {
        (3, 3)
    } else {
        (pool.max_prefixes, pool.max_suffixes)
    }
}

/// Core stateful PoE 2 `1.0.1.1` currency/omen transition kernel.
/// Used identically by both the interactive Workbench Emulator and the 50,000-trial Rust Simulator!
pub fn apply_craft_action(
    before: &CraftItemState,
    action: &str,
    omens: &[String],
    param: Option<&str>,
    bypass_limits: bool,
    base: Option<&CraftBaseEntry>,
    pool: &CraftStudioModPool,
    prices: &CraftPriceTable,
    rng: &mut FastRng,
) -> CraftEmulateOutcome {
    let mut item = before.clone();
    item.locked_preview = None;
    let act = action.trim().to_lowercase();

    // Generate / Reset actions work even on corrupted/locked items
    if act == "generate_normal" || act == "scour_reset" {
        if let Some(b) = base {
            let (mp, ms) = pool_rare_caps(pool);
            item = CraftItemState::from_base(b, item.item_level, mp, ms);
        } else {
            item.rarity = "NORMAL".to_string();
            item.affixes.clear();
            item.corrupted = false;
            item.double_corrupted = false;
            item.sanctified = false;
            item.mirrored = false;
            item.desecrated = false;
            item.pending_unveil = None;
            item.reforged_once = false;
            item.forgemark_tier = None;
        }
        return finalize_outcome(before, item, base, Vec::new(), prices, "Reset to Normal base".to_string());
    }

    if act == "generate_magic" {
        if let Some(b) = base {
            let (mp, ms) = pool_rare_caps(pool);
            item = CraftItemState::from_base(b, item.item_level, mp, ms);
        } else {
            item.affixes.clear();
            item.corrupted = false;
            item.sanctified = false;
            item.mirrored = false;
        }
        item.rarity = "MAGIC".to_string();
        let target_n = if rng.next_f64() < 0.65 { 2 } else { 1 };
        for _ in 0..target_n {
            let cands = collect_eligible_draw_tiers(&item, pool, "normal", 1, 100, None, false, None, None, None, None);
            if let Some((g, t)) = pick_one_tier(&cands, rng, false) {
                item.affixes.push(roll_affix_from_tier(g, t, rng, false));
            }
        }
        let consumed = vec!["Orb of Transmutation".to_string()];
        return finalize_outcome(before, item, base, consumed, prices, "Generated random Magic item".to_string());
    }

    if act == "generate_rare" {
        if let Some(b) = base {
            let (mp, ms) = pool_rare_caps(pool);
            item = CraftItemState::from_base(b, item.item_level, mp, ms);
        } else {
            item.affixes.clear();
            item.corrupted = false;
            item.sanctified = false;
            item.mirrored = false;
        }
        item.rarity = "RARE".to_string();
        item.name = random_rare_name(rng);
        let r = rng.next_f64();
        let target_n = if r < 0.65 { 4 } else if r < 0.90 { 5 } else { 6 };
        for _ in 0..target_n {
            let cands = collect_eligible_draw_tiers(&item, pool, "normal", 1, 100, None, false, None, None, None, None);
            if let Some((g, t)) = pick_one_tier(&cands, rng, false) {
                item.affixes.push(roll_affix_from_tier(g, t, rng, false));
            }
        }
        let consumed = vec!["Orb of Alchemy".to_string()];
        let n_mods = item.affixes.len();
        return finalize_outcome(before, item, base, consumed, prices, format!("Generated random Rare ({} mods)", n_mods));
    }

    // Lock guard (unless bypass_limits or specific corrupted Temple finisher)
    let allowed_while_corrupted = matches!(act.as_str(), "vaal_cultivation" | "orb_of_sacrifice" | "socket_augment");
    if item.is_locked() && !bypass_limits && !allowed_while_corrupted {
        return err_outcome(before, base, "Item is locked (Corrupted / Sanctified / Mirrored). Enable Bypass Limits or Reset Base.");
    }

    let mut consumed: Vec<String> = Vec::new();
    let rarity = item.rarity.to_uppercase();

    match act.as_str() {
        "transmute" | "greater_transmute" | "perfect_transmute" => {
            if rarity != "NORMAL" && !bypass_limits {
                return err_outcome(before, base, "Transmutation requires a Normal item.");
            }
            let (min_l, orb_name) = match act.as_str() {
                "greater_transmute" => (55, "Greater Orb of Transmutation"),
                "perfect_transmute" => (70, "Perfect Orb of Transmutation"),
                _ => (1, "Orb of Transmutation"),
            };
            let lucky = has_omen(omens, "Aldur's Saga");
            item.rarity = "MAGIC".to_string();
            let cands = collect_eligible_draw_tiers(&item, pool, "normal", min_l, 100, None, false, None, None, None, None);
            let Some((g, t)) = pick_one_tier(&cands, rng, lucky) else {
                return err_outcome(before, base, "No eligible modifiers for this iLvl / base.");
            };
            item.affixes.push(roll_affix_from_tier(g, t, rng, false));
            consumed.push(orb_name.to_string());
            if lucky { consumed.push("Aldur's Saga".to_string()); }
            finalize_outcome(before, item, base, consumed, prices, format!("Applied {}", orb_name))
        }

        "augment" | "greater_augment" | "perfect_augment" => {
            if rarity != "MAGIC" && !bypass_limits {
                return err_outcome(before, base, "Augmentation requires a Magic item.");
            }
            if item.open_prefixes() + item.open_suffixes() == 0 {
                return err_outcome(before, base, "Magic item already has full affixes (1P / 1S).");
            }
            let (min_l, orb_name) = match act.as_str() {
                "greater_augment" => (55, "Greater Orb of Augmentation"),
                "perfect_augment" => (70, "Perfect Orb of Augmentation"),
                _ => (1, "Orb of Augmentation"),
            };
            let lucky = has_omen(omens, "Aldur's Saga");
            let cands = collect_eligible_draw_tiers(&item, pool, "normal", min_l, 100, None, false, None, None, None, None);
            let Some((g, t)) = pick_one_tier(&cands, rng, lucky) else {
                return err_outcome(before, base, "No eligible modifier for Augmentation.");
            };
            item.affixes.push(roll_affix_from_tier(g, t, rng, false));
            consumed.push(orb_name.to_string());
            if lucky { consumed.push("Aldur's Saga".to_string()); }
            finalize_outcome(before, item, base, consumed, prices, format!("Applied {}", orb_name))
        }

        "regal" | "greater_regal" | "perfect_regal" => {
            if rarity != "MAGIC" && !bypass_limits {
                return err_outcome(before, base, "Regal Orb requires a Magic item.");
            }
            let (min_l, orb_name) = match act.as_str() {
                "greater_regal" => (35, "Greater Regal Orb"),
                "perfect_regal" => (50, "Perfect Regal Orb"),
                _ => (1, "Regal Orb"),
            };
            item.rarity = "RARE".to_string();
            if item.name.is_empty() || item.name == item.base_name {
                item.name = random_rare_name(rng);
            }
            let force_kind = if has_omen(omens, "Omen of Sinistral Coronation") {
                consumed.push("Omen of Sinistral Coronation".to_string());
                Some("Prefix")
            } else if has_omen(omens, "Omen of Dextral Coronation") {
                consumed.push("Omen of Dextral Coronation".to_string());
                Some("Suffix")
            } else {
                None
            };
            let homog = has_omen(omens, "Omen of Homogenising Coronation");
            if homog {
                consumed.push("Omen of Homogenising Coronation".to_string());
            }
            let cands = collect_eligible_draw_tiers(&item, pool, "normal", min_l, 100, force_kind, homog, None, None, None, None);
            let Some((g, t)) = pick_one_tier(&cands, rng, false) else {
                return err_outcome(before, base, "No eligible modifier for Regal Orb with active Omens.");
            };
            item.affixes.push(roll_affix_from_tier(g, t, rng, false));
            consumed.push(orb_name.to_string());
            finalize_outcome(before, item, base, consumed, prices, format!("Upgraded to Rare with {}", orb_name))
        }

        "alchemy" => {
            if rarity != "NORMAL" && !bypass_limits {
                return err_outcome(before, base, "Orb of Alchemy requires a Normal item.");
            }
            item.rarity = "RARE".to_string();
            item.name = random_rare_name(rng);
            let sinistral = has_omen(omens, "Omen of Sinistral Alchemy");
            let dextral = has_omen(omens, "Omen of Dextral Alchemy");
            let lucky = has_omen(omens, "Medved's Saga");
            if sinistral {
                consumed.push("Omen of Sinistral Alchemy".to_string());
            } else if dextral {
                consumed.push("Omen of Dextral Alchemy".to_string());
            }
            if lucky { consumed.push("Medved's Saga".to_string()); }
            let mut added = 0;
            if sinistral {
                for _ in 0..item.max_prefixes {
                    let cands = collect_eligible_draw_tiers(&item, pool, "normal", 1, 100, Some("Prefix"), false, None, None, None, None);
                    if let Some((g, t)) = pick_one_tier(&cands, rng, lucky) {
                        item.affixes.push(roll_affix_from_tier(g, t, rng, false));
                        added += 1;
                    }
                }
            } else if dextral {
                for _ in 0..item.max_suffixes {
                    let cands = collect_eligible_draw_tiers(&item, pool, "normal", 1, 100, Some("Suffix"), false, None, None, None, None);
                    if let Some((g, t)) = pick_one_tier(&cands, rng, lucky) {
                        item.affixes.push(roll_affix_from_tier(g, t, rng, false));
                        added += 1;
                    }
                }
            }
            while added < 4 {
                let cands = collect_eligible_draw_tiers(&item, pool, "normal", 1, 100, None, false, None, None, None, None);
                let Some((g, t)) = pick_one_tier(&cands, rng, lucky) else { break };
                item.affixes.push(roll_affix_from_tier(g, t, rng, false));
                added += 1;
            }
            consumed.push("Orb of Alchemy".to_string());
            let n_mods = item.affixes.len();
            finalize_outcome(before, item, base, consumed, prices, format!("Applied Orb of Alchemy ({} mods)", n_mods))
        }

        "exalt" | "greater_exalt" | "perfect_exalt" => {
            if rarity != "RARE" && !bypass_limits {
                return err_outcome(before, base, "Exalted Orb requires a Rare item.");
            }
            if item.open_prefixes() + item.open_suffixes() == 0 {
                return err_outcome(before, base, "No open Prefix or Suffix slots left to Exalt.");
            }
            let (min_l, orb_name) = match act.as_str() {
                "greater_exalt" => (35, "Greater Exalted Orb"),
                "perfect_exalt" => (50, "Perfect Exalted Orb"),
                _ => (1, "Exalted Orb"),
            };
            let force_kind = if has_omen(omens, "Omen of Sinistral Exaltation") {
                if item.open_prefixes() == 0 {
                    return err_outcome(before, base, "Sinistral Exaltation requires an open Prefix.");
                }
                consumed.push("Omen of Sinistral Exaltation".to_string());
                Some("Prefix")
            } else if has_omen(omens, "Omen of Dextral Exaltation") {
                if item.open_suffixes() == 0 {
                    return err_outcome(before, base, "Dextral Exaltation requires an open Suffix.");
                }
                consumed.push("Omen of Dextral Exaltation".to_string());
                Some("Suffix")
            } else {
                None
            };
            let homog = has_omen(omens, "Omen of Homogenising Exaltation");
            if homog { consumed.push("Omen of Homogenising Exaltation".to_string()); }
            let greater_omen = has_omen(omens, "Omen of Greater Exaltation");
            if greater_omen { consumed.push("Omen of Greater Exaltation".to_string()); }
            let lucky = has_omen(omens, "Olroth's Saga");
            if lucky { consumed.push("Olroth's Saga".to_string()); }

            let use_cat = has_omen(omens, "Omen of Catalysing Exaltation");
            let cat_boost = if use_cat {
                let Some(ref ct) = item.catalyst_type else {
                    return err_outcome(before, base, "Catalysing Exaltation requires Catalyst Quality on the item.");
                };
                if item.catalyst_quality == 0 {
                    return err_outcome(before, base, "Catalysing Exaltation requires >0% Catalyst Quality.");
                }
                consumed.push("Omen of Catalysing Exaltation".to_string());
                Some((ct.clone(), item.catalyst_quality))
            } else {
                None
            };

            let draws = if greater_omen { 2 } else { 1 };
            let mut added = 0;
            for _ in 0..draws {
                if item.open_prefixes() + item.open_suffixes() == 0 {
                    break;
                }
                let cb_ref = cat_boost.as_ref().map(|(s, q)| (s.as_str(), *q));
                let cands = collect_eligible_draw_tiers(&item, pool, "normal", min_l, 100, force_kind, homog, None, None, cb_ref, None);
                let Some((g, t)) = pick_one_tier(&cands, rng, lucky) else { break };
                item.affixes.push(roll_affix_from_tier(g, t, rng, false));
                added += 1;
            }
            if added == 0 {
                return err_outcome(before, base, "No eligible modifiers match the active Exalt/Omen filters.");
            }
            if use_cat {
                item.catalyst_quality = 0;
                item.catalyst_type = None;
            }
            consumed.push(orb_name.to_string());
            finalize_outcome(before, item, base, consumed, prices, format!("Applied {} (+{} mod{})", orb_name, added, if added > 1 { "s" } else { "" }))
        }

        "chaos" | "greater_chaos" | "perfect_chaos" => {
            if rarity != "RARE" && !bypass_limits {
                return err_outcome(before, base, "Chaos Orb requires a Rare item.");
            }
            let (min_l, orb_name) = match act.as_str() {
                "greater_chaos" => (35, "Greater Chaos Orb"),
                "perfect_chaos" => (50, "Perfect Chaos Orb"),
                _ => (1, "Chaos Orb"),
            };
            let whittle = has_omen(omens, "Omen of Whittling");
            let sin_erasure = has_omen(omens, "Omen of Sinistral Erasure");
            let dex_erasure = has_omen(omens, "Omen of Dextral Erasure");
            let lucky = has_omen(omens, "Uhtred's Saga");

            let removable: Vec<usize> = item
                .affixes
                .iter()
                .enumerate()
                .filter(|(_, a)| !a.fractured && !a.bloodmarked)
                .filter(|(_, a)| {
                    if sin_erasure {
                        a.kind.eq_ignore_ascii_case("Prefix")
                    } else if dex_erasure {
                        a.kind.eq_ignore_ascii_case("Suffix")
                    } else {
                        true
                    }
                })
                .map(|(i, _)| i)
                .collect();

            if removable.is_empty() {
                return err_outcome(before, base, "No removable modifiers match the active Chaos Omen.");
            }

            if sin_erasure {
                consumed.push("Omen of Sinistral Erasure".to_string());
            } else if dex_erasure {
                consumed.push("Omen of Dextral Erasure".to_string());
            }

            let rm_idx = if whittle {
                consumed.push("Omen of Whittling".to_string());
                let min_lvl = removable
                    .iter()
                    .filter_map(|&i| {
                        let lv = item.affixes[i].level;
                        if lv > 0 { Some(lv) } else { None }
                    })
                    .min()
                    .unwrap_or(0);
                let lowest: Vec<usize> = removable
                    .iter()
                    .copied()
                    .filter(|&i| item.affixes[i].level == min_lvl || min_lvl == 0)
                    .collect();
                lowest[rng.gen_range_usize(lowest.len())]
            } else {
                removable[rng.gen_range_usize(removable.len())]
            };

            let removed = item.affixes.remove(rm_idx);
            if !item.affixes.iter().any(|a| a.desecrated || a.unrevealed) {
                item.desecrated = false;
                item.pending_unveil = None;
            }
            if lucky { consumed.push("Uhtred's Saga".to_string()); }
            let cands = collect_eligible_draw_tiers(&item, pool, "normal", min_l, 100, None, false, None, None, None, None);
            let Some((g, t)) = pick_one_tier(&cands, rng, lucky) else {
                return err_outcome(before, base, "No eligible replacement modifier for this Chaos Orb / iLvl.");
            };
            item.affixes.push(roll_affix_from_tier(g, t, rng, false));
            consumed.push(orb_name.to_string());
            finalize_outcome(before, item, base, consumed, prices, format!("{} replaced '{}'", orb_name, removed.display_text(false)))
        }

        "annul" => {
            if item.affixes.is_empty() {
                return err_outcome(before, base, "Item has no modifiers to Annul.");
            }
            let omen_light = has_omen(omens, "Omen of Light");
            let sin_annul = has_omen(omens, "Omen of Sinistral Annulment");
            let dex_annul = has_omen(omens, "Omen of Dextral Annulment");
            let greater_annul = has_omen(omens, "Omen of Greater Annulment");

            let count = if greater_annul && !omen_light {
                consumed.push("Omen of Greater Annulment".to_string());
                2
            } else {
                1
            };
            if omen_light {
                consumed.push("Omen of Light".to_string());
            } else if sin_annul {
                consumed.push("Omen of Sinistral Annulment".to_string());
            } else if dex_annul {
                consumed.push("Omen of Dextral Annulment".to_string());
            }

            let mut removed_any = 0;
            for _ in 0..count {
                let cands: Vec<usize> = item
                    .affixes
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| !a.fractured && !a.bloodmarked)
                    .filter(|(_, a)| {
                        if omen_light {
                            a.desecrated || a.unrevealed
                        } else if sin_annul {
                            a.kind.eq_ignore_ascii_case("Prefix")
                        } else if dex_annul {
                            a.kind.eq_ignore_ascii_case("Suffix")
                        } else {
                            true
                        }
                    })
                    .map(|(i, _)| i)
                    .collect();
                if cands.is_empty() {
                    break;
                }
                let idx = cands[rng.gen_range_usize(cands.len())];
                item.affixes.remove(idx);
                removed_any += 1;
            }
            if removed_any == 0 {
                return err_outcome(before, base, "No removable modifiers match the active Annulment Omen.");
            }
            if !item.affixes.iter().any(|a| a.desecrated || a.unrevealed) {
                item.desecrated = false;
                item.pending_unveil = None;
            }
            consumed.push("Orb of Annulment".to_string());
            finalize_outcome(before, item, base, consumed, prices, format!("Annulled {} modifier{}", removed_any, if removed_any > 1 { "s" } else { "" }))
        }

        "divine" => {
            let blessed = has_omen(omens, "Omen of the Blessed");
            let sanctify = has_omen(omens, "Omen of Sanctification");
            let lucky = has_omen(omens, "Vorana's Saga");
            if blessed { consumed.push("Omen of the Blessed".to_string()); }
            if lucky { consumed.push("Vorana's Saga".to_string()); }
            if sanctify {
                consumed.push("Omen of Sanctification".to_string());
                let mult = rng.roll_range(0.80, 1.22);
                for af in &mut item.affixes {
                    af.sanctified_mult = mult;
                }
                item.sanctified = true;
                consumed.push("Divine Orb".to_string());
                return finalize_outcome(before, item, base, consumed, prices, format!("Sanctified item ({:.2}x roll multiplier — locked)", mult));
            }
            if blessed {
                if let Some(b) = base {
                    if !b.implicit.trim().is_empty() {
                        item.implicits = b
                            .implicit
                            .lines()
                            .map(|l| reroll_line_ranges(l.trim(), rng, lucky))
                            .collect();
                    }
                }
            } else {
                for af in &mut item.affixes {
                    if af.ranges.is_empty() { continue; }
                    af.values = af
                        .ranges
                        .iter()
                        .map(|r| {
                            let v1 = rng.roll_range(r.lo, r.hi);
                            if lucky {
                                v1.max(rng.roll_range(r.lo, r.hi))
                            } else {
                                v1
                            }
                        })
                        .collect();
                }
            }
            consumed.push("Divine Orb".to_string());
            finalize_outcome(before, item, base, consumed, prices, if blessed { "Rerolled Implicits (Blessed)".to_string() } else { "Rerolled Explicit values".to_string() })
        }

        "fracture" => {
            if rarity != "RARE" && !bypass_limits {
                return err_outcome(before, base, "Fracturing Orb requires a Rare item.");
            }
            if item.has_fractured() && !bypass_limits {
                return err_outcome(before, base, "Item already has a Fractured modifier.");
            }
            let eligible: Vec<usize> = item
                .affixes
                .iter()
                .enumerate()
                .filter(|(_, a)| !a.desecrated && !a.unrevealed && !a.bloodmarked)
                .map(|(i, _)| i)
                .collect();
            if eligible.len() < 4 && !bypass_limits {
                return err_outcome(before, base, "Fracturing Orb requires at least 4 non-Desecrated explicit modifiers.");
            }
            if eligible.is_empty() {
                return err_outcome(before, base, "No eligible modifiers to Fracture.");
            }
            let pick = eligible[rng.gen_range_usize(eligible.len())];
            item.affixes[pick].fractured = true;
            let txt = item.affixes[pick].display_text(false);
            consumed.push("Fracturing Orb".to_string());
            finalize_outcome(before, item, base, consumed, prices, format!("Fractured '{}'", txt))
        }

        "essence" => {
            let ess_name = param.unwrap_or("").trim();
            let Some(ess) = pool.essences.iter().find(|e| e.essence_name.eq_ignore_ascii_case(ess_name)) else {
                return err_outcome(before, base, "Select an Essence applicable to this base item.");
            };
            if item.occupied_groups().contains(&ess.group) && !bypass_limits {
                return err_outcome(before, base, "Item already has a modifier from this Essence's mod group.");
            }
            let ess_is_prefix = ess.kind.eq_ignore_ascii_case("Prefix");
            let ess_is_suffix = ess.kind.eq_ignore_ascii_case("Suffix");
            let is_perfect_or_corrupt = ess.essence_name.starts_with("Perfect ") || ess.is_corrupted;
            if !is_perfect_or_corrupt {
                // Lesser / Normal / Greater Essence upgrades Magic -> Rare adding guaranteed mod
                if rarity != "MAGIC" && !bypass_limits {
                    return err_outcome(before, base, "Lesser/Normal/Greater Essences upgrade a Magic item to Rare.");
                }
                item.rarity = "RARE".to_string();
                if item.name.is_empty() || item.name == item.base_name {
                    item.name = random_rare_name(rng);
                }
                if !bypass_limits
                    && ((ess_is_prefix && item.open_prefixes() == 0)
                        || (ess_is_suffix && item.open_suffixes() == 0))
                {
                    return err_outcome(before, base, "No open affix slot on the Essence's Prefix/Suffix side.");
                }
            } else {
                // Perfect / Corrupted Essence removes 1 random mod on a Rare and adds guaranteed mod
                if rarity != "RARE" && !bypass_limits {
                    return err_outcome(before, base, "Perfect & Corrupted Essences require a Rare item.");
                }
                let sin_c = has_omen(omens, "Omen of Sinistral Crystallisation");
                let dex_c = has_omen(omens, "Omen of Dextral Crystallisation");
                let omen_side = if sin_c {
                    Some("Prefix")
                } else if dex_c {
                    Some("Suffix")
                } else {
                    None
                };
                let side_full = (ess_is_prefix && item.open_prefixes() == 0)
                    || (ess_is_suffix && item.open_suffixes() == 0);
                if !bypass_limits && side_full {
                    if let Some(os) = omen_side {
                        if (ess_is_prefix && os != "Prefix") || (ess_is_suffix && os != "Suffix") {
                            return err_outcome(
                                before,
                                base,
                                "Essence affix side is full and incompatible with the active Crystallisation Omen.",
                            );
                        }
                    }
                }
                let required_rm_side = if !bypass_limits && side_full {
                    if ess_is_prefix {
                        Some("Prefix")
                    } else if ess_is_suffix {
                        Some("Suffix")
                    } else {
                        omen_side
                    }
                } else {
                    omen_side
                };
                let rem: Vec<usize> = item
                    .affixes
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| !a.fractured && !a.bloodmarked)
                    .filter(|(_, a)| {
                        required_rm_side
                            .map(|rs| a.kind.eq_ignore_ascii_case(rs))
                            .unwrap_or(true)
                    })
                    .map(|(i, _)| i)
                    .collect();
                if rem.is_empty() && !bypass_limits {
                    return err_outcome(
                        before,
                        base,
                        if side_full {
                            "No removable modifier on the Essence's full affix side."
                        } else {
                            "No removable modifier for Perfect/Corrupted Essence."
                        },
                    );
                }
                if sin_c {
                    consumed.push("Omen of Sinistral Crystallisation".to_string());
                } else if dex_c {
                    consumed.push("Omen of Dextral Crystallisation".to_string());
                }
                if !rem.is_empty() {
                    let rm_i = rem[rng.gen_range_usize(rem.len())];
                    item.affixes.remove(rm_i);
                    if !item.affixes.iter().any(|a| a.desecrated || a.unrevealed) {
                        item.desecrated = false;
                        item.pending_unveil = None;
                    }
                }
            }
            let vals: Vec<f64> = ess.ranges.iter().map(|r| rng.roll_range(r.lo, r.hi)).collect();
            let af = CraftAffix {
                mod_id: ess.mod_id.clone(),
                kind: ess.kind.clone(),
                affix: ess.affix.clone(),
                group: ess.group.clone(),
                level: ess.level,
                tier_rank: 1,
                total_tiers: 1,
                pool: "essence".to_string(),
                template_lines: ess.lines.clone(),
                ranges: ess.ranges.clone(),
                values: vals,
                fractured: ess.spawns_fractured,
                desecrated: false,
                unrevealed: false,
                bloodmarked: false,
                forgemarked: false,
                mod_tags: ess.mod_tags.clone(),
                granted_tags: ess.granted_tags.clone(),
                sanctified_mult: 1.0,
            };
            item.affixes.push(af);
            consumed.push(ess.essence_name.clone());
            finalize_outcome(before, item, base, consumed, prices, format!("Applied {}", ess.essence_name))
        }

        "gnawed_bone" | "preserved_bone" | "ancient_bone" => {
            if rarity != "RARE" && !bypass_limits {
                return err_outcome(before, base, "Abyssal Bone Desecration requires a Rare item.");
            }
            if item.has_desecrated() && !bypass_limits {
                return err_outcome(before, base, "Item is already Desecrated. Use Omen of Light + Annul to cleanse first.");
            }
            let (min_l, max_l, bone_name) = match act.as_str() {
                "gnawed_bone" => {
                    if item.item_level > 64 && !bypass_limits {
                        return err_outcome(before, base, "Gnawed Bones only work on items with Item Level <= 64.");
                    }
                    (1, 64, pool.gnawed_bone.clone().unwrap_or_else(|| "Gnawed Jawbone".to_string()))
                }
                "ancient_bone" => (40, 100, pool.ancient_bone.clone().unwrap_or_else(|| "Ancient Jawbone".to_string())),
                _ => (1, 100, if pool.preserved_bone.is_empty() { "Preserved Jawbone".to_string() } else { pool.preserved_bone.clone() }),
            };

            let force_kind = if has_omen(omens, "Omen of Sinistral Necromancy") {
                consumed.push("Omen of Sinistral Necromancy".to_string());
                Some("Prefix")
            } else if has_omen(omens, "Omen of Dextral Necromancy") {
                consumed.push("Omen of Dextral Necromancy".to_string());
                Some("Suffix")
            } else {
                None
            };

            let lord_tag = if has_omen(omens, "Omen of the Liege") {
                if !is_weapon_or_jewellery(&item.item_type) && !bypass_limits {
                    return err_outcome(before, base, "Omen of the Liege is restricted to Weapons & Jewellery in PoE 2 1.0.");
                }
                consumed.push("Omen of the Liege".to_string());
                Some("Amanamu")
            } else if has_omen(omens, "Omen of the Sovereign") {
                if !is_weapon_or_jewellery(&item.item_type) && !bypass_limits {
                    return err_outcome(before, base, "Omen of the Sovereign is restricted to Weapons & Jewellery in PoE 2 1.0.");
                }
                consumed.push("Omen of the Sovereign".to_string());
                Some("Ulaman")
            } else if has_omen(omens, "Omen of the Blackblooded") {
                if !is_weapon_or_jewellery(&item.item_type) && !bypass_limits {
                    return err_outcome(before, base, "Omen of the Blackblooded is restricted to Weapons & Jewellery in PoE 2 1.0.");
                }
                consumed.push("Omen of the Blackblooded".to_string());
                Some("Kurgal")
            } else {
                None
            };

            if has_omen(omens, "Omen of Putrefaction") {
                consumed.push("Omen of Putrefaction".to_string());
                for af in &mut item.affixes {
                    if !af.fractured {
                        af.desecrated = true;
                    }
                }
            }

            // If full affixes, remove 1 non-fractured mod first (PoE 2 Bone behavior on 6-mod rares)
            if item.open_prefixes() + item.open_suffixes() == 0 {
                let rem: Vec<usize> = item
                    .affixes
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| !a.fractured && !a.bloodmarked)
                    .filter(|(_, a)| force_kind.map(|fk| a.kind.eq_ignore_ascii_case(fk)).unwrap_or(true))
                    .map(|(i, _)| i)
                    .collect();
                if rem.is_empty() {
                    return err_outcome(before, base, "No open slot or removable modifier for Desecration.");
                }
                let rm_i = rem[rng.gen_range_usize(rem.len())];
                item.affixes.remove(rm_i);
            }

            let pool_kind = if lord_tag.is_some() { "desecrated_only" } else { "desecrate_all" };
            // Pre-roll a single consistent Prefix or Suffix kind (weighted by open pool weights)
            // so all 3 unveil choices belong to the same affix side, matching PoE 2 Desecrated Prefix/Suffix mechanics.
            let chosen_kind: &str = if let Some(fk) = force_kind {
                fk
            } else {
                let all_cands = collect_eligible_draw_tiers(
                    &item, pool, pool_kind, min_l, max_l, None, false, lord_tag, None, None, None,
                );
                let mut w_p = 0.0f64;
                let mut w_s = 0.0f64;
                for &(g, _, w) in &all_cands {
                    if g.kind.eq_ignore_ascii_case("Prefix") {
                        w_p += w;
                    } else if g.kind.eq_ignore_ascii_case("Suffix") {
                        w_s += w;
                    }
                }
                if w_p <= 0.0 && w_s <= 0.0 {
                    return err_outcome(before, base, "No eligible Desecrated modifiers for this base/Omen combination.");
                } else if w_p <= 0.0 {
                    "Suffix"
                } else if w_s <= 0.0 {
                    "Prefix"
                } else if rng.next_f64() * (w_p + w_s) < w_p {
                    "Prefix"
                } else {
                    "Suffix"
                }
            };
            let options = roll_unveil_options(&item, pool, pool_kind, min_l, max_l, Some(chosen_kind), lord_tag, rng);
            if options.is_empty() {
                return err_outcome(before, base, "No eligible Desecrated modifiers for this base/Omen combination.");
            }
            let kind = chosen_kind.to_string();
            item.desecrated = true;
            item.pending_unveil = Some(CraftPendingUnveil {
                kind: kind.clone(),
                rerolled: !has_omen(omens, "Omen of Abyssal Echoes"),
                options,
                pool_kind: pool_kind.to_string(),
                lord_tag: lord_tag.map(|s| s.to_string()),
                min_level: min_l,
                max_level: max_l,
            });
            if has_omen(omens, "Omen of Abyssal Echoes") {
                consumed.push("Omen of Abyssal Echoes".to_string());
            }
            consumed.push(bone_name.clone());
            finalize_outcome(before, item, base, consumed, prices, format!("Desecrated with {} — choose 1 of 3 unveil options!", bone_name))
        }

        "artificer" => {
            let max_s = base.map(|b| b.socket_limit).unwrap_or(pool.socket_limit).max(1);
            if item.sockets >= max_s && !bypass_limits {
                return err_outcome(before, base, &format!("Already at maximum natural sockets ({}).", max_s));
            }
            item.sockets += 1;
            let sock_now = item.sockets;
            consumed.push("Artificer's Orb".to_string());
            finalize_outcome(before, item, base, consumed, prices, format!("Added socket ({}/{})", sock_now, max_s))
        }

        "quality_max" => {
            let max_q = base.map(|b| b.max_quality).unwrap_or(20).max(20);
            item.quality = max_q;
            consumed.push("Blacksmith's Whetstone".to_string());
            finalize_outcome(before, item, base, consumed, prices, format!("Set Quality to +{}%", max_q))
        }

        "socket_augment" => {
            let rune_name = param.unwrap_or("").trim();
            if rune_name.is_empty() {
                return err_outcome(before, base, "Select a Rune, Idol, or Soul Core to socket.");
            }
            if item.sockets == 0 {
                let max_s = base.map(|b| b.socket_limit).unwrap_or(pool.socket_limit);
                if max_s == 0 && !bypass_limits {
                    return err_outcome(before, base, "This base cannot hold Rune/Soul Core sockets.");
                }
                item.sockets = 1;
            }
            if item.socketed_runes.len() >= item.sockets as usize {
                item.socketed_runes.pop();
            }
            item.socketed_runes.push(rune_name.to_string());
            consumed.push(rune_name.to_string());
            finalize_outcome(before, item, base, consumed, prices, format!("Socketed {}", rune_name))
        }

        "vaal" | "architect_orb" => {
            let is_double = act == "architect_orb";
            if is_double && item.double_corrupted && !bypass_limits {
                return err_outcome(before, base, "Item is already Twice Corrupted.");
            }
            let omen_corr = has_omen(omens, "Omen of Corruption");
            if omen_corr { consumed.push("Omen of Corruption".to_string()); }
            let roll = if omen_corr { rng.next_f64() * 0.75 } else { rng.next_f64() };
            let msg = if roll < 0.25 {
                // Add corrupted implicit
                let cands = collect_eligible_draw_tiers(&item, pool, "corrupted", 1, 999, None, false, None, None, None, None);
                if let Some((_, t)) = pick_one_tier(&cands, rng, false) {
                    let line = reroll_line_ranges(&t.text, rng, false);
                    if is_double {
                        item.implicits.push(line.clone());
                    } else {
                        item.implicits = vec![line.clone()];
                    }
                    format!("Corrupted Implicit: {}", line)
                } else {
                    "Corrupted (no corrupted implicit available for base)".to_string()
                }
            } else if roll < 0.50 {
                // +1 overcap socket
                item.sockets += 1;
                format!("Corrupted: +1 Socket (now {})", item.sockets)
            } else if roll < 0.75 {
                // Reroll 1-3 non-fractured mods
                let swaps = 1 + rng.gen_range_usize(3);
                for _ in 0..swaps {
                    let rem: Vec<usize> = item
                        .affixes
                        .iter()
                        .enumerate()
                        .filter(|(_, a)| !a.fractured && !a.bloodmarked)
                        .map(|(i, _)| i)
                        .collect();
                    if !rem.is_empty() {
                        item.affixes.remove(rem[rng.gen_range_usize(rem.len())]);
                    }
                    let cands = collect_eligible_draw_tiers(&item, pool, "normal", 1, 100, None, false, None, None, None, None);
                    if let Some((g, t)) = pick_one_tier(&cands, rng, false) {
                        item.affixes.push(roll_affix_from_tier(g, t, rng, false));
                    }
                }
                format!("Corrupted: Vaal-rerolled {} modifiers", swaps)
            } else {
                "Corrupted: No visible change".to_string()
            };
            item.corrupted = true;
            if is_double {
                item.double_corrupted = true;
                consumed.push("Architect's Orb".to_string());
            } else {
                consumed.push("Vaal Orb".to_string());
            }
            finalize_outcome(before, item, base, consumed, prices, msg)
        }

        "sanctify" => {
            let mult = rng.roll_range(0.80, 1.22);
            for af in &mut item.affixes {
                af.sanctified_mult = mult;
            }
            item.sanctified = true;
            consumed.push("Omen of Sanctification".to_string());
            consumed.push("Divine Orb".to_string());
            finalize_outcome(before, item, base, consumed, prices, format!("Sanctified ({:.2}x multiplier — locked)", mult))
        }

        "vaal_cultivation" | "orb_of_sacrifice" => {
            let cands = collect_eligible_draw_tiers(&item, pool, "corrupted", 1, 999, None, false, None, None, None, None);
            if let Some((_, t)) = pick_one_tier(&cands, rng, false) {
                let line = reroll_line_ranges(&t.text, rng, false);
                item.implicits.push(line.clone());
                item.corrupted = true;
                consumed.push(if act == "vaal_cultivation" { "Vaal Cultivation Orb" } else { "Orb of Sacrifice" }.to_string());
                finalize_outcome(before, item, base, consumed, prices, format!("Temple implicit added: {}", line))
            } else {
                err_outcome(before, base, "No Temple corrupted implicits available for this base.")
            }
        }

        "blazing_flux" | "chilling_flux" | "crackling_flux" | "void_flux" => {
            if rarity != "RARE" && !bypass_limits {
                return err_outcome(before, base, "Arcane Fluxes require a Rare item.");
            }
            let (tag, fname) = match act.as_str() {
                "blazing_flux" => ("fire", "Blazing Flux"),
                "chilling_flux" => ("cold", "Chilling Flux"),
                "crackling_flux" => ("lightning", "Crackling Flux"),
                _ => ("chaos", "Void Flux"),
            };
            if item.open_prefixes() + item.open_suffixes() == 0 {
                let rem: Vec<usize> = item.affixes.iter().enumerate().filter(|(_, a)| !a.fractured && !a.bloodmarked).map(|(i, _)| i).collect();
                if let Some(&idx) = rem.get(rng.gen_range_usize(rem.len())) {
                    item.affixes.remove(idx);
                }
            }
            let cands = collect_eligible_draw_tiers(&item, pool, "normal", 1, 100, None, false, None, None, None, Some(tag));
            let Some((g, t)) = pick_one_tier(&cands, rng, false) else {
                return err_outcome(before, base, "No eligible modifier for Flux.");
            };
            item.affixes.push(roll_affix_from_tier(g, t, rng, false));
            consumed.push(fname.to_string());
            finalize_outcome(before, item, base, consumed, prices, format!("Applied {} (5x {} weight)", fname, tag))
        }

        "forgemark_gold" => {
            if rarity != "RARE" && !bypass_limits {
                return err_outcome(before, base, "Forgemark requires a Rare item.");
            }
            item.forgemark_tier = Some("Gold".to_string());
            consumed.push("Gold Forgemark".to_string());
            finalize_outcome(before, item, base, consumed, prices, "Applied Gold Forgemark (ready for Varric's Reforge)".to_string())
        }

        "varric_reforge" => {
            if rarity != "RARE" && !bypass_limits {
                return err_outcome(before, base, "Varric's Reforge requires a Rare item.");
            }
            if item.reforged_once && !bypass_limits {
                return err_outcome(before, base, "Item has already been Reforged once.");
            }
            let cands = collect_eligible_draw_tiers(&item, pool, "normal", 35, 100, None, false, None, None, None, None);
            if item.open_prefixes() + item.open_suffixes() == 0 || cands.is_empty() {
                // PoE 2 1.0 rule: leaves mark if no mod could be added
                item.forgemark_tier = Some("Gold".to_string());
                return finalize_outcome(before, item, base, Vec::new(), prices, "No open slot — Forgemark preserved (0 consumed)".to_string());
            }
            let Some((g, t)) = pick_one_tier(&cands, rng, true) else {
                return err_outcome(before, base, "No eligible Reforge modifier.");
            };
            let mut af = roll_affix_from_tier(g, t, rng, false);
            af.forgemarked = true;
            if !item.has_fractured() {
                af.fractured = true;
            }
            item.affixes.push(af);
            item.reforged_once = true;
            item.forgemark_tier = None;
            consumed.push("Gold Forgemark".to_string());
            finalize_outcome(before, item, base, consumed, prices, "Varric's Reforge added Forgemarked modifier".to_string())
        }

        "sanguar_oil" => {
            // Upgrade 1 random explicit mod by +1 tier (toward T1)
            let mut upgradable: Vec<(usize, &CraftStudioModGroup, &CraftStudioModTier)> = Vec::new();
            for (idx, af) in item.affixes.iter().enumerate() {
                if af.unrevealed { continue; }
                if let Some(grp) = pool.groups.iter().find(|g| g.group == af.group && g.kind.eq_ignore_ascii_case(&af.kind)) {
                    if let Some(next_tier) = grp
                        .tiers
                        .iter()
                        .filter(|t| t.level > af.level && t.level <= item.item_level)
                        .min_by_key(|t| t.level)
                    {
                        upgradable.push((idx, grp, next_tier));
                    }
                }
            }
            if upgradable.is_empty() {
                return err_outcome(before, base, "All modifiers are already at max tier for this iLvl.");
            }
            let (idx, grp, next_tier) = upgradable[rng.gen_range_usize(upgradable.len())];
            let was_frac = item.affixes[idx].fractured;
            let mut upgraded = roll_affix_from_tier(grp, next_tier, rng, false);
            upgraded.fractured = was_frac;
            let msg = format!("Upgraded '{}' -> T{}", upgraded.affix, upgraded.tier_rank);
            item.affixes[idx] = upgraded;
            consumed.push("Sanguar Oil".to_string());
            finalize_outcome(before, item, base, consumed, prices, msg)
        }

        "bloodvial_eldra" | "bloodvial_komaki" | "bloodvial_rithva" | "bloodvial_sevira" => {
            if rarity != "RARE" && !bypass_limits {
                return err_outcome(before, base, "Bloodvials require a Rare item.");
            }
            if item.open_suffixes() == 0 {
                return err_outcome(before, base, "Bloodvials require an open Suffix slot.");
            }
            if item.has_bloodmarked() && !bypass_limits {
                return err_outcome(before, base, "Item already has a Bloodmarked Suffix.");
            }
            let bv_name = match act.as_str() {
                "bloodvial_eldra" => "Bloodvial of Eldra",
                "bloodvial_komaki" => "Bloodvial of Komaki",
                "bloodvial_rithva" => "Bloodvial of Rithva",
                _ => "Bloodvial of Sevira",
            };
            let cands = collect_eligible_draw_tiers(&item, pool, "bloodmarked", 1, 100, Some("Suffix"), false, None, Some(bv_name), None, None);
            let Some((g, t)) = pick_one_tier(&cands, rng, false) else {
                return err_outcome(before, base, &format!("No {} Bloodmarked suffixes exist for this base.", bv_name));
            };
            let mut af = roll_affix_from_tier(g, t, rng, false);
            af.bloodmarked = true;
            af.fractured = true;
            item.affixes.push(af);
            consumed.push(bv_name.to_string());
            finalize_outcome(before, item, base, consumed, prices, format!("Applied {} (Bloodmarked Suffix)", bv_name))
        }

        "catalyst" => {
            let is_jewellery = matches!(item.item_type.as_str(), "Ring" | "Amulet");
            if !is_jewellery && !bypass_limits {
                return err_outcome(before, base, "Catalysts can only be applied to Rings and Amulets in PoE 2.");
            }
            let cat = param.unwrap_or("attack").trim().to_lowercase();
            let cap = if item.base_name.eq_ignore_ascii_case("Breach Ring") { 50 } else { 20 };
            item.catalyst_type = Some(cat.clone());
            item.catalyst_quality = cap;
            consumed.push("Adaptive Catalyst".to_string());
            finalize_outcome(before, item, base, consumed, prices, format!("Applied {} Catalyst (+{}%)", cat, cap))
        }

        "hinekora_lock" => {
            // Deterministic preview of next Exalt/Vaal outcome without modifying item affixes!
            let mut sim_rng = FastRng::from_seed(rng.next_u64());
            let cands = collect_eligible_draw_tiers(&item, pool, "normal", 1, 100, None, false, None, None, None, None);
            let preview_txt = if let Some((g, t)) = pick_one_tier(&cands, &mut sim_rng, false) {
                format!("Hinekora Vision -> Next Exalt would add [{}] T{} {}", g.kind, t.tier_rank, t.text)
            } else {
                "Hinekora Vision -> Next Vaal would add +1 Socket".to_string()
            };
            item.locked_preview = Some(preview_txt.clone());
            consumed.push("Hinekora's Lock".to_string());
            finalize_outcome(before, item, base, consumed, prices, preview_txt)
        }

        _ => err_outcome(before, base, &format!("Unknown crafting action '{}'", action)),
    }
}

pub fn roll_unveil_options(
    item: &CraftItemState,
    pool: &CraftStudioModPool,
    pool_kind: &str,
    min_level: u32,
    max_level: u32,
    force_kind: Option<&str>,
    lord_tag: Option<&str>,
    rng: &mut FastRng,
) -> Vec<CraftUnveilOption> {
    let mut cands = collect_eligible_draw_tiers(
        item, pool, pool_kind, min_level, max_level, force_kind, false, lord_tag, None, None, None,
    );
    let mut picked: Vec<CraftUnveilOption> = Vec::new();
    let mut used_groups: HashSet<String> = HashSet::new();

    for _ in 0..3 {
        let filtered: Vec<_> = cands
            .iter()
            .filter(|(g, _, _)| !used_groups.contains(&g.group))
            .copied()
            .collect();
        if filtered.is_empty() {
            break;
        }
        let Some((g, t)) = pick_one_tier(&filtered, rng, false) else {
            break;
        };
        used_groups.insert(g.group.clone());
        let af = roll_affix_from_tier(g, t, rng, false);
        picked.push(CraftUnveilOption {
            mod_id: t.mod_id.clone(),
            kind: g.kind.clone(),
            affix: t.affix.clone(),
            group: g.group.clone(),
            level: t.level,
            tier_rank: t.tier_rank,
            total_tiers: t.total_tiers,
            pool: g.pool.clone(),
            text: af.display_text(false),
            lines: af.template_lines.clone(),
            ranges: af.ranges.clone(),
            values: af.values.clone(),
            mod_tags: t.mod_tags.clone(),
            granted_tags: t.granted_tags.clone(),
            delta_dps_pct: t.delta_dps_pct,
            delta_ehp_pct: t.delta_ehp_pct,
            delta_score: t.delta_score,
        });
        cands.retain(|(cg, _, _)| cg.group != g.group);
    }
    picked
}

/// Complete or reroll (Omen of Abyssal Echoes) a `pending_unveil` Desecration choice.
pub fn apply_unveil_choice(
    before: &CraftItemState,
    choice_index: Option<usize>,
    reroll: bool,
    base: Option<&CraftBaseEntry>,
    pool: &CraftStudioModPool,
    prices: &CraftPriceTable,
    rng: &mut FastRng,
) -> CraftEmulateOutcome {
    let mut item = before.clone();
    let Some(pending) = item.pending_unveil.clone() else {
        return err_outcome(before, base, "No pending Desecration unveil to resolve.");
    };
    if reroll {
        if pending.rerolled {
            return err_outcome(before, base, "Abyssal Echoes reroll has already been used.");
        }
        let p_kind = if pending.pool_kind.is_empty() {
            "desecrate_all"
        } else {
            pending.pool_kind.as_str()
        };
        let min_l = pending.min_level.max(1);
        let max_l = if pending.max_level == 0 { 100 } else { pending.max_level };
        let opts = roll_unveil_options(
            &item,
            pool,
            p_kind,
            min_l,
            max_l,
            Some(&pending.kind),
            pending.lord_tag.as_deref(),
            rng,
        );
        if opts.is_empty() {
            return err_outcome(before, base, "No alternative unveil options available.");
        }
        item.pending_unveil = Some(CraftPendingUnveil {
            kind: pending.kind,
            rerolled: true,
            options: opts,
            pool_kind: p_kind.to_string(),
            lord_tag: pending.lord_tag,
            min_level: min_l,
            max_level: max_l,
        });
        return finalize_outcome(before, item, base, Vec::new(), prices, "Rerolled Desecration unveil options (Abyssal Echoes)".to_string());
    }

    let idx = choice_index.unwrap_or(0);
    let Some(opt) = pending.options.get(idx) else {
        return err_outcome(before, base, "Invalid unveil option index.");
    };
    item.pending_unveil = None;
    item.affixes.retain(|a| !a.unrevealed);
    item.affixes.push(CraftAffix {
        mod_id: opt.mod_id.clone(),
        kind: opt.kind.clone(),
        affix: opt.affix.clone(),
        group: opt.group.clone(),
        level: opt.level,
        tier_rank: opt.tier_rank,
        total_tiers: opt.total_tiers,
        pool: "desecrated".to_string(),
        template_lines: opt.lines.clone(),
        ranges: opt.ranges.clone(),
        values: opt.values.clone(),
        fractured: false,
        desecrated: true,
        unrevealed: false,
        bloodmarked: false,
        forgemarked: false,
        mod_tags: opt.mod_tags.clone(),
        granted_tags: opt.granted_tags.clone(),
        sanctified_mult: 1.0,
    });
    finalize_outcome(before, item, base, Vec::new(), prices, format!("Unveiled '{}'", opt.text))
}

/// Deep Item Editor mutations (left-click toggle mod, edit values, fracture/corrupt/iLvl/quality/sockets).
pub fn apply_item_edit(
    req: &CraftEditRequest,
    base: Option<&CraftBaseEntry>,
    pool: &CraftStudioModPool,
    prices: &CraftPriceTable,
) -> CraftEmulateOutcome {
    let before = &req.item;
    let mut item = before.clone();
    let op = req.op.trim().to_lowercase();

    match op.as_str() {
        "toggle_mod" => {
            let mod_id = req.mod_id.as_deref().unwrap_or("").trim();
            if let Some(pos) = item.affixes.iter().position(|a| a.mod_id == mod_id) {
                let rm = item.affixes.remove(pos);
                return finalize_outcome(before, item, base, Vec::new(), prices, format!("Removed '{}'", rm.display_text(false)));
            }
            let Some((grp, tier)) = find_tier_in_pool(pool, mod_id) else {
                return err_outcome(before, base, &format!("Modifier '{}' not found in pool for this base.", mod_id));
            };
            if grp.pool == "corrupted" {
                let line = super::resolve_mid_ranges(&tier.text);
                if let Some(pos) = item.implicits.iter().position(|l| l == &line) {
                    item.implicits.remove(pos);
                } else {
                    item.implicits.push(line.clone());
                }
                return finalize_outcome(before, item, base, Vec::new(), prices, format!("Toggled implicit '{}'", line));
            }
            if item.rarity.eq_ignore_ascii_case("NORMAL") {
                item.rarity = "RARE".to_string();
                if item.name.is_empty() || item.name == item.base_name {
                    item.name = "Omen Craft".to_string();
                }
            }
            // Replace same-group mod if present
            item.affixes.retain(|a| a.group != grp.group);
            if !req.bypass_limits {
                if grp.kind.eq_ignore_ascii_case("Prefix") && item.open_prefixes() == 0 {
                    return err_outcome(before, base, "Prefixes are full (remove a Prefix or enable Bypass Limits).");
                }
                if grp.kind.eq_ignore_ascii_case("Suffix") && item.open_suffixes() == 0 {
                    return err_outcome(before, base, "Suffixes are full (remove a Suffix or enable Bypass Limits).");
                }
            }
            let vals: Vec<f64> = tier.ranges.iter().map(|r| ((r.lo + r.hi) * 0.5).round()).collect();
            let mut af = CraftAffix::from_tier(tier, &grp.kind, &grp.pool, vals);
            af.group = grp.group.clone();
            let txt = af.display_text(false);
            item.affixes.push(af);
            finalize_outcome(before, item, base, Vec::new(), prices, format!("Added '{}'", txt))
        }

        "remove_affix" => {
            let Some(idx) = req.affix_index else {
                return err_outcome(before, base, "Missing affixIndex.");
            };
            if idx >= item.affixes.len() {
                return err_outcome(before, base, "Invalid affixIndex.");
            }
            let rm = item.affixes.remove(idx);
            finalize_outcome(before, item, base, Vec::new(), prices, format!("Removed '{}'", rm.display_text(false)))
        }

        "set_values" => {
            let Some(idx) = req.affix_index else {
                return err_outcome(before, base, "Missing affixIndex.");
            };
            if idx >= item.affixes.len() {
                return err_outcome(before, base, "Invalid affixIndex.");
            }
            item.affixes[idx].values = req.values.clone();
            let txt = item.affixes[idx].display_text(false);
            finalize_outcome(before, item, base, Vec::new(), prices, format!("Updated roll values: {}", txt))
        }

        "toggle_flag" => {
            let flag = req.flag.as_deref().unwrap_or("").to_lowercase();
            if let Some(idx) = req.affix_index {
                if idx < item.affixes.len() {
                    match flag.as_str() {
                        "fractured" => item.affixes[idx].fractured = !item.affixes[idx].fractured,
                        "desecrated" => {
                            item.affixes[idx].desecrated = !item.affixes[idx].desecrated;
                            item.desecrated = item.affixes.iter().any(|a| a.desecrated);
                        }
                        "bloodmarked" => item.affixes[idx].bloodmarked = !item.affixes[idx].bloodmarked,
                        _ => {}
                    }
                    return finalize_outcome(before, item, base, Vec::new(), prices, format!("Toggled {} on affix", flag));
                }
            }
            match flag.as_str() {
                "corrupted" => item.corrupted = !item.corrupted,
                "double_corrupted" => {
                    item.double_corrupted = !item.double_corrupted;
                    if item.double_corrupted { item.corrupted = true; }
                }
                "sanctified" => item.sanctified = !item.sanctified,
                "mirrored" => item.mirrored = !item.mirrored,
                _ => return err_outcome(before, base, &format!("Unknown flag '{}'", flag)),
            }
            finalize_outcome(before, item, base, Vec::new(), prices, format!("Toggled {}", flag))
        }

        "set_meta" => {
            let field = req.flag.as_deref().unwrap_or("").to_lowercase();
            match field.as_str() {
                "ilvl" | "itemlevel" => {
                    item.item_level = req.num_val.unwrap_or(82).clamp(1, 100);
                }
                "quality" => {
                    item.quality = req.num_val.unwrap_or(0).min(30);
                }
                "sockets" => {
                    item.sockets = req.num_val.unwrap_or(0).min(6);
                    item.socketed_runes.truncate(item.sockets as usize);
                }
                "rarity" => {
                    let r = req.str_val.as_deref().unwrap_or("RARE").to_uppercase();
                    item.rarity = r;
                }
                "name" => {
                    if let Some(ref s) = req.str_val {
                        item.name = s.trim().chars().take(64).collect();
                    }
                }
                "catalyst" => {
                    let ct = req.str_val.as_deref().unwrap_or("").trim().to_lowercase();
                    if ct.is_empty() || ct == "none" {
                        item.catalyst_type = None;
                        item.catalyst_quality = 0;
                    } else {
                        let cap = if item.base_name.eq_ignore_ascii_case("Breach Ring") { 50 } else { 20 };
                        item.catalyst_type = Some(ct);
                        item.catalyst_quality = req.num_val.unwrap_or(cap).min(cap);
                    }
                }
                "anoint" => {
                    let notable = req.str_val.as_deref().unwrap_or("").trim();
                    item.enchants.retain(|e| !e.starts_with("Allocates "));
                    if !notable.is_empty() {
                        item.enchants.push(format!("Allocates {}", notable));
                    }
                }
                _ => return err_outcome(before, base, &format!("Unknown meta field '{}'", field)),
            }
            finalize_outcome(before, item, base, Vec::new(), prices, format!("Updated {}", field))
        }

        "clear_runes" => {
            item.socketed_runes.clear();
            finalize_outcome(before, item, base, Vec::new(), prices, "Cleared socketed Runes / Soul Cores".to_string())
        }

        _ => err_outcome(before, base, &format!("Unknown edit op '{}'", req.op)),
    }
}

fn reroll_line_ranges(line: &str, rng: &mut FastRng, lucky: bool) -> String {
    let re = regex::Regex::new(r"\((-?\d+(?:\.\d+)?)-(-?\d+(?:\.\d+)?)\)").unwrap();
    re.replace_all(line, |caps: &regex::Captures| {
        let lo: f64 = caps[1].parse().unwrap_or(0.0);
        let hi: f64 = caps[2].parse().unwrap_or(lo);
        let mut v = rng.roll_range(lo, hi);
        if lucky {
            v = v.max(rng.roll_range(lo, hi));
        }
        format_num(v)
    })
    .to_string()
}

fn random_rare_name(rng: &mut FastRng) -> String {
    const PFX: &[&str] = &[
        "Agony", "Blight", "Brood", "Carrion", "Cataclysm", "Chimeric", "Corpse", "Damnation",
        "Dire", "Doom", "Dread", "Empyrean", "Entropy", "Foe", "Gale", "Ghoul", "Grim",
        "Havoc", "Horror", "Loath", "Miracle", "Maelstrom", "Mind", "Oblivion", "Omen",
        "Plague", "Rapture", "Rift", "Rune", "Skull", "Sol", "Soul", "Storm", "Tempest", "Viper",
    ];
    const SFX: &[&str] = &[
        "Bane", "Bite", "Breaker", "Call", "Core", "Crest", "Edge", "Fang", "Fist", "Gaze",
        "Grasp", "Grinder", "Guard", "Heart", "Knell", "Loop", "Mark", "Nail", "Roar", "Shard",
        "Shell", "Song", "Spark", "Spire", "Sting", "Thirst", "Twine", "Veil", "Vise", "Wing",
    ];
    format!(
        "{} {}",
        PFX[rng.gen_range_usize(PFX.len())],
        SFX[rng.gen_range_usize(SFX.len())]
    )
}

fn err_outcome(before: &CraftItemState, base: Option<&CraftBaseEntry>, msg: &str) -> CraftEmulateOutcome {
    CraftEmulateOutcome {
        ok: false,
        error: Some(msg.to_string()),
        item: before.clone(),
        raw_text: before.to_poe2_item_text(base, false),
        raw_text_advanced: before.to_poe2_item_text(base, true),
        local_stats: compute_local_stats(before, base),
        diff: Vec::new(),
        consumed: Vec::new(),
        cost_ex: 0.0,
        cost_div: 0.0,
        summary: msg.to_string(),
    }
}

fn finalize_outcome(
    before: &CraftItemState,
    item: CraftItemState,
    base: Option<&CraftBaseEntry>,
    consumed: Vec<String>,
    prices: &CraftPriceTable,
    summary: String,
) -> CraftEmulateOutcome {
    let cost_ex = prices.sum_cost_ex(&consumed);
    let cost_div = prices.to_div(cost_ex);
    let diff = diff_items(before, &item);
    let local_stats = compute_local_stats(&item, base);
    let raw_text = item.to_poe2_item_text(base, false);
    let raw_text_advanced = item.to_poe2_item_text(base, true);
    CraftEmulateOutcome {
        ok: true,
        error: None,
        item,
        raw_text,
        raw_text_advanced,
        local_stats,
        diff,
        consumed,
        cost_ex,
        cost_div,
        summary,
    }
}
