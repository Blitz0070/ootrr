use std::collections::BTreeMap as BM;

use super::{painted, Colors};
use crate::byml::{Byml, Node};
use crate::dungeon_credit::{self, DROP};
use crate::dungeon_grant;
use crate::dungeon_packs::{Kind, Pack};
use crate::error::Res;
use crate::gift_keys::Item;
use crate::placement::hash_of;
use crate::progressive::Size;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::edit::Edited;
use crate::slice::treasure::VIEW;

const EVENT: &str = "GetEventName";
const SIZES: [Size; 2] = [Size::Small, Size::Big];

pub type Wrapped = BM<u64, Pack>;

pub fn pack_of(item: Item, dungeon: &'static str) -> Option<Pack> {
    match item {
        Item::Small => Some(Pack { kind: Kind::Small, dungeon }),
        Item::Other(dungeon_grant::Kind::Boss) => Some(Pack { kind: Kind::Boss, dungeon }),
        Item::Other(_) | Item::Soul(_) => None,
    }
}

fn event(p: Pack, size: Size) -> String {
    match p.kind {
        Kind::Small => dungeon_credit::event_name(p.dungeon, size),
        _ => dungeon_grant::event_name(dungeon_grant::Kind::Boss, p.dungeon, size),
    }
}

fn text<'a>(n: &'a Node, k: &str) -> &'a str {
    n.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn owner(kind: Kind, ev: &str) -> Option<Pack> {
    painted(kind).into_iter().map(|(p, _)| p).find(|p| SIZES.iter().any(|s| event(*p, *s) == ev))
}

pub fn chests(y: &mut Byml, c: Colors, wrapped: &Wrapped) -> usize {
    let Some(list) = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()) else {
        return 0;
    };
    let mut n: usize = 0;
    for a in list.iter_mut() {
        let hash: Option<u64> = hash_of(a);
        let Some(d) = a.get_mut("Dynamic") else {
            continue;
        };
        let Some(kind) = [Kind::Small, Kind::Boss].into_iter().find(|k| c.on(*k) && text(d, DROP) == k.vanilla()) else {
            continue;
        };
        let own: Option<Pack> = owner(kind, text(d, EVENT)).or_else(|| hash.and_then(|h| wrapped.get(&h).copied()).filter(|p| p.kind == kind));
        let Some(item) = own.and_then(|p| c.item(p)) else {
            continue;
        };
        if text(d, VIEW) == kind.vanilla() {
            d.set(VIEW, Node::Str(item.clone()));
        }
        d.set(DROP, Node::Str(item));
        n += 1;
    }
    n
}

pub fn maps(edits: &mut [Edited], c: Colors, wrapped: &Wrapped) -> Res<usize> {
    let mut n: usize = 0;
    let wants: Vec<&str> = [Kind::Small, Kind::Boss].into_iter().filter(|k| c.on(*k)).map(|k| k.vanilla()).collect();
    for e in edits.iter_mut() {
        if !wants.iter().any(|w| e.bytes.windows(w.len()).any(|x| x == w.as_bytes())) {
            continue;
        }
        let mut y: Byml = Byml::parse(&e.bytes)?;
        let k: usize = chests(&mut y, c, wrapped);
        if k > 0 {
            e.bytes = y.write()?;
            n += k;
        }
    }
    Ok(n)
}

