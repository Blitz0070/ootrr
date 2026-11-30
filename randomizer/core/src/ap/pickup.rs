//! The pickups of other players' items: on the ground, dropped by a breakable, left by a Gold
//! Skulltula, or sold in a shop.
//!
//! Each item has its own pickup, as the dungeon items do (crate::dungeon_packs): built from a
//! medallion, with its own name, so its get window names the item and its player, and never put
//! in the pouch, so every copy plays its get. It shows the item's own look
//! ([`super::item::stage_look`]). The spot's saved row tells the client that it was picked up, or
//! the shop's sold counter that it was bought.

use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::pickup_pack::kit;
use crate::pickup_pack::Layers;
use crate::slice::data::{Data, Item};
use crate::slice::key_spots::Pick;

use super::item::{self, logo, TEMPLATE};

pub const PREFIX: &str = "Obj_AP_";

/// The pickup of the foreign item actor `actor`.
fn name(actor: &str) -> Option<String> {
    item::is_actor(actor).then(|| format!("{PREFIX}{}", &actor[item::PREFIX.len()..]))
}

/// The foreign item actor that the pickup `pickup`, or its Skulltula form, stands for.
fn actor_of(pickup: &str) -> Option<String> {
    let base: &str = kit::parent_of(pickup).unwrap_or(pickup);
    let a: String = format!("{}{}", item::PREFIX, base.strip_prefix(PREFIX)?);
    item::is_actor(&a).then_some(a)
}

pub fn is_pickup(pickup: &str) -> bool {
    actor_of(pickup).is_some()
}

/// The pick that builds the pickup of the foreign item actor `actor`.
pub fn pick(actor: &str) -> Option<Pick> {
    let n: String = name(actor)?;
    let args: Vec<String> = ["--name", n.as_str(), "--model-from", actor].iter().map(|s| s.to_string()).collect();
    Some(Pick { content: TEMPLATE.to_string(), pack: n, args })
}

pub fn pick_of_item(i: &Item) -> Option<Pick> {
    pick(i.actor.as_deref()?)
}

pub fn by_pack(pack: &str) -> Option<Pick> {
    pick(&actor_of(pack)?).filter(|p| p.pack == pack)
}

/// The game's actor with the shape of the model `model`: a foreign item's look is a medallion
/// with other textures.
pub fn shape(model: &str) -> &str {
    if item::is_actor(model) { logo::DONOR } else { model }
}

/// `l` for a build that only checks the pickup: the item's own actor is not written yet.
pub fn dry(l: &Layers) -> Layers {
    Layers { model: l.model.as_deref().map(|m| shape(m).to_string()), ..l.clone() }
}

/// The pickups each foreign item needs texts for, by its label.
pub fn placed(d: &Data, placements: &BM<String, String>) -> BM<String, BS<String>> {
    let mut out: BM<String, BS<String>> = BM::new();
    for (loc, label) in placements {
        let Some(p) = item::foreign_actor(d, label).and_then(|a| pick(&a)) else { continue };
        let n: String = match crate::dungeon_packs::spot(d, loc) {
            Some(_) => p.pack,
            None if crate::slice::skulls::is_skull(d, loc) => p.hang(),
            None => continue,
        };
        out.entry(label.clone()).or_default().insert(n);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slice::key_spots as ks;

    fn data() -> (Data, String) {
        let mut d: Data = Data::load().unwrap();
        let label: String = format!("{}0123456789ab", item::LABEL);
        item::register(&mut d, &[item::Foreign { label: label.clone(), item: "Key".to_string(), player: "Ami".to_string(), progression: true }]).unwrap();
        (d, label)
    }

    #[test]
    fn a_foreign_item_has_one_pickup_at_every_kind_of_spot() {
        let (d, label) = data();
        let a: String = item::actor(&label);
        let p: Pick = ks::resolve(&d, &label, None).unwrap();
        assert_eq!(p.pack, format!("Obj_AP_{}", &a["Item_AP_".len()..]));
        let (s, l) = p.spec().unwrap();
        assert_eq!((s.item.as_str(), s.name.as_str(), l.model.as_deref()), (TEMPLATE, p.pack.as_str(), Some(a.as_str())));
        assert_eq!(dry(&l).model.as_deref(), Some(logo::DONOR));
        assert_eq!(ks::resolve_kit(&d, &label, None).unwrap(), p);
        for at in [ks::Spot::Free, ks::Spot::Pot, ks::Spot::Skull] {
            assert!(ks::placeable(&d, &label, at), "{at:?}");
        }
        assert_eq!(crate::pickup_pack::lift::pick_of(&p.pack), Some(p.clone()));
        for n in [p.pack.clone(), p.kit(), p.hang()] {
            assert!(n.len() <= item::MAX_ACTOR && is_pickup(&n) && ks::own_identity(&n), "{n}");
        }
        for n in ["Obj_AP_", "Obj_AP_0123", "Obj_Medal_Forest", a.as_str()] {
            assert!(!is_pickup(n) && by_pack(n).is_none(), "{n}");
        }
        assert!(!ks::placeable(&Data::load().unwrap(), &label, ks::Spot::Free), "a plain build knows none of it");
    }

    #[test]
    fn each_kind_of_spot_names_its_own_form() {
        let (d, label) = data();
        let p: Pick = pick(&item::actor(&label)).unwrap();
        let gs: &str = d.cat.locs.iter().find(|l| l.kind == "gs").map(|l| l.name.as_str()).unwrap();
        let heart: &str = d.cat.locs.iter().find(|l| l.kind == "heart").map(|l| l.name.as_str()).unwrap();
        let at = |loc: &str| placed(&d, &[(loc.to_string(), label.clone())].into());
        assert_eq!(at(gs)[&label], [p.hang()].into());
        assert_eq!(at(heart)[&label], [p.pack.clone()].into());
        assert!(at("KF Midos Top Left Chest").is_empty());
        let shelf: &str = "KF Shop Right Side Top Left";
        assert_eq!(at(shelf)[&label], [p.pack.clone()].into());
        assert_eq!(crate::shops::jobs::deal(&d, &label, None, 50).unwrap(), crate::shelf::What::Deal { item: p.pack.clone(), price: 50, model: None });
    }
}
