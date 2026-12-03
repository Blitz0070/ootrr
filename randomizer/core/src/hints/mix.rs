//! What the gossip stones say. A seed's 40 stones share a mix of hints:
//! - Way of the Hero: an area that holds an item the playthrough needs (two stones each).
//! - Foolish: an area whose shuffled locations hold nothing the logic values (two stones each).
//! - Items: where an important item lies (a few get two stones).
//! - Junk: where a junk item lies, so an item hint is not always good news.
//! - Jokes: useless lines (crate::hints::jokes).
//!
//! No hint is told by more than COPIES stones, unless the seed has too little to say to fill them all.

use std::collections::{BTreeMap as BM, BTreeSet as BS};

use super::{area_of, candidates, item_text, sentence, Hint, LABEL, MINOR, SKIP};
use crate::rng::Rng;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::world::{LocId, Placement, World};

/// The most stones that tell the same hint.
pub const COPIES: usize = 2;
/// Way of the Hero areas, two stones each.
pub const HERO: usize = 4;
/// Foolish areas, two stones each.
pub const FOOL: usize = 3;
/// Important item hints; the first DOUBLED of them get two stones.
pub const ITEMS: usize = 8;
pub const DOUBLED: usize = 3;
/// Junk item hints, one stone each.
pub const JUNK: usize = 4;
/// Jokes, one stone each.
pub const JOKES: usize = 4;
/// A foolish area needs at least this many shuffled locations, or the hint says next to nothing.
pub const FOOL_SPOTS: usize = 2;

