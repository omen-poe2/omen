//! Curated Offline PoE 2 1.0 Starter Build Catalog (All 10 Base Classes).
//!
//! Embeds `resources/starter_builds_1_0.json` via `include_str!` and precomputes
//! passive counts, anoints, active levels, and multi-stage metadata (`specs`,
//! `skillSets`, `itemSets`) once via `once_cell::sync::Lazy` using Omen's
//! pure-Rust synchronous PoB2 XML extractor (zero Lua VM mutation, 100% offline).

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Raw embedded PoE 2 1.0 starter catalog JSON.
pub const STARTER_CATALOG_JSON: &str = include_str!("../resources/starter_builds_1_0.json");

fn default_schema_version() -> u32 {
    1
}

fn default_game_version() -> String {
    "1.0".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterBuildEntry {
    pub id: String,
    pub name: String,
    pub class_name: String,
    pub ascendancy_name: String,
    pub archetype: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub difficulty: String,
    pub budget_tier: String,
    #[serde(default)]
    pub main_skills: Vec<String>,
    pub summary: String,
    #[serde(default)]
    pub guide_pack_id: Option<String>,
    pub payload: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterBuildCatalog {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_game_version")]
    pub game_version: String,
    #[serde(default)]
    pub builds: Vec<StarterBuildEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterStageSpecInfo {
    pub index: u32,
    pub title: String,
    pub tree_version: String,
    pub node_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterStageSkillSetInfo {
    pub id: String,
    pub title: String,
    pub skill_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterStageItemSetInfo {
    pub id: String,
    pub title: String,
    pub item_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anoint: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterBuildStages {
    pub active_spec_index: u32,
    pub specs: Vec<StarterStageSpecInfo>,
    pub active_skill_set_id: String,
    pub skill_sets: Vec<StarterStageSkillSetInfo>,
    pub active_item_set_id: String,
    pub item_sets: Vec<StarterStageItemSetInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterBuildSummary {
    pub id: String,
    pub name: String,
    pub class_name: String,
    pub ascendancy_name: String,
    pub archetype: String,
    pub tags: Vec<String>,
    pub difficulty: String,
    pub budget_tier: String,
    pub main_skills: Vec<String>,
    pub summary: String,
    pub guide_pack_id: Option<String>,
    pub level: i32,
    pub tree_version: String,
    pub node_count: usize,
    pub skill_count: usize,
    pub item_count: usize,
    pub anoint: Option<String>,
    pub has_multi_stage: bool,
    pub stages: StarterBuildStages,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<String>,
}

struct LoadedStarterCatalog {
    catalog: StarterBuildCatalog,
    summaries: Vec<StarterBuildSummary>,
    classes: Vec<String>,
    archetypes: Vec<String>,
}

fn json_id_to_string(v: &Value) -> String {
    v.as_str()
        .map(|s| s.trim().to_string())
        .or_else(|| v.as_u64().map(|n| n.to_string()))
        .unwrap_or_default()
}

fn build_summary_from_entry(entry: &StarterBuildEntry) -> StarterBuildSummary {
    let bundle = crate::pob::extract_target_bundle_from_share_code_sync(&entry.payload);

    let level = bundle
        .get("level")
        .and_then(|v| v.as_i64())
        .map(|n| n as i32)
        .unwrap_or(0);
    let tree_version = bundle
        .get("treeVersion")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("1_0")
        .to_string();
    let node_count = bundle
        .get("nodeCount")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .unwrap_or(0);
    let skill_count = bundle
        .get("skills")
        .and_then(|v| v.as_array())
        .map(|arr| arr.len())
        .unwrap_or(0);
    let item_count = bundle
        .get("itemCount")
        .and_then(|v| v.as_u64())
        .map(|n| n as usize)
        .unwrap_or(0);

    let active_spec_index = bundle
        .get("activeSpecIndex")
        .and_then(|v| v.as_u64())
        .map(|n| n as u32)
        .unwrap_or(1);
    let specs: Vec<StarterStageSpecInfo> = bundle
        .get("specs")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(i, sp)| StarterStageSpecInfo {
                    index: sp
                        .get("index")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as u32)
                        .unwrap_or((i + 1) as u32),
                    title: sp
                        .get("title")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .unwrap_or_else(|| format!("Tree {}", i + 1)),
                    tree_version: sp
                        .get("treeVersion")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("1_0")
                        .to_string(),
                    node_count: sp
                        .get("nodeCount")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as usize)
                        .or_else(|| {
                            sp.get("nodes")
                                .and_then(|v| v.as_array())
                                .map(|a| a.len())
                        })
                        .unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default();

    let active_skill_set_id = bundle
        .get("activeSkillSetId")
        .map(json_id_to_string)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "1".to_string());
    let skill_sets: Vec<StarterStageSkillSetInfo> = bundle
        .get("skillSets")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(i, ss)| {
                    let id = ss
                        .get("id")
                        .map(json_id_to_string)
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| (i + 1).to_string());
                    let title = ss
                        .get("title")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .unwrap_or_else(|| format!("Skill Set {}", id));
                    let count = ss
                        .get("skills")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0);
                    StarterStageSkillSetInfo {
                        id,
                        title,
                        skill_count: count,
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let active_item_set_id = bundle
        .get("activeItemSetId")
        .map(json_id_to_string)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "1".to_string());
    let item_sets: Vec<StarterStageItemSetInfo> = bundle
        .get("itemSets")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(i, is)| {
                    let id = is
                        .get("id")
                        .map(json_id_to_string)
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| (i + 1).to_string());
                    let title = is
                        .get("title")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                        .unwrap_or_else(|| format!("Item Set {}", id));
                    let count = is
                        .get("items")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0);
                    let anoint = is
                        .get("anoint")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from);
                    StarterStageItemSetInfo {
                        id,
                        title,
                        item_count: count,
                        anoint,
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let anoint = bundle
        .get("targetAnoint")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| item_sets.iter().find_map(|is| is.anoint.clone()));

    let main_skills = if !entry.main_skills.is_empty() {
        entry.main_skills.clone()
    } else {
        bundle
            .get("skills")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|sk| {
                        sk.get("gems")
                            .and_then(|g| g.as_array())
                            .and_then(|ga| ga.first())
                            .and_then(|g| g.get("name"))
                            .and_then(|n| n.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                    })
                    .take(3)
                    .collect()
            })
            .unwrap_or_default()
    };

    let has_multi_stage = specs.len() > 1 || skill_sets.len() > 1 || item_sets.len() > 1;

    StarterBuildSummary {
        id: entry.id.clone(),
        name: entry.name.clone(),
        class_name: entry.class_name.clone(),
        ascendancy_name: entry.ascendancy_name.clone(),
        archetype: entry.archetype.clone(),
        tags: entry.tags.clone(),
        difficulty: entry.difficulty.clone(),
        budget_tier: entry.budget_tier.clone(),
        main_skills,
        summary: entry.summary.clone(),
        guide_pack_id: entry.guide_pack_id.clone(),
        level,
        tree_version,
        node_count,
        skill_count,
        item_count,
        anoint,
        has_multi_stage,
        stages: StarterBuildStages {
            active_spec_index,
            specs,
            active_skill_set_id,
            skill_sets,
            active_item_set_id,
            item_sets,
        },
        payload: None,
    }
}

