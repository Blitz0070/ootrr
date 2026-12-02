use std::collections::{BTreeMap as BM, HashSet as HS};

use crate::error::{Error as E, Res};
use crate::logic_items::ItemId;
use crate::logic_json::Json;
use crate::search::{explore, Search};
use crate::settings::model::Setting;
use crate::settings::Settings;
use crate::slice::data::{Data, SEP};
use crate::slice::fill::vanilla_place;
use crate::world::World;

pub const SETTING: &str = "sanity_logic_fix";
pub const NUM: u16 = 212;
pub const LOGIC_KEY: &str = "sanity_logic_fix";
pub const ON: &str = "true";

const COPIES: usize = 120;
const ROOT: &str = "Root";

const BOSSES: [(&str, &str); 8] = [
    ("Queen Gohma Boss Room", "Deku Tree"),
    ("King Dodongo Boss Room", "Dodongos Cavern"),
    ("Barinade Boss Room", "Jabu Jabus Belly"),
    ("Phantom Ganon Boss Room", "Forest Temple"),
    ("Volvagia Boss Room", "Fire Temple"),
    ("Morpha Boss Room", "Water Temple"),
    ("Bongo Bongo Boss Room", "Shadow Temple"),
    ("Twinrova Boss Room", "Spirit Temple"),
];

const TOWER: [&str; 2] = ["Ganons Castle Tower", "Ganons Castle Tower Below Boss"];

const AREAS: [(&[&str], &str); 18] = [
    (&["kokiriforest"], "Bombs and can_play(Song_of_Storms)"),
    (&["lostwoods", "sacredforestmeadow", "hyrulecastle", "deathmountaintrail"], "Bombs"),
    (&["hyrulefield", "lakehylia", "lonlonranch"], "Bombs and can_dive and (is_child or can_use(Hookshot))"),
    (&["market", "zorasdomain", "zoradomain", "hauntedwasteland"], "True"),
    (&["kakarikovillage"], "Bombs and (is_child or can_use(Hookshot))"),
    (&["graveyard"], "Bombs and can_play(Suns_Song) and can_play(Zeldas_Lullaby)"),
    (&["deathmountaincrater"], "Bombs and (is_child or (can_use(Goron_Tunic) and can_use(Hookshot)))"),
    (&["goroncity"], "Bombs and (is_child or can_use(Silver_Gauntlets))"),
    (&["zorasriver"], "Bombs and (is_child or can_use(Hover_Boots))"),
    (&["zorariver"], "Bombs and (is_child or can_use(Hover_Boots))"),
    (&["zorasfountain"], "(is_child and can_dive) or can_use(Iron_Boots)"),
    (&["zorafountain"], "(is_child and can_dive) or can_use(Iron_Boots)"),
    (&["gerudovalley"], "Bombs and ((is_child and can_dive) or (can_use(Megaton_Hammer) and can_use(Hookshot)))"),
    (&["gerudosfortress", "gerudofortress"], "is_adult and can_use(Hookshot) and Gerudo_Membership_Card"),
    (&["thieveshideout"], "is_adult and can_use(Hookshot) and Gerudo_Membership_Card"),
    (&["desertcolossus"], "Bombs and (is_child or can_use(Longshot))"),
    (&["templeoftime", "castlegrounds"], "True"),
    (&["outsideganonscastle"], "True"),
];

pub fn settings() -> Vec<Setting> {
    vec![Setting::toggle(NUM, SETTING, "shuffle", "Temporary Logic Fix", false).tip(
        "Shuffled pots, crates, beehives, rocks and grass are only expected late. In a dungeon, once you can finish that dungeon. Outside, once you can reach that area's grottos (in Kokiri Forest: bombs and the Song of Storms). Untested in game.",
    )]
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> bool {
    match s.flag(SETTING) {
        Ok(v) => v,
        Err(e) => {
            bad.push(e.to_string());
            false
        }
    }
}

pub fn wanted(over: &[(&str, &str)]) -> bool {
    over.iter().any(|(k, v)| *k == LOGIC_KEY && *v == ON)
}

fn flat(a: &str) -> String {
    a.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase()
}

pub fn area_rule(area: &str) -> Option<&'static str> {
    let k: String = flat(area);
    AREAS.iter().find(|(ns, _)| ns.contains(&k.as_str())).map(|(_, r)| *r)
}

fn text<'a>(fields: &'a [(String, Json)], k: &str) -> Option<&'a str> {
    fields.iter().find(|(n, _)| n == k).and_then(|(_, v)| v.as_str())
}

