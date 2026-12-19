use crate::state::AppRuntime;
use base64::engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::Utc;
use flate2::read::{DeflateDecoder, ZlibDecoder};
use quick_xml::events::Event;
use quick_xml::Reader;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::io::Read;

pub async fn decode_pob2_code(rt: &AppRuntime, raw_input: &str) -> Value {
    let mut s = raw_input.trim().to_string();
    if s.is_empty() {
        return json!({
            "ok": false,
            "error": "Empty input — paste a PoB2 share code, pobb.in link, or PoB2 XML."
        });
    }

    // Optional pobb.in link fetch
    if let Ok(re) = Regex::new(r"^https?://(?:www\.)?pobb\.in/([A-Za-z0-9_-]+)/?$") {
        if let Some(caps) = re.captures(&s) {
            let pob_id = &caps[1];
            let url = format!("https://pobb.in/{}/raw", pob_id);
            match rt
                .http_client
                .get(&url)
                .header("User-Agent", "ARC-Overdrive-Companion/3.0")
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => match resp.text().await {
                    Ok(t) => s = t.trim().to_string(),
                    Err(_) => {
                        return json!({
                            "ok": false,
                            "error": format!("Could not read pobb.in/{}/raw — copy the raw PoB2 code directly.", pob_id)
                        });
                    }
                },
                _ => {
                    return json!({
                        "ok": false,
                        "error": format!("Could not fetch pobb.in/{}/raw — copy the raw PoB2 code directly from Path of Building 2.", pob_id)
                    });
                }
            }
        }
    }

    let xml_text = if s.starts_with('<') {
        s
    } else {
        let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        let bytes = URL_SAFE_NO_PAD
            .decode(compact.trim_end_matches('='))
            .or_else(|_| URL_SAFE.decode(&compact))
            .or_else(|_| {
                let mut std_b64 = compact.replace('-', "+").replace('_', "/");
                while std_b64.len() % 4 != 0 {
                    std_b64.push('=');
                }
                STANDARD.decode(&std_b64)
            });

        let raw_bytes = match bytes {
            Ok(b) if b.len() >= 4 => b,
            Ok(_) => return json!({ "ok": false, "error": "PoB2 code is too short." }),
            Err(e) => return json!({ "ok": false, "error": format!("Invalid Base64 in PoB2 code: {}", e) }),
        };

        // Try RFC 1950 zlib first, then raw deflate fallback
        let mut out = String::new();
        let zlib_ok = ZlibDecoder::new(&raw_bytes[..]).read_to_string(&mut out).is_ok() && !out.is_empty();
        if !zlib_ok {
            out.clear();
            let offset = if raw_bytes.len() > 2
                && (raw_bytes[0] & 0x0F) == 8
                && (((raw_bytes[0] as usize) * 256 + (raw_bytes[1] as usize)) % 31) == 0
            {
                2
            } else {
                0
            };
            if let Err(e) = DeflateDecoder::new(&raw_bytes[offset..]).read_to_string(&mut out) {
                return json!({
                    "ok": false,
                    "error": format!("Could not decompress PoB2 code: {}", e)
                });
            }
        }
        out
    };

    // Parse PoB2 XML with quick-xml
    let mut reader = Reader::from_str(&xml_text);
    reader.config_mut().trim_text(true);

    let mut level: i32 = 0;
    let mut class_name = String::new();
    let mut ascend_class_name = String::new();
    let mut active_spec_1based: usize = 1;
    let mut specs: Vec<(String, Vec<String>)> = Vec::new();
    let mut item_count: usize = 0;
    let mut in_tree = false;
    let mut in_items = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let is_start = matches!(reader.read_event_tag_kind_hint(), _);
                let _ = is_start;
                match tag.as_str() {
                    "Build" => {
                        for attr in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(attr.key.as_ref());
                            let v = attr.unescape_value().unwrap_or_default();
                            match k.as_ref() {
                                "level" => level = v.parse::<i32>().unwrap_or(0),
                                "className" => class_name = v.into_owned(),
                                "ascendClassName" => ascend_class_name = v.into_owned(),
                                _ => {}
                            }
                        }
                    }
                    "Tree" => {
                        in_tree = true;
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"activeSpec" {
                                if let Ok(v) = attr.unescape_value() {
                                    active_spec_1based = v.parse::<usize>().unwrap_or(1).max(1);
                                }
                            }
                        }
                    }
                    "Spec" if in_tree => {
                        let mut title = String::new();
                        let mut nodes_str = String::new();
                        for attr in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(attr.key.as_ref());
                            let v = attr.unescape_value().unwrap_or_default();
                            if k == "title" {
                                title = v.into_owned();
                            } else if k == "nodes" {
                                nodes_str = v.into_owned();
                            }
                        }
                        let mut seen = HashSet::new();
                        let nodes: Vec<String> = nodes_str
                            .split(',')
                            .map(|n| n.trim())
                            .filter(|n| !n.is_empty() && n.chars().all(|ch| ch.is_ascii_digit()))
                            .filter(|n| seen.insert(n.to_string()))
                            .map(|n| n.to_string())
                            .collect();
                        specs.push((title, nodes));
                    }
                    "Items" => {
                        in_items = true;
                    }
                    "Item" if in_items => {
                        item_count += 1;
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                match e.name().as_ref() {
                    b"Tree" => in_tree = false,
                    b"Items" => in_items = false,
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return json!({
                    "ok": false,
                    "error": format!("Failed to parse PoB2 XML: {}", e)
                });
            }
            _ => {}
        }
    }

    let chosen = specs
        .get(active_spec_1based.saturating_sub(1))
        .filter(|(_, ns)| !ns.is_empty())
        .or_else(|| specs.iter().max_by_key(|(_, ns)| ns.len()));

    let (spec_title, spec_nodes) = match chosen {
        Some((t, ns)) if !ns.is_empty() => (t.clone(), ns.clone()),
        _ => {
            return json!({
                "ok": false,
                "error": "PoB2 code decoded cleanly, but no allocated passive nodes were found in <Tree><Spec nodes='...'>."
            });
        }
    };

    let name_map = rt.get_node_names();
    let mut resolved_names = Map::new();
    for nk in &spec_nodes {
        if let Some(nm) = name_map.get(nk) {
            resolved_names.insert(nk.clone(), Value::String(nm.clone()));
        }
    }

    json!({
        "ok": true,
        "importedAt": Utc::now().to_rfc3339(),
        "level": level,
        "className": class_name,
        "ascendClassName": ascend_class_name,
        "specTitle": spec_title,
        "nodeCount": spec_nodes.len(),
        "nodes": spec_nodes,
        "nodeNames": Value::Object(resolved_names),
        "itemCount": item_count
    })
}

trait ReaderExt {
    fn read_event_tag_kind_hint(&self) -> bool { true }
}
impl<T> ReaderExt for Reader<T> {}
