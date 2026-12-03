pub mod actor;
pub mod look;
pub mod pickup;
pub mod place;
#[cfg(test)]
mod whole;

use crate::dungeon_packs::{Kind, Pack};
use crate::slice::dungeon_items::Keys;

pub const ITEM_SMALL: &str = "Item_SmallKey_";
pub const ITEM_BOSS: &str = "Item_BossKey_";
pub const HELD: &str = "Obj_HeldKey_";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    pub dungeon: &'static str,
    pub name: &'static str,
    pub code: &'static str,
    pub metal: [u8; 3],
    pub shine: f32,
    pub gem: Option<[f32; 3]>,
}

const SHINE: f32 = 0.8;
const FULL_SHINE: f32 = 1.8;

const fn paint(dungeon: &'static str, name: &'static str, code: &'static str, metal: [u8; 3], gem: Option<[f32; 3]>) -> Paint {
    Paint { dungeon, name, code, metal, shine: SHINE, gem }
}

pub const PAINTS: [Paint; 8] = [
    paint("ForestTemple", "Forest", "For", [44, 158, 66], Some([0.02, 0.72, 0.10])),
    paint("FireTemple", "Fire", "Fir", [190, 18, 30], Some([1.0, 0.03, 0.01])),
    paint("WaterTemple", "Water", "Wat", [38, 104, 222], Some([0.02, 0.22, 1.0])),
    paint("ShadowTemple", "Shadow", "Sha", [104, 42, 168], Some([0.36, 0.03, 0.92])),
    paint("SpiritTemple", "Spirit", "Spi", [200, 92, 4], Some([0.95, 0.22, 0.0])),
    paint("BottomOfTheWell", "Well", "Wel", [190, 154, 236], None),
    paint("GerudoTrainingGround", "Gerudo", "Ger", [228, 166, 40], None),
    Paint { shine: FULL_SHINE, ..paint("InsideGanonCastle", "Ganon", "Gan", [62, 57, 70], Some([0.030, 0.026, 0.036])) },
];

pub fn of(p: Pack) -> Option<&'static Paint> {
    let x: &'static Paint = PAINTS.iter().find(|x| x.dungeon == p.dungeon)?;
    match p.kind {
        Kind::Small => Some(x),
        Kind::Boss => x.gem.is_some().then_some(x),
        Kind::Map | Kind::Compass | Kind::Soul => None,
    }
}

pub fn painted(kind: Kind) -> Vec<(Pack, &'static Paint)> {
    PAINTS.iter().map(|x| Pack { kind, dungeon: x.dungeon }).filter_map(|p| of(p).map(|x| (p, x))).collect()
}

pub fn item_of(p: Pack) -> Option<String> {
    let head: &str = if p.kind == Kind::Small { ITEM_SMALL } else { ITEM_BOSS };
    of(p).map(|x| format!("{head}{}", x.name))
}

pub fn held_of(p: Pack) -> Option<String> {
    (p.kind == Kind::Small).then(|| of(p).map(|x| format!("{HELD}{}", x.name))).flatten()
}