static STARTER_CATALOG: Lazy<LoadedStarterCatalog> = Lazy::new(|| {
    let catalog: StarterBuildCatalog = serde_json::from_str(STARTER_CATALOG_JSON)
        .expect("Embedded starter_builds_1_0.json must be valid StarterBuildCatalog JSON");

    let mut class_set = BTreeSet::new();
    let mut archetype_set = BTreeSet::new();
    let mut summaries = Vec::with_capacity(catalog.builds.len());

    for entry in &catalog.builds {
        if !entry.class_name.trim().is_empty() {
            class_set.insert(entry.class_name.trim().to_string());
        }
        if !entry.archetype.trim().is_empty() {
            archetype_set.insert(entry.archetype.trim().to_string());
        }
        summaries.push(build_summary_from_entry(entry));
    }

    LoadedStarterCatalog {
        catalog,
        summaries,
        classes: class_set.into_iter().collect(),
        archetypes: archetype_set.into_iter().collect(),
    }
});

fn summary_matches_query(summary: &StarterBuildSummary, tokens: &[String]) -> bool {
    if tokens.is_empty() {
        return true;
    }
    let mut haystack = String::with_capacity(512);
    for field in [
        summary.id.as_str(),
        summary.name.as_str(),
        summary.class_name.as_str(),
        summary.ascendancy_name.as_str(),
        summary.archetype.as_str(),
        summary.difficulty.as_str(),
        summary.budget_tier.as_str(),
        summary.summary.as_str(),
    ] {
        haystack.push_str(&field.to_ascii_lowercase());
        haystack.push(' ');
    }
    if let Some(ref an) = summary.anoint {
        haystack.push_str(&an.to_ascii_lowercase());
        haystack.push(' ');
    }
    for t in &summary.tags {
        haystack.push_str(&t.to_ascii_lowercase());
        haystack.push(' ');
    }
    for sk in &summary.main_skills {
        haystack.push_str(&sk.to_ascii_lowercase());
        haystack.push(' ');
    }
    for sp in &summary.stages.specs {
        haystack.push_str(&sp.title.to_ascii_lowercase());
        haystack.push(' ');
    }
    tokens.iter().all(|tok| haystack.contains(tok.as_str()))
}