/// Dungeon items that only open their own dungeon. Needed in their own dungeon they do not make it
/// a Way of the Hero area (the dungeon's real prize does); needed elsewhere they do.
pub const LOCAL: [&str; 9] = [
    "SmallKey",
    "BossKey",
    "GanonBossKey",
    "SmallKeyRing",
    "SilverRupee",
    "HideoutSmallKey",
    "HideoutSmallKeyRing",
    "TCGSmallKey",
    "TCGSmallKeyRing",
];
/// The item kinds a junk hint may name.
pub const JUNK_KINDS: [&str; 3] = ["Item", "Refill", "Drop"];
pub const NOT_JUNK: [&str; 4] = ["Nothing", "Fairy Drop", "Sold Out", "Business Scrub Seed"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Item(Hint),
    Hero(String),
    Fool(String),
    Joke(&'static str),
}

impl Said {
    pub fn text(&self) -> String {
        match self {
            Said::Item(h) => sentence(h),
            Said::Hero(p) => format!("They say that {p} is on the way of the hero."),
            Said::Fool(p) => format!("They say that clearing {p} is a foolish choice."),
            Said::Joke(t) => t.to_string(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Areas {
    pub hero: Vec<String>,
    pub fool: Vec<String>,
}

/// Whether an item is worth going to an area for. An unknown item (another player's) counts.
pub fn valuable(d: &Data, item: &str) -> bool {
    d.item(item).is_none_or(|i| i.adv && !SKIP.contains(&i.kind.as_str()) && !MINOR.contains(&item))
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether a required item makes the area that holds it a Way of the Hero area.
pub fn leads(d: &Data, item: &str, place: &str) -> bool {
    let Some(i) = d.item(item) else {
        return true;
    };
    match i.kind.as_str() {
        "Map" | "Compass" | "Token" => false,
        k if LOCAL.contains(&k) => i.dungeon.as_deref().is_some_and(|dn| {
            let dn: String = norm(dn);
            // Ganon's Castle keys open doors in Ganon's Castle and Ganon's Tower.
            let dn: &str = if dn == "ganonscastle" { "ganons" } else { &dn };
            !norm(place).contains(dn)
        }),
        _ => true,
    }
}

#[derive(Default)]
struct Tally {
    shuffled: usize,
    valuable: bool,
    hero: bool,
}

/// Way of the Hero and foolish areas, from the seed's own playthrough. A seed the logic cannot beat
/// on its own (an Archipelago slot) has neither.
pub fn areas(d: &Data, seed: &SeedFile) -> Areas {
    let Ok((w, place)) = crate::slice::starts::rebuild(d, seed) else {
        return Areas::default();
    };
    let Ok(sp) = crate::spoiler::playthrough(&w, &place) else {
        return Areas::default();
    };
    let required: BS<LocId> = sp.required.into_iter().collect();
    sort_areas(d, seed, &w, &place, &required)
}

pub fn sort_areas(d: &Data, seed: &SeedFile, w: &World, place: &Placement, required: &BS<LocId>) -> Areas {
    let mut by: BM<String, Tally> = BM::new();
    let mut covered: BS<&str> = BS::new();
    for &l in &w.real {
        let name: &str = &w.locs[l].name;
        let Some(area) = area_of(d, name) else {
            continue;
        };
        covered.insert(name);
        let t: &mut Tally = by.entry(area.clone()).or_default();
        if seed.placements.contains_key(name) {
            t.shuffled += 1;
        }
        let Some(item) = seed.placements.get(name).cloned().or_else(|| place.get(l).map(|i| w.items.names[i].clone())) else {
            continue;
        };
        let need: bool = required.contains(&l);
        t.valuable |= need || valuable(d, &item);
        t.hero |= need && leads(d, &item, &area);
    }
    // Placed locations the logic world does not know still hold what they hold.
    for (name, item) in &seed.placements {
        if covered.contains(name.as_str()) {
            continue;
        }
        if let Some(area) = area_of(d, name) {
            by.entry(area).or_default().valuable |= valuable(d, item);
        }
    }
    Areas {
        hero: by.iter().filter(|(_, t)| t.hero).map(|(a, _)| a.clone()).collect(),
        fool: by.iter().filter(|(_, t)| !t.valuable && t.shuffled >= FOOL_SPOTS).map(|(a, _)| a.clone()).collect(),
    }
}

/// Where the junk items lie.
pub fn junk(d: &Data, seed: &SeedFile) -> Vec<Hint> {
    let mut seen: BS<(String, String)> = BS::new();
    let mut out: Vec<Hint> = Vec::new();
    for (loc, item) in &seed.placements {
        let Some(i) = d.item(item) else {
            continue;
        };
        if i.adv || !JUNK_KINDS.contains(&i.kind.as_str()) || NOT_JUNK.contains(&item.as_str()) || item.starts_with("Buy ") {
            continue;
        }
        let Some(place) = area_of(d, loc) else {
            continue;
        };
        let h: Hint = Hint { item: item_text(item), place };
        if seen.insert((h.item.clone(), h.place.clone())) {
            out.push(h);
        }
    }
    out
}

/// Shuffled, with one hint per item first, so the stones name many different items.
pub fn varied(mut v: Vec<Hint>, rng: &mut Rng) -> Vec<Hint> {
    rng.shuffle(&mut v);
    let mut seen: BS<String> = BS::new();
    let (first, rest): (Vec<Hint>, Vec<Hint>) = v.into_iter().partition(|h| seen.insert(h.item.clone()));
    first.into_iter().chain(rest).collect()
}

struct Plan {
    rows: Vec<(Said, usize)>,
    room: usize,
}

impl Plan {
    fn add(&mut self, s: Said, copies: usize) {
        let n: usize = copies.min(self.room);
        if n > 0 {
            self.room -= n;
            self.rows.push((s, n));
        }
    }
}

/// The hints for `slots` stones, in a shuffled order.
pub fn mix(slots: usize, rng: &mut Rng, areas: Areas, items: Vec<Hint>, junk: Vec<Hint>) -> Vec<Said> {
    if slots == 0 {
        return Vec::new();
    }
    let (mut hero, mut fool): (Vec<String>, Vec<String>) = (areas.hero, areas.fool);
    rng.shuffle(&mut hero);
    rng.shuffle(&mut fool);
    let mut jokes: Vec<&'static str> = super::jokes::LINES.to_vec();
    rng.shuffle(&mut jokes);
    let mut hero = hero.into_iter().map(Said::Hero);
    let mut fool = fool.into_iter().map(Said::Fool);
    let mut items = items.into_iter().map(Said::Item);
    let mut junk = junk.into_iter().map(Said::Item);
    let mut jokes = jokes.into_iter().map(Said::Joke);
    let mut p: Plan = Plan { rows: Vec::new(), room: slots };
    for s in hero.by_ref().take(HERO) {
        p.add(s, COPIES);
    }
    for s in fool.by_ref().take(FOOL) {
        p.add(s, COPIES);
    }
    for (n, s) in items.by_ref().take(ITEMS).enumerate() {
        p.add(s, if n < DOUBLED { COPIES } else { 1 });
    }
    for s in junk.by_ref().take(JUNK) {
        p.add(s, 1);
    }
    for s in jokes.by_ref().take(JOKES) {
        p.add(s, 1);
    }
    // Top up in turns, so no kind takes every spare stone.
    while p.room > 0 {
        let mut any: bool = false;
        let mut turn = |s: Option<Said>, copies: usize, p: &mut Plan| {
            if let Some(s) = s {
                any = true;
                p.add(s, copies);
            }
        };
        turn(hero.next(), COPIES, &mut p);
        turn(fool.next(), COPIES, &mut p);
        turn(junk.next(), 1, &mut p);
        turn(jokes.next(), 1, &mut p);
        turn(items.next(), 1, &mut p);
        if !any {
            break;
        }
    }
    // Every hint is told: give the single ones a second stone.
    for r in p.rows.iter_mut() {
        if p.room == 0 {
            break;
        }
        if r.1 < COPIES {
            r.1 += 1;
            p.room -= 1;
        }
    }
    let mut out: Vec<Said> = p.rows.iter().flat_map(|(s, n)| std::iter::repeat_n(s.clone(), *n)).collect();
    // Only a seed with almost nothing to say gets here.
    let told: usize = out.len();
    while told > 0 && out.len() < slots {
        let s: Said = out[out.len() % told].clone();
        out.push(s);
    }
    rng.shuffle(&mut out);
    out
}

pub fn pick(d: &Data, seed: &SeedFile, slots: usize) -> Vec<Said> {
    if slots == 0 {
        return Vec::new();
    }
    let mut rng: Rng = Rng::from_text(&format!("{}/hints", seed.seed));
    let items: Vec<Hint> = varied(candidates(d, seed), &mut rng);
    let junk: Vec<Hint> = varied(junk(d, seed), &mut rng);
    mix(slots, &mut rng, areas(d, seed), items, junk)
}

/// The area a stone stands in: GOSSIP_KOKIRI_FOREST_01 -> KOKIRI_FOREST.
pub fn stone_area(label: &str) -> &str {
    let l: &str = label.strip_prefix(LABEL).unwrap_or(label);
    l.rsplit_once('_').map(|(a, _)| a).unwrap_or(l)
}

/// One hint per label, moved so two copies of a hint never stand in the same area. The order only
/// depends on the labels and the hints, so every language gets the same stones.
pub fn spread(labels: &[String], hints: &[Said]) -> Vec<Said> {
    if hints.is_empty() {
        return Vec::new();
    }
    let mut hs: Vec<Said> = hints.iter().cycle().take(labels.len()).cloned().collect();
    let n: usize = hs.len();
    let clash = |hs: &[Said], i: usize| (0..n).any(|k| k != i && hs[k] == hs[i] && stone_area(&labels[k]) == stone_area(&labels[i]));
    for i in 0..n {
        if !clash(&hs, i) {
            continue;
        }
        for j in 0..n {
            if hs[j] == hs[i] {
                continue;
            }
            hs.swap(i, j);
            if !clash(&hs, i) && !clash(&hs, j) {
                break;
            }
            hs.swap(i, j);
        }
    }
    hs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hints::markup;

    fn hint(item: &str, place: &str) -> Hint {
        Hint { item: item.to_string(), place: place.to_string() }
    }

    fn most(v: &[Said]) -> usize {
        v.iter().map(|s| v.iter().filter(|x| *x == s).count()).max().unwrap_or(0)
    }

    fn plenty() -> (Areas, Vec<Hint>, Vec<Hint>) {
        let areas: Areas = Areas {
            hero: (0..8).map(|n| format!("Hero {n}")).collect(),
            fool: (0..8).map(|n| format!("Fool {n}")).collect(),
        };
        let items: Vec<Hint> = (0..30).map(|n| hint(&format!("the Item {n}"), "Kokiri Forest")).collect();
        let junk: Vec<Hint> = (0..30).map(|n| hint(&format!("the Junk {n}"), "Lake Hylia")).collect();
        (areas, items, junk)
    }

    #[test]
    fn forty_stones_hold_every_kind_and_no_hint_more_than_twice() {
        let (areas, items, junk) = plenty();
        let v: Vec<Said> = mix(40, &mut Rng::from_text("mix"), areas, items, junk);
        assert_eq!(v.len(), 40);
        assert!(most(&v) <= COPIES);
        let count = |f: fn(&Said) -> bool| v.iter().filter(|s| f(s)).count();
        let hero: usize = count(|s| matches!(s, Said::Hero(_)));
        let fool: usize = count(|s| matches!(s, Said::Fool(_)));
        let items: usize = count(|s| matches!(s, Said::Item(h) if h.item.contains("Item")));
        let junk: usize = count(|s| matches!(s, Said::Item(h) if h.item.contains("Junk")));
        let jokes: usize = count(|s| matches!(s, Said::Joke(_)));
        assert!(hero >= HERO * COPIES && fool >= FOOL * COPIES, "{hero} {fool}");
        assert!(items <= 15, "item hints are a minority: {items}");
        assert!(junk >= JUNK && jokes >= JOKES, "{junk} {jokes}");
        assert!(v.iter().any(|s| matches!(s, Said::Hero(_))) && v.iter().filter(|s| matches!(s, Said::Hero(_))).all(|s| v.iter().filter(|x| *x == s).count() == COPIES));
    }

    #[test]
    fn a_seed_with_nothing_to_hint_still_fills_every_stone() {
        let v: Vec<Said> = mix(40, &mut Rng::from_text("empty"), Areas::default(), Vec::new(), Vec::new());
        assert_eq!(v.len(), 40);
        assert!(most(&v) <= COPIES);
        assert!(v.iter().all(|s| matches!(s, Said::Joke(_))));
    }

    #[test]
    fn the_mix_follows_the_seed() {
        let (a, i, j) = plenty();
        let one: Vec<Said> = mix(40, &mut Rng::from_text("same"), a.clone(), i.clone(), j.clone());
        assert_eq!(one, mix(40, &mut Rng::from_text("same"), a.clone(), i.clone(), j.clone()));
        assert_ne!(one, mix(40, &mut Rng::from_text("other"), a, i, j));
    }

    #[test]
    fn every_joke_fits_a_stone_and_the_classics_are_there() {
        for t in super::super::jokes::LINES {
            assert!(markup(t).is_ok(), "{t}");
        }
        let all: BS<&str> = super::super::jokes::LINES.into_iter().collect();
        assert_eq!(all.len(), super::super::jokes::LINES.len(), "a joke is listed twice");
        assert!(all.contains("Behind you."));
        assert!(all.iter().any(|t| t.contains("Hookshot Storage")));
    }

    #[test]
    fn hero_and_foolish_lines_read_well_and_fit() {
        assert_eq!(Said::Hero("the Lost Woods".to_string()).text(), "They say that the Lost Woods is on the way of the hero.");
        assert_eq!(Said::Fool("Kokiri Forest".to_string()).text(), "They say that clearing Kokiri Forest is a foolish choice.");
        assert!(markup(&Said::Fool("the area outside Ganon's Castle".to_string()).text()).is_ok());
    }

    #[test]
    fn copies_never_share_an_area() {
        let labels: Vec<String> = ["GOSSIP_KOKIRI_FOREST_01", "GOSSIP_KOKIRI_FOREST_02", "GOSSIP_LAKE_HYLIA_01", "GOSSIP_LAKE_HYLIA_02", "GOSSIP_GRAVEYARD_01"].map(String::from).to_vec();
        let x: Said = Said::Hero("X".to_string());
        let y: Said = Said::Hero("Y".to_string());
        let z: Said = Said::Joke("Behind you.");
        let hs: Vec<Said> = spread(&labels, &[x.clone(), x.clone(), y.clone(), y.clone(), z]);
        assert_eq!(hs.len(), labels.len());
        for i in 0..hs.len() {
            for k in 0..hs.len() {
                if i != k && hs[i] == hs[k] {
                    assert_ne!(stone_area(&labels[i]), stone_area(&labels[k]), "{hs:?}");
                }
            }
        }
        assert_eq!(stone_area("GOSSIP_KOKIRI_FOREST_01"), "KOKIRI_FOREST");
        assert_eq!(hs.iter().filter(|s| **s == x).count(), 2);
    }

    #[test]
    fn own_dungeon_keys_do_not_make_a_hero_area() {
        let d: Data = Data::load().unwrap();
        let key: &str = d.items.iter().find(|i| i.kind == "SmallKey" && i.dungeon.as_deref() == Some("Forest Temple")).map(|i| i.name.as_str()).unwrap();
        assert!(!leads(&d, key, "the Forest Temple"));
        assert!(leads(&d, key, "Kokiri Forest"));
        assert!(leads(&d, "Progressive Hookshot", "the Forest Temple"));
        assert!(!valuable(&d, "Rupees (5)"));
        assert!(valuable(&d, "Progressive Hookshot"));
    }

    #[test]
    fn a_seed_names_hero_and_foolish_areas_that_match_its_playthrough() {
        use crate::settings::Settings;
        use crate::slice::generate::{generate_data, GenOpts};
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set("shuffle_chests", crate::settings::Value::s("all")).unwrap();
        let g = generate_data(&d, &s, "gossip mix", &GenOpts::default()).unwrap();
        let seed: SeedFile = SeedFile::parse(&g.seed_file.to_text()).unwrap();
        let (w, place) = crate::slice::starts::rebuild(&d, &seed).unwrap();
        let sp = crate::spoiler::playthrough(&w, &place).unwrap();
        let a: Areas = areas(&d, &seed);
        assert!(!a.hero.is_empty(), "a beatable seed has a way of the hero");
        for h in &a.hero {
            assert!(sp.required.iter().any(|l| area_of(&d, &w.locs[*l].name).as_deref() == Some(h.as_str())), "{h}");
            assert!(!a.fool.contains(h), "{h} is both");
        }
        for f in &a.fool {
            for (loc, item) in &seed.placements {
                if area_of(&d, loc).as_deref() == Some(f.as_str()) {
                    assert!(!valuable(&d, item), "{f} is foolish but {loc} holds {item}");
                }
            }
        }
        let v: Vec<Said> = pick(&d, &seed, 40);
        assert_eq!(v.len(), 40);
        assert!(most(&v) <= COPIES);
        for s in &v {
            assert!(markup(&s.text()).is_ok(), "{}", s.text());
        }
        let shown: Vec<String> = v.iter().map(Said::text).collect();
        eprintln!("{}", shown.join("\n"));
    }
}