pub fn held_form(item: &str) -> Option<String> {
    painted(Kind::Small).into_iter().find(|(p, _)| item_of(*p).as_deref() == Some(item)).and_then(|(p, _)| held_of(p))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Colors {
    pub small: bool,
    pub boss: bool,
}

impl Colors {
    pub fn new(k: &Keys) -> Colors {
        Colors { small: k.small.roams(), boss: k.boss.roams() || k.ganon.roams() }
    }

    pub fn any(self) -> bool {
        self.small || self.boss
    }

    pub fn on(self, kind: Kind) -> bool {
        match kind {
            Kind::Small => self.small,
            Kind::Boss => self.boss,
            Kind::Map | Kind::Compass | Kind::Soul => false,
        }
    }

    pub fn painted(self) -> Vec<(Pack, &'static Paint)> {
        [Kind::Small, Kind::Boss].into_iter().filter(|k| self.on(*k)).flat_map(painted).collect()
    }

    pub fn item(self, p: Pack) -> Option<String> {
        self.on(p.kind).then(|| item_of(p)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dungeon_credit::{DUNGEONS, KEY_DUNGEONS};
    use crate::slice::data::Data;
    use crate::slice::support::Keep;
    use crate::tex::shift::{lin, oklab};

    #[test]
    fn every_dungeon_key_has_one_paint() {
        let d: Data = Data::load().unwrap();
        assert!(PAINTS.iter().all(|x| DUNGEONS.contains(&x.dungeon)));
        assert!(KEY_DUNGEONS.iter().all(|k| PAINTS.iter().filter(|x| x.dungeon == *k).count() == 1));
        for i in &d.items {
            let Some(p) = crate::dungeon_packs::of_item(i) else { continue };
            assert_eq!(of(p).is_some(), matches!(p.kind, Kind::Small | Kind::Boss), "{}", i.name);
        }
        assert_eq!((painted(Kind::Small).len(), painted(Kind::Boss).len()), (8, 6));
    }

    #[test]
    fn a_soul_is_not_coloured_as_a_key() {
        let p: Pack = Pack { kind: Kind::Soul, dungeon: "ForestTemple" };
        assert!(of(p).is_none());
        assert!(!(Colors { small: true, boss: true }).on(Kind::Soul));
        assert_eq!((Colors { small: true, boss: true }).item(p), None);
    }

    #[test]
    fn the_actor_names_are_short_and_distinct() {
        let mut names: Vec<String> = Vec::new();
        for (p, _) in (Colors { small: true, boss: true }).painted() {
            names.extend(item_of(p));
            names.extend(held_of(p));
        }
        assert_eq!(names.len(), 22);
        assert!(names.iter().all(|n| n.len() <= crate::ap::item::MAX_ACTOR && crate::pickup_pack::is_actor_name(n)), "{names:?}");
        let n: usize = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n);
        assert_eq!(held_form("Item_SmallKey_Gerudo").as_deref(), Some("Obj_HeldKey_Gerudo"));
        assert_eq!(held_form("Item_BossKey_Fire"), None);
        assert_eq!(held_form("Item_Dungeon_SmallKey"), None);
    }

    #[test]
    fn no_two_key_colours_look_alike() {
        for (i, a) in PAINTS.iter().enumerate() {
            for b in &PAINTS[i + 1..] {
                let (x, y): ([f32; 3], [f32; 3]) = (oklab(lin(a.metal)), oklab(lin(b.metal)));
                let gap: f32 = (0..3).map(|k| (x[k] - y[k]).powi(2)).sum::<f32>().sqrt();
                assert!(gap > 0.1, "{} and {} are {gap} apart", a.name, b.name);
                let (Some(x), Some(y)) = (a.gem.map(oklab), b.gem.map(oklab)) else { continue };
                let gap: f32 = (0..3).map(|k| (x[k] - y[k]).powi(2)).sum::<f32>().sqrt();
                assert!(gap > 0.1, "the gems of {} and {} are {gap} apart", a.name, b.name);
            }
        }
    }

    #[test]
    fn keys_are_coloured_only_where_they_can_leave_their_dungeon() {
        let with = |small: Keep, boss: Keep, ganon: Keep| Colors::new(&Keys { small, boss, map: Keep::Anywhere, ganon });
        assert!(!with(Keep::Dungeon, Keep::Dungeon, Keep::Lacs).any());
        assert!(!with(Keep::Vanilla, Keep::Start, Keep::Vanilla).any());
        assert_eq!(with(Keep::Anywhere, Keep::Dungeon, Keep::Dungeon), Colors { small: true, boss: false });
        assert_eq!(with(Keep::Dungeon, Keep::Overworld, Keep::Dungeon), Colors { small: false, boss: true });
        assert_eq!(with(Keep::AnyDungeon, Keep::Dungeon, Keep::Regional), Colors { small: true, boss: true });
        let c: Colors = Colors { small: true, boss: false };
        assert_eq!(c.item(Pack { kind: Kind::Small, dungeon: "WaterTemple" }).as_deref(), Some("Item_SmallKey_Water"));
        assert_eq!(c.item(Pack { kind: Kind::Boss, dungeon: "WaterTemple" }), None);
        assert_eq!(c.item(Pack { kind: Kind::Map, dungeon: "WaterTemple" }), None);
    }
}