/// Lists curated PoE 2 1.0 starter builds with optional class, archetype, and search filters.
pub fn list_starter_builds(
    class_filter: Option<&str>,
    archetype_filter: Option<&str>,
    query: Option<&str>,
    include_payload: bool,
) -> Value {
    let loaded = Lazy::force(&STARTER_CATALOG);

    let cls_needle = class_filter
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));
    let arch_needle = archetype_filter
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(|s| s.to_ascii_lowercase());
    let query_tokens: Vec<String> = query
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.split_whitespace()
                .map(|w| w.to_ascii_lowercase())
                .filter(|w| !w.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let mut filtered: Vec<StarterBuildSummary> = Vec::new();
    for (idx, summary) in loaded.summaries.iter().enumerate() {
        if let Some(cls) = cls_needle {
            if !summary.class_name.eq_ignore_ascii_case(cls)
                && !summary.ascendancy_name.eq_ignore_ascii_case(cls)
            {
                continue;
            }
        }
        if let Some(ref arch) = arch_needle {
            if !summary.archetype.to_ascii_lowercase().contains(arch.as_str()) {
                continue;
            }
        }
        if !summary_matches_query(summary, &query_tokens) {
            continue;
        }
        let mut item = summary.clone();
        if include_payload {
            item.payload = loaded.catalog.builds.get(idx).map(|e| e.payload.clone());
        }
        filtered.push(item);
    }

    json!({
        "ok": true,
        "schemaVersion": loaded.catalog.schema_version,
        "gameVersion": loaded.catalog.game_version,
        "totalCount": loaded.catalog.builds.len(),
        "count": filtered.len(),
        "classes": loaded.classes,
        "archetypes": loaded.archetypes,
        "builds": filtered,
    })
}