pub fn given(d: &Data, seed: &SeedFile, c: Colors, loc: &str, actor: &str) -> Option<String> {
    let p: Pack = crate::dungeon_packs::of(d, seed.placements.get(loc)?)?;
    (actor == p.kind.vanilla()).then(|| c.item(p)).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Colors = Colors { small: true, boss: true };

    #[test]
    fn a_soul_is_not_wrapped_as_a_key() {
        assert_eq!(pack_of(Item::Soul("PhantomGanon"), "ForestTemple"), None);
    }

    fn chest(hash: u64, drop: &str, ev: &str, view: Option<&str>) -> Node {
        let mut d: Vec<(String, Node)> = vec![(DROP.to_string(), Node::Str(drop.to_string())), (EVENT.to_string(), Node::Str(ev.to_string()))];
        d.extend(view.map(|v| (VIEW.to_string(), Node::Str(v.to_string()))));
        Node::Map(vec![("Dynamic".to_string(), Node::Map(d)), ("Gyaml".to_string(), Node::Str("Obj_TBox_A_01".to_string())), ("Hash".to_string(), Node::U64(hash))])
    }

    fn scene(list: Vec<Node>) -> Byml {
        Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(list))]), version: 7, big: false }
    }

    fn drops(y: &Byml) -> Vec<String> {
        y.root.get("Actors").and_then(|a| a.as_arr()).unwrap().iter().map(|a| text(a.get("Dynamic").unwrap(), DROP).to_string()).collect()
    }

    fn all() -> Vec<Node> {
        let (small, boss): (&str, &str) = (Kind::Small.vanilla(), Kind::Boss.vanilla());
        vec![
            chest(1, small, "OOTRR_Key_WaterTemple_Small", None),
            chest(2, small, "OOTRR_Key_InsideGanonCastle_Big", None),
            chest(3, boss, "OOTRR_Boss_FireTemple_Big", None),
            chest(4, small, "Story", None),
            chest(5, boss, "ForesetTemple_GetBossKey", None),
            chest(6, "Item_Hookshot", "OOTRR_Key_WaterTemple_Small", None),
            chest(7, small, "Story", Some(small)),
            chest(8, "Item_Dungeon_Map", "OOTRR_Map_FireTemple_Small", None),
        ]
    }

    #[test]
    fn a_chest_shows_the_key_of_the_dungeon_it_credits() {
        let wrapped: Wrapped = [(7, Pack { kind: Kind::Small, dungeon: "BottomOfTheWell" }), (5, Pack { kind: Kind::Small, dungeon: "FireTemple" })].into();
        let mut y: Byml = scene(all());
        assert_eq!(chests(&mut y, ALL, &wrapped), 4);
        assert_eq!(
            drops(&y),
            ["Item_SmallKey_Water", "Item_SmallKey_Ganon", "Item_BossKey_Fire", "Item_Dungeon_SmallKey", "Item_Dungeon_BossKey", "Item_Hookshot", "Item_SmallKey_Well", "Item_Dungeon_Map"]
        );
        let tcg: &Node = &y.root.get("Actors").and_then(|a| a.as_arr()).unwrap()[6];
        assert_eq!(text(tcg.get("Dynamic").unwrap(), VIEW), "Item_SmallKey_Well");
        assert_eq!(chests(&mut y, ALL, &wrapped), 0);
    }

    #[test]
    fn a_kind_that_stays_home_keeps_its_plain_key() {
        let mut y: Byml = scene(all());
        assert_eq!(chests(&mut y, Colors { small: false, boss: true }, &BM::new()), 1);
        assert_eq!(drops(&y)[..3], ["Item_Dungeon_SmallKey", "Item_Dungeon_SmallKey", "Item_BossKey_Fire"]);
        let mut y: Byml = scene(all());
        assert_eq!(chests(&mut y, Colors::default(), &BM::new()), 0);
    }

    #[test]
    fn only_edited_maps_with_a_key_are_rewritten() {
        let edit = |list: Vec<Node>| Edited {
            file: "Banc/Test/a.bcett.byml.zs".to_string(),
            old_len: 0,
            bytes: scene(list).write().unwrap(),
            hits: Vec::new(),
            used: Vec::new(),
            hearts: Vec::new(),
            wraps: Vec::new(),
            touched: Vec::new(),
        };
        let mut es: Vec<Edited> = vec![edit(vec![chest(1, "Item_Hookshot", "x", None)]), edit(all())];
        let before: Vec<u8> = es[0].bytes.clone();
        assert_eq!(maps(&mut es, ALL, &BM::new()).unwrap(), 3);
        assert_eq!(es[0].bytes, before);
        assert_eq!(drops(&Byml::parse(&es[1].bytes).unwrap())[0], "Item_SmallKey_Water");
    }

    #[test]
    fn a_reward_event_gives_the_coloured_key_of_its_seed() {
        let d: Data = Data::load().unwrap();
        let m: BM<String, String> = [("Epona", "Small Key (Water Temple)"), ("Volvagia", "Boss Key (Ganons Castle)"), ("Bongo Bongo", "Map (Fire Temple)")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let s: SeedFile = SeedFile::new("s", &crate::settings::Settings::default(), "g", m).unwrap();
        assert_eq!(given(&d, &s, ALL, "Epona", "Item_Dungeon_SmallKey").as_deref(), Some("Item_SmallKey_Water"));
        assert_eq!(given(&d, &s, ALL, "Volvagia", "Item_Dungeon_BossKey").as_deref(), Some("Item_BossKey_Ganon"));
        assert_eq!(given(&d, &s, ALL, "Volvagia", "Item_Hookshot"), None);
        assert_eq!(given(&d, &s, ALL, "Bongo Bongo", "Item_Dungeon_Map"), None);
        assert_eq!(given(&d, &s, Colors::default(), "Epona", "Item_Dungeon_SmallKey"), None);
        assert_eq!(given(&d, &s, ALL, "Nowhere", "Item_Dungeon_SmallKey"), None);
    }
}