fn dungeon_of(fields: &[(String, Json)]) -> Option<String> {
    let name: &str = text(fields, "region_name").unwrap_or("");
    if let Some(d) = text(fields, "dungeon") {
        return Some(d.to_string());
    }
    if let Some((_, d)) = BOSSES.iter().find(|(r, _)| *r == name) {
        return Some(d.to_string());
    }
    if TOWER.contains(&name) {
        return Some("Ganons Castle".to_string());
    }
    None
}

fn is_chest(d: &Data, name: &str) -> bool {
    d.cat.locs.iter().any(|l| l.name == name && l.kind == "chest") || name.ends_with(" Chest")
}

fn is_boss_room(fields: &[(String, Json)]) -> bool {
    let name: &str = text(fields, "region_name").unwrap_or("");
    BOSSES.iter().any(|(r, _)| *r == name)
}

pub fn reachable(w: &World, d: &Data) -> Res<HS<String>> {
    let mut extra: Vec<ItemId> = Vec::new();
    for i in 0..w.items.len() {
        if !w.items.event[i] {
            extra.extend(std::iter::repeat_n(i as ItemId, COPIES));
        }
    }
    let s: Search = explore(w, &vanilla_place(w, d)?, &extra);
    let mut out: HS<String> = HS::new();
    for (i, l) in w.locs.iter().enumerate() {
        if l.event.is_none() && s.loc_access(i) {
            out.insert(l.name.split(SEP).next().unwrap_or(&l.name).to_string());
        }
    }
    Ok(out)
}


fn event_name(dungeon: &str) -> String {
    format!("Temporary Logic Fix {dungeon} Done")
}

pub fn apply(files: &mut [Json], d: &Data, reach: &HS<String>) -> Res<usize> {
    let mut needs: BM<String, BM<String, Vec<String>>> = BM::new();
    for f in files.iter() {
        let Json::Arr(regions) = f else {
            continue;
        };
        for reg in regions {
            let Json::Obj(fields) = reg else {
                continue;
            };
            if let Some(dn) = dungeon_of(fields) {
                let region: &str = text(fields, "region_name").unwrap_or("");
                let boss: bool = is_boss_room(fields);
                let n: &mut BM<String, Vec<String>> = needs.entry(dn).or_default();
                if let Some(Json::Obj(locs)) = fields.iter().find(|(k, _)| k == "locations").map(|(_, v)| v) {
                    for (ln, lr) in locs {
                        let Some(rule) = lr.as_str() else {
                            continue;
                        };
                        if d.pots.has(ln) || !reach.contains(ln) || !(boss || is_chest(d, ln)) {
                            continue;
                        }
                        n.entry(ln.clone()).or_default().push(format!("at('{region}', ({rule}))"));
                    }
                }
            }
        }
    }
    needs.retain(|_, n| !n.is_empty());
    let evs: Vec<(String, Json)> = needs
        .iter()
        .map(|(dn, n)| {
            let all: Vec<String> = n.values().map(|alts| format!("({})", alts.join(" or "))).collect();
            (event_name(dn), Json::Str(all.join(" and ")))
        })
        .collect();
    let mut rooted: bool = false;
    let mut changed: usize = 0;
    for f in files.iter_mut() {
        let Json::Arr(regions) = f else {
            continue;
        };
        for reg in regions.iter_mut() {
            let Json::Obj(fields) = reg else {
                continue;
            };
            if !rooted && text(fields, "region_name") == Some(ROOT) {
                rooted = true;
                match fields.iter_mut().find(|(k, _)| k == "events") {
                    Some((_, Json::Obj(have))) => have.extend(evs.iter().cloned()),
                    _ => fields.push(("events".to_string(), Json::Obj(evs.clone()))),
                }
            }
            let dn: Option<String> = dungeon_of(fields);
            let Some((_, Json::Obj(locs))) = fields.iter_mut().find(|(k, _)| k == "locations") else {
                continue;
            };
            for (ln, lr) in locs.iter_mut() {
                if !d.pots.has(ln) {
                    continue;
                }
                let Some(rule) = lr.as_str() else {
                    continue;
                };
                let more: Option<String> = match &dn {
                    Some(x) => needs.contains_key(x).then(|| format!("'{}'", event_name(x))),
                    None => d.pots.get(ln).and_then(|l| area_rule(&l.area)).filter(|r| *r != "True").map(|r| r.to_string()),
                };
                if let Some(m) = more {
                    *lr = Json::Str(format!("({rule}) and ({m})"));
                    changed += 1;
                }
            }
        }
    }
    if !rooted {
        return Err(E::Msg(format!("temporary logic fix: no {ROOT} region for the dungeon events")));
    }
    Ok(changed)
}