/// Looks up a single curated PoE 2 1.0 starter build entry by its canonical ID.
pub fn get_starter_build(id: &str) -> Option<&'static StarterBuildEntry> {
    let needle = id.trim();
    if needle.is_empty() {
        return None;
    }
    let loaded = Lazy::force(&STARTER_CATALOG);
    loaded
        .catalog
        .builds
        .iter()
        .find(|entry| entry.id.eq_ignore_ascii_case(needle))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn contains_emoji(text: &str) -> bool {
        text.chars().any(|c| {
            matches!(
                c as u32,
                0x1F300..=0x1FAFF
                    | 0x2600..=0x27BF
                    | 0xFE0F
                    | 0x200D
                    | 0x23E9..=0x23FA
            )
        })
    }

    #[test]
    fn curated_catalog_covers_all_10_poe2_1_0_classes_decodes_cleanly_and_has_zero_emojis() {
        assert!(
            !contains_emoji(STARTER_CATALOG_JSON),
            "starter_builds_1_0.json MUST contain zero emojis"
        );

        let all = list_starter_builds(None, None, None, false);
        assert_eq!(all["ok"], true);
        assert_eq!(all["gameVersion"], "1.0");
        assert_eq!(all["totalCount"], 30);
        assert_eq!(all["count"], 30);

        let builds = all["builds"].as_array().expect("builds array");
        assert_eq!(builds.len(), 30);

        let required_classes = [
            "Ranger",
            "Huntress",
            "Warrior",
            "Duelist",
            "Mercenary",
            "Druid",
            "Witch",
            "Sorceress",
            "Shadow",
            "Monk",
        ];
        let mut seen_classes = HashSet::new();
        let mut seen_ids = HashSet::new();

        for b in builds {
            let id = b["id"].as_str().expect("id");
            assert!(seen_ids.insert(id.to_string()), "Duplicate starter id: {id}");
            assert!(
                b.get("payload").is_none(),
                "includePayload=false must omit payload for {id}"
            );

            let class_name = b["className"].as_str().expect("className");
            seen_classes.insert(class_name.to_string());

            let summary_txt = b["summary"].as_str().unwrap_or("");
            assert!(!summary_txt.is_empty(), "Missing summary for {id}");
            assert!(!contains_emoji(summary_txt), "Emoji found in summary for {id}");

            let entry = get_starter_build(id).unwrap_or_else(|| panic!("Missing entry {id}"));
            let bundle = crate::pob::extract_target_bundle_from_share_code_sync(&entry.payload);
            assert_eq!(
                bundle["ok"], true,
                "Starter build {id} failed sync PoB2 decode"
            );
            let nodes = bundle["nodes"]
                .as_array()
                .unwrap_or_else(|| panic!("Missing nodes array for {id}"));
            assert!(!nodes.is_empty(), "Starter build {id} must have non-empty nodes");
            let skills = bundle["skills"]
                .as_array()
                .unwrap_or_else(|| panic!("Missing skills array for {id}"));
            assert!(!skills.is_empty(), "Starter build {id} must have non-empty skills");

            assert!(
                b["nodeCount"].as_u64().unwrap_or(0) > 0,
                "Precomputed nodeCount must be > 0 for {id}"
            );
            assert!(
                b["level"].as_i64().unwrap_or(0) > 0,
                "Precomputed level must be > 0 for {id}"
            );
        }

        for req in required_classes {
            assert!(
                seen_classes.contains(req),
                "Catalog missing required PoE 2 1.0 base class: {req}"
            );
        }

        // Verify Mercenary Gemling attaches the bundled ARC Overdrive guide pack
        let merc = get_starter_build("mercenary_gemling_crossbow").expect("merc starter");
        assert_eq!(
            merc.guide_pack_id.as_deref(),
            Some("arc_overdrive_v2_gemling")
        );

        // Verify Duelist & Shadow multi-stage builds expose >= 3 specs and >= 3 skill sets
        for multi_id in ["duelist_knight_eviscerate", "shadow_assassin_eclipse_blade"] {
            let item = builds
                .iter()
                .find(|b| b["id"].as_str() == Some(multi_id))
                .unwrap_or_else(|| panic!("Missing multi-stage starter {multi_id}"));
            assert_eq!(item["hasMultiStage"], true, "{multi_id} must be multi-stage");
            let specs = item["stages"]["specs"].as_array().expect("stages.specs");
            assert!(
                specs.len() >= 3,
                "{multi_id} expected >= 3 specs, got {}",
                specs.len()
            );
            let skill_sets = item["stages"]["skillSets"]
                .as_array()
                .expect("stages.skillSets");
            assert!(
                skill_sets.len() >= 3,
                "{multi_id} expected >= 3 skillSets, got {}",
                skill_sets.len()
            );
        }

        // Verify class / archetype / search filtering and includePayload=true
        let witch_only = list_starter_builds(Some("Witch"), None, None, false);
        assert_eq!(witch_only["count"], 4);
        assert_eq!(witch_only["totalCount"], 30);

        let query_duelist = list_starter_builds(None, None, Some("eviscerate"), true);
        assert_eq!(query_duelist["count"], 2);
        assert_eq!(
            query_duelist["builds"][0]["id"],
            "duelist_knight_eviscerate"
        );
        assert_eq!(
            query_duelist["builds"][1]["id"],
            "duelist_maa_eviscerate"
        );
        assert!(query_duelist["builds"][0]["payload"]
            .as_str()
            .map(|p| !p.is_empty())
            .unwrap_or(false));
    }

    #[test]
    fn starter_catalog_guide_links_resolve_to_bundled_packs_and_lich_excludes_event_horizon() {
        let loaded = Lazy::force(&STARTER_CATALOG);
        let mut linked_ids = HashSet::new();
        for entry in &loaded.catalog.builds {
            if let Some(ref gid) = entry.guide_pack_id {
                assert!(
                    crate::guide_pack::GuideRegistry::is_bundled_id(gid),
                    "Starter build '{}' references guidePackId '{}' which is NOT a bundled guide ID",
                    entry.id,
                    gid
                );
                linked_ids.insert(gid.as_str());
            }
        }
        // Permanent invariant: EVERY bundled guide in BUNDLED_GUIDE_ENTRIES must be discoverable in the Build Browser!
        for (bundled_id, _) in crate::guide_pack::BUNDLED_GUIDE_ENTRIES {
            assert!(
                linked_ids.contains(*bundled_id),
                "Bundled guide '{}' is missing from starter_builds_1_0.json (Build Browser)!",
                bundled_id
            );
        }
        assert_eq!(
            linked_ids.len(),
            crate::guide_pack::BUNDLED_GUIDE_ENTRIES.len(),
            "Expected 100% of bundled guides to be linked from starter catalog"
        );

        // CRITICAL FIX verification: witch_lich_chaos_dot MUST NOT contain node 52191 (Event Horizon)!
        let lich = get_starter_build("witch_lich_chaos_dot").expect("witch_lich_chaos_dot");
        assert_eq!(
            lich.guide_pack_id.as_deref(),
            Some("oops_lich_ed_contagion_1_0")
        );
        let lich_bundle = crate::pob::extract_target_bundle_from_share_code_sync(&lich.payload);
        assert_eq!(lich_bundle["ok"], true);
        let lich_nodes = lich_bundle["nodes"].as_array().expect("lich nodes");
        assert!(
            !lich_nodes.iter().any(|n| n.as_str() == Some("52191")),
            "witch_lich_chaos_dot MUST NOT allocate node 52191 (Event Horizon)!"
        );

        // Verify upgraded Shaman + 3 new team starters
        let shaman = get_starter_build("druid_shaman_talisman").expect("druid_shaman_talisman");
        assert_eq!(
            shaman.guide_pack_id.as_deref(),
            Some("kyle_shaman_rampage_bear_100div")
        );
        let shaman_bundle = crate::pob::extract_target_bundle_from_share_code_sync(&shaman.payload);
        let shaman_gem_count: usize = shaman_bundle["skills"]
            .as_array()
            .expect("shaman skills")
            .iter()
            .map(|sg| sg["gems"].as_array().map(|g| g.len()).unwrap_or(0))
            .sum();
        assert!(
            shaman_gem_count >= 30,
            "druid_shaman_talisman must use full 38-gem Lv95 Shaman setup, got {shaman_gem_count} gems"
        );

        for (sid, expected_gid) in [
            (
                "duelist_maa_cyclone_sandblast",
                "kyle_duelist_cyclone_sandblast_100div",
            ),
            ("duelist_maa_eviscerate", "duelist_maa_eviscerate_1_0"),
            ("mercenary_gemling_arc_v3", "arc_overdrive_v3_gemling"),
            (
                "duelist_knight_summon_squire",
                "kyle_knight_summon_squire_1_0_1",
            ),
            (
                "huntress_ritualist_gloomform_procession",
                "kyle_ritualist_gloomform_procession_1_0_1",
            ),
            (
                "shadow_infiltrator_whirling_necrotic",
                "oops_infiltrator_whirling_necrotic_1_0_1",
            ),
        ] {
            let entry = get_starter_build(sid).unwrap_or_else(|| panic!("Missing starter {sid}"));
            assert_eq!(entry.guide_pack_id.as_deref(), Some(expected_gid));
            let bundle = crate::pob::extract_target_bundle_from_share_code_sync(&entry.payload);
            assert_eq!(bundle["ok"], true, "Starter {sid} failed PoB2 decode");
            assert!(
                !bundle["nodes"].as_array().unwrap().is_empty(),
                "Starter {sid} must have nodes"
            );
            assert!(
                !bundle["skills"].as_array().unwrap().is_empty(),
                "Starter {sid} must have skills"
            );
        }
    }
}
