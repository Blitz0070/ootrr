use std::collections::BTreeSet as BS;
use std::f32::consts::{FRAC_PI_2, PI};

use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::murmur::murmur3_32;
use crate::pickup_pack::rows;
use crate::placement::hash_of;
use crate::rng::Rng;
use crate::shelf::actor::int;
use crate::shelf::banc::{actors, gyaml, shelves, FOR_SALE};
use crate::shelf::goods::SLOTS;

pub const BUNDLE: &str = "Shop_Board_Bundle";
const SOLD_OUT: &str = "Shop_Board_SoldOut";
const REFERENCE: &str = "Reference";
const GROUPS: [&str; 2] = ["FarDeleteGroups", "SimultaneousGroups"];
const UNIT: &str = "BundleActor";
const COUNT: &str = "BundleActorNum";
const MONEY: &str = "Obj_Rupee";
const SIDE: usize = SLOTS / 2;
const OUT: f32 = 0.1;
const DOWN: f32 = 0.02;
const PROUD: f32 = 0.03;

pub fn of(pouch: &Byml, actor: &str) -> Option<String> {
    let r: &Node = rows::find(pouch, actor)?;
    let unit: &str = r.get(UNIT)?.as_str()?;
    let n: i64 = int(r, COUNT)?;
    // The Bombchu Bag is one item that comes full, not a pack of 40 to count.
    let bag: bool = n == crate::bombchu_bag::CAPACITY as i64 && unit == crate::bombchu_bag::actor_path(crate::bombchu_bag::CHU);
    (n > 1 && !bag && !unit.contains(MONEY)).then(|| format!("{BUNDLE}_{n:02}"))
}

fn by(y: &Byml, h: u64) -> Option<&Node> {
    actors(y).iter().find(|n| hash_of(n) == Some(h))
}

fn need(y: &Byml, h: u64) -> Res<&Node> {
    by(y, h).ok_or(E::Format("a shelf actor is gone from its shop map"))
}

fn dst(l: &Node) -> Option<u64> {
    match l.get("Dst") {
        Some(Node::U64(d)) => Some(*d),
        _ => None,
    }
}

fn links(n: &Node) -> &[Node] {
    n.get("Links").and_then(|l| l.as_arr()).unwrap_or(&[])
}

pub fn linked(y: &Byml, shelf: u64, kind: &str) -> Vec<u64> {
    let Some(n) = by(y, shelf) else {
        return Vec::new();
    };
    links(n).iter().filter_map(dst).filter(|d| by(y, *d).is_some_and(|b| gyaml(b).starts_with(kind))).collect()
}

fn names(y: &Byml, shelf: u64) -> Vec<String> {
    linked(y, shelf, BUNDLE).iter().filter_map(|b| by(y, *b)).map(|n| gyaml(n).to_string()).collect()
}

pub fn expected(y: &Byml, stock: &Byml, shelf: u64, want: Option<&str>) -> Vec<String> {
    let kept: Vec<String> = names(stock, shelf);
    if by(y, shelf).map(gyaml) == by(stock, shelf).map(gyaml) && !kept.is_empty() {
        kept
    } else {
        want.into_iter().map(|w| w.to_string()).collect()
    }
}

pub fn wrong(y: &Byml, stock: &Byml, keeper: &str, slot: usize, want: Option<&str>) -> Vec<(Vec<String>, Vec<String>)> {
    shelves(y, keeper, slot).into_iter().map(|h| (names(y, h), expected(y, stock, h, want))).filter(|(a, b)| a != b).collect()
}

fn groups(y: &mut Byml) -> Vec<&mut Vec<Node>> {
    let Node::Map(m) = &mut y.root else {
        return Vec::new();
    };
    m.iter_mut().filter(|(k, _)| GROUPS.contains(&k.as_str())).filter_map(|(_, v)| v.as_arr_mut()).flat_map(|l| l.iter_mut()).filter_map(|g| g.as_arr_mut()).collect()
}

fn join(y: &mut Byml, shelf: u64, sign: u64) {
    for g in groups(y) {
        if g.contains(&Node::U64(shelf)) && !g.contains(&Node::U64(sign)) {
            let i: usize = g.iter().position(|n| matches!(n, Node::U64(h) if *h > sign)).unwrap_or(g.len());
            g.insert(i, Node::U64(sign));
        }
    }
}

fn actors_mut(y: &mut Byml) -> Res<&mut Vec<Node>> {
    y.root.get_mut("Actors").and_then(|l| l.as_arr_mut()).ok_or(E::Format("a shop map has no actor list"))
}

fn unlink(a: &mut Node, to: u64) {
    let Some(Node::Arr(l)) = a.get_mut("Links") else {
        return;
    };
    l.retain(|x| dst(x) != Some(to));
    if l.is_empty() {
        a.remove("Links");
    }
}

fn link(a: &mut Node, to: u64) -> Res<()> {
    let from: u64 = hash_of(a).ok_or(E::Format("a shop map actor has no hash"))?;
    let l: Node = Node::Map(vec![
        ("Dst".to_string(), Node::U64(to)),
        ("Gyaml".to_string(), Node::Str(REFERENCE.to_string())),
        ("Name".to_string(), Node::Str(REFERENCE.to_string())),
        ("Src".to_string(), Node::U64(from)),
    ]);
    if a.get("Links").is_none() {
        a.set("Links", Node::Arr(Vec::new()));
    }
    a.get_mut("Links").and_then(|x| x.as_arr_mut()).ok_or(E::Format("the links of a shop map actor are not a list"))?.push(l);
    Ok(())
}

fn take_down(y: &mut Byml, shelf: u64, sign: u64) -> Res<()> {
    let list: &mut Vec<Node> = actors_mut(y)?;
    if let Some(a) = list.iter_mut().find(|a| hash_of(a) == Some(shelf)) {
        unlink(a, sign);
    }
    let held: bool = list.iter().any(|a| gyaml(a).starts_with("Shop_") && !gyaml(a).starts_with("Shop_Board") && links(a).iter().any(|l| dst(l) == Some(sign)));
    if !held {
        list.retain(|a| hash_of(a) != Some(sign));
        for a in list.iter_mut() {
            unlink(a, sign);
        }
        for g in groups(y) {
            g.retain(|n| *n != Node::U64(sign));
        }
    }
    Ok(())
}

fn at(n: &Node) -> Res<[f32; 3]> {
    let v: &[Node] = n.get("Translate").and_then(|t| t.as_arr()).unwrap_or(&[]);
    match v {
        [Node::F32(x), Node::F32(y), Node::F32(z)] => Ok([*x, *y, *z]),
        _ => Err(E::Format("a shop map actor has no position")),
    }
}

fn yaw(n: &Node) -> f32 {
    match n.get("Rotate").and_then(|r| r.as_arr()) {
        Some([Node::F32(x), Node::F32(y), _]) if x.abs() > FRAC_PI_2 => PI - y,
        Some([_, Node::F32(y), _]) => *y,
        _ => 0.0,
    }
}

fn turned(x: f32, z: f32, by: f32) -> (f32, f32) {
    let (s, c): (f32, f32) = by.sin_cos();
    (x * c + z * s, z * c - x * s)
}

fn across(stock: &Byml, keepers: &[String]) -> Res<([f32; 2], (f32, f32))> {
    let mut sum: [(f32, f32, f32); 2] = [(0.0, 0.0, 0.0); 2];
    for k in keepers {
        for s in 0..SLOTS {
            for h in shelves(stock, k, s) {
                let p: [f32; 3] = at(need(stock, h)?)?;
                let side: &mut (f32, f32, f32) = &mut sum[s / SIDE];
                *side = (side.0 + p[0], side.1 + p[2], side.2 + 1.0);
            }
        }
    }
    let [l, r] = sum;
    let (a, b): ([f32; 2], [f32; 2]) = ([l.0 / l.2.max(1.0), l.1 / l.2.max(1.0)], [r.0 / r.2.max(1.0), r.1 / r.2.max(1.0)]);
    let (x, z): (f32, f32) = (b[0] - a[0], b[1] - a[1]);
    let n: f32 = x.hypot(z);
    if n <= f32::EPSILON {
        return Err(E::Format("the two sides of a shop's shelves are not apart"));
    }
    Ok(([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], (x / n, z / n)))
}

fn mirrored(stock: &Byml, keepers: &[String], slot: usize) -> Res<Option<([f32; 2], f32)>> {
    let other: usize = slot ^ SIDE ^ 1;
    let (p, turn): ([f32; 3], f32) = if let Some((_, sign)) = boards(stock, keepers, other, BUNDLE).first() {
        (at(sign)?, yaw(sign))
    } else {
        let Some(h) = keepers.iter().find_map(|k| shelves(stock, k, other).first().copied()) else {
            return Ok(None);
        };
        let Some(([x, z], turn)) = row(stock, keepers, need(stock, h)?, other)? else {
            return Ok(None);
        };
        ([x, 0.0, z], turn)
    };
    let (mid, (nx, nz)): ([f32; 2], (f32, f32)) = across(stock, keepers)?;
    let d: f32 = (p[0] - mid[0]) * nx + (p[2] - mid[1]) * nz;
    let (fx, fz): (f32, f32) = turn.sin_cos();
    let f: f32 = fx * nx + fz * nz;
    let (ox, oz): (f32, f32) = (fx - 2.0 * f * nx, fz - 2.0 * f * nz);
    Ok(Some(([p[0] - 2.0 * d * nx + PROUD * ox, p[2] - 2.0 * d * nz + PROUD * oz], ox.atan2(oz))))
}

fn nearest(slot: usize) -> Vec<usize> {
    [0, SIDE].into_iter().flat_map(|side| [0, 2, 1, 3].into_iter().map(move |x| slot ^ side ^ x)).collect()
}

fn boards<'a>(stock: &'a Byml, keepers: &[String], slot: usize, kind: &str) -> Vec<(&'a Node, &'a Node)> {
    let mut out: Vec<(&Node, &Node)> = Vec::new();
    for k in keepers {
        for d in shelves(stock, k, slot) {
            if let (Some(shelf), Some(sign)) = (by(stock, d), linked(stock, d, kind).first().and_then(|b| by(stock, *b))) {
                out.push((shelf, sign));
            }
        }
    }
    out
}

fn height(stock: &Byml, keepers: &[String], slot: usize) -> Res<Option<f32>> {
    for s in [slot, slot ^ 1, slot ^ SIDE, slot ^ SIDE ^ 1] {
        if let Some((_, sign)) = boards(stock, keepers, s, BUNDLE).first() {
            return Ok(Some(at(sign)?[1]));
        }
    }
    Ok(None)
}

fn row(stock: &Byml, keepers: &[String], own: &Node, slot: usize) -> Res<Option<([f32; 2], f32)>> {
    let p: [f32; 3] = at(own)?;
    for kind in [BUNDLE, SOLD_OUT] {
        for s in [slot, slot ^ 1] {
            if let Some((shelf, sign)) = boards(stock, keepers, s, kind).first() {
                let (from, to): ([f32; 3], [f32; 3]) = (at(shelf)?, at(sign)?);
                let turn: f32 = yaw(sign);
                let (along, _): (f32, f32) = turned(p[0] - from[0], p[2] - from[2], -turn);
                let (x, z): (f32, f32) = turned(along, 0.0, turn);
                return Ok(Some(([to[0] + x, to[2] + z], turn)));
            }
        }
    }
    Ok(None)
}

fn copy_for(stock: &Byml, keepers: &[String], shelf: u64, slot: usize) -> Res<(Node, [f32; 3])> {
    let own: &Node = need(stock, shelf)?;
    for kind in [BUNDLE, SOLD_OUT] {
        for s in nearest(slot) {
            for k in keepers {
                for d in shelves(stock, k, s) {
                    let Some(sign) = linked(stock, d, kind).first().and_then(|b| by(stock, *b)) else {
                        continue;
                    };
                    let donor: &Node = need(stock, d)?;
                    let (from, to): ([f32; 3], [f32; 3]) = (at(donor)?, at(sign)?);
                    let (mut side, ahead): (f32, f32) = turned(to[0] - from[0], to[2] - from[2], -yaw(donor));
                    let mut turn: f32 = yaw(sign) - yaw(donor);
                    if s / SIDE != slot / SIDE {
                        (side, turn) = (-side, -turn);
                    }
                    let (x, z): (f32, f32) = turned(side, ahead, yaw(own));
                    let mut step: [f32; 3] = [x, to[1] - from[1], z];
                    if kind == SOLD_OUT {
                        let (_, u): ([f32; 2], (f32, f32)) = across(stock, keepers)?;
                        let way: f32 = if slot >= SIDE { OUT } else { -OUT };
                        step = [step[0] + way * u.0, step[1] - DOWN, step[2] + way * u.1];
                    }
                    let mut out: Node = sign.clone();
                    out.set("Rotate", Node::Arr(vec![Node::F32(0.0), Node::F32(yaw(own) + turn), Node::F32(0.0)]));
                    let p: [f32; 3] = at(own)?;
                    let mut place: [f32; 3] = [p[0] + step[0], p[1] + step[1], p[2] + step[2]];
                    if kind == BUNDLE {
                        if let Some(y) = height(stock, keepers, slot)? {
                            place[1] = y;
                        }
                        if let Some(([x, z], face)) = row(stock, keepers, own, slot)? {
                            (place[0], place[2]) = (x, z);
                            out.set("Rotate", Node::Arr(vec![Node::F32(0.0), Node::F32(face), Node::F32(0.0)]));
                        } else if s / SIDE == slot / SIDE {
                            let (_, back): (f32, f32) = turned(place[0] - to[0], place[2] - to[2], -yaw(sign));
                            let (x, z): (f32, f32) = turned(0.0, back, yaw(sign));
                            (place[0], place[2]) = (place[0] - x, place[2] - z);
                        } else if let Some(([x, z], face)) = mirrored(stock, keepers, slot)? {
                            (place[0], place[2]) = (x, z);
                            out.set("Rotate", Node::Arr(vec![Node::F32(0.0), Node::F32(face), Node::F32(0.0)]));
                        }
                    }
                    return Ok((out, place));
                }
            }
        }
    }
    Err(E::Msg(format!("the shop of {} has no sign to copy", keepers.join(", "))))
}

fn put_up(y: &mut Byml, stock: &Byml, keepers: &[String], shelf: u64, slot: usize, name: &str) -> Res<()> {
    let (mut sign, hash): (Node, u64) = match linked(stock, shelf, BUNDLE).first().and_then(|b| by(stock, *b)) {
        Some(b) => (b.clone(), hash_of(b).ok_or(E::Format("a shop map actor has no hash"))?),
        None => {
            let (mut sign, p): (Node, [f32; 3]) = copy_for(stock, keepers, shelf, slot)?;
            let mut rng: Rng = Rng::from_text(&format!("shop sign {shelf}"));
            let hash: u64 = loop {
                let h: u64 = rng.next_u64();
                if h > u32::MAX as u64 && by(stock, h).is_none() && by(y, h).is_none() {
                    break h;
                }
            };
            sign.set("Hash", Node::U64(hash));
            sign.set("Phive", Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(hash))]))]));
            sign.set("SRTHash", Node::U32(murmur3_32(&hash.to_le_bytes(), 0)));
            sign.set("Translate", Node::Arr(p.iter().map(|v| Node::F32(*v)).collect()));
            match need(stock, shelf)?.get("Presence") {
                Some(w) => sign.set("Presence", w.clone()),
                None => sign.remove("Presence"),
            };
            (sign, hash)
        }
    };
    sign.set("Gyaml", Node::Str(name.to_string()));
    let list: &mut Vec<Node> = actors_mut(y)?;
    if !list.iter().any(|a| hash_of(a) == Some(hash)) {
        list.push(sign);
    }
    let owners: BS<u64> = list.iter().filter(|a| links(a).iter().any(|l| l.get("Name").and_then(|v| v.as_str()) == Some(FOR_SALE) && dst(l) == Some(shelf))).filter_map(hash_of).collect();
    for a in list.iter_mut() {
        if hash_of(a).is_some_and(|h| h == shelf || owners.contains(&h)) {
            unlink(a, hash);
            link(a, hash)?;
        }
    }
    join(y, shelf, hash);
    Ok(())
}

pub fn set(y: &mut Byml, stock: &Byml, keepers: &[String], keeper: &str, slot: usize, want: Option<&str>) -> Res<usize> {
    let mut n: usize = 0;
    for h in shelves(y, keeper, slot) {
        let goal: Option<String> = expected(y, stock, h, want).into_iter().next();
        let have: Option<u64> = linked(y, h, BUNDLE).first().copied();
        match (have, goal) {
            (Some(b), Some(w)) => {
                let list: &mut Vec<Node> = actors_mut(y)?;
                if let Some(a) = list.iter_mut().find(|a| hash_of(a) == Some(b) && gyaml(a) != w) {
                    a.set("Gyaml", Node::Str(w));
                    n += 1;
                }
            }
            (Some(b), None) => {
                take_down(y, h, b)?;
                n += 1;
            }
            (None, Some(w)) => {
                put_up(y, stock, keepers, h, slot, &w)?;
                n += 1;
            }
            (None, None) => {}
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shelf::banc::swap;

    const KEEPER: &str = "Npc_K";
    const SHELF: u64 = 10;
    const BARE: u64 = 11;
    const RIGHT: u64 = 12;
    const SIGN: u64 = 30;

    fn s(x: &str) -> Node {
        Node::Str(x.to_string())
    }

    fn actor(hash: u64, g: &str, slot: i32, place: (f32, f32, f32), to: &[(&str, u64)]) -> Node {
        let (x, z, turn): (f32, f32, f32) = place;
        let mut n: Node = Node::Map(Vec::new());
        n.set("Gyaml", s(g));
        n.set("Hash", Node::U64(hash));
        n.set("Dynamic", Node::Map(vec![("ShopItemIndex".to_string(), Node::I32(slot))]));
        n.set("Rotate", Node::Arr(vec![Node::F32(0.0), Node::F32(turn), Node::F32(0.0)]));
        n.set("Translate", Node::Arr(vec![Node::F32(x), Node::F32(1.0), Node::F32(z)]));
        if !to.is_empty() {
            n.set("Links", Node::Arr(to.iter().map(|(name, d)| Node::Map(vec![("Dst".to_string(), Node::U64(*d)), ("Name".to_string(), s(name)), ("Src".to_string(), Node::U64(hash))])).collect()));
        }
        n
    }

    fn shop() -> Byml {
        let list: Vec<Node> = vec![
            actor(1, KEEPER, 0, (0.0, 1.0, 0.0), &[("ForSale", SHELF), ("ForSale", BARE), ("ForSale", RIGHT), ("Reference", SIGN)]),
            actor(SHELF, "Shop_DekuStickBundle_Medium", 0, (-2.0, 0.0, 0.5), &[("Reference", SIGN)]),
            actor(BARE, "Shop_DekuNutBundle_01", 1, (-1.0, 0.0, 0.5), &[]),
            actor(RIGHT, "Shop_Weapon_Shield_Deku", 5, (2.0, 0.0, -0.5), &[]),
            actor(SIGN, "Shop_Board_Bundle_05", 0, (-2.25, 0.1, 0.7), &[]),
        ];
        let group: Node = Node::Arr(vec![Node::Arr([1, SHELF, BARE, RIGHT, SIGN].map(Node::U64).to_vec()), Node::Arr(vec![Node::U64(99)])]);
        let mut root: Node = Node::Map(Vec::new());
        root.set("Actors", Node::Arr(list));
        for g in GROUPS {
            root.set(g, group.clone());
        }
        Byml { root, version: 7, big: false }
    }

    fn grouped(y: &Byml) -> Vec<Vec<u64>> {
        GROUPS
            .iter()
            .flat_map(|g| y.root.get(g).and_then(|l| l.as_arr()).unwrap().iter())
            .map(|l| l.as_arr().unwrap().iter().filter_map(|n| if let Node::U64(h) = n { Some(*h) } else { None }).collect())
            .collect()
    }

    fn change(y: &mut Byml, stock: &Byml, slot: usize, to: &str, want: Option<&str>) -> usize {
        swap(y, KEEPER, slot, to);
        set(y, stock, &[KEEPER.to_string()], KEEPER, slot, want).unwrap()
    }

    #[test]
    fn a_single_item_takes_the_sign_down_and_the_stock_goods_bring_it_back() {
        let stock: Byml = shop();
        let mut y: Byml = stock.clone();
        assert_eq!(change(&mut y, &stock, 0, "Shop_OOTRR_Item_Bottle_85", None), 1);
        assert!(by(&y, SIGN).is_none());
        assert!(actors(&y).iter().all(|a| links(a).iter().all(|l| dst(l) != Some(SIGN))));
        assert!(by(&y, SHELF).unwrap().get("Links").is_none());
        assert!(grouped(&y).iter().all(|g| !g.contains(&SIGN)));
        assert_eq!(change(&mut y, &stock, 0, "Shop_DekuStickBundle_Medium", Some("Shop_Board_Bundle_05")), 1);
        assert_eq!(names(&y, SHELF), vec!["Shop_Board_Bundle_05"]);
        assert_eq!(linked(&y, 1, BUNDLE), vec![SIGN]);
        assert_eq!(grouped(&y), grouped(&stock));
    }

    #[test]
    fn a_bundle_changes_the_sign_that_is_there_or_gets_a_new_one_mirrored_across_the_shop() {
        let stock: Byml = shop();
        let mut y: Byml = stock.clone();
        assert_eq!(change(&mut y, &stock, 0, "Shop_BombBundle_03", Some("Shop_Board_Bundle_20")), 1);
        assert_eq!(names(&y, SHELF), vec!["Shop_Board_Bundle_20"]);
        assert_eq!(change(&mut y, &stock, 5, "Shop_BombBundle_02", Some("Shop_Board_Bundle_10")), 1);
        let new: u64 = linked(&y, RIGHT, BUNDLE)[0];
        assert_eq!(names(&y, RIGHT), vec!["Shop_Board_Bundle_10"]);
        let p: [f32; 3] = at(by(&y, new).unwrap()).unwrap();
        assert!((p[0] - 2.730673).abs() < 1e-4 && (p[1] - 1.0).abs() < 1e-4 && (p[2] - 0.122945).abs() < 1e-4, "{p:?}");
        assert!((yaw(by(&y, new).unwrap()) + 0.7).abs() < 1e-4);
        assert!(linked(&y, 1, BUNDLE).contains(&new));
        let together: Vec<Vec<u64>> = grouped(&y);
        assert_eq!(together.iter().filter(|g| g.contains(&new)).count(), 2);
        assert!(together.iter().all(|g| g.windows(2).all(|w| w[0] < w[1])), "{together:?}");
        let once: Byml = y.clone();
        assert_eq!(change(&mut y, &stock, 5, "Shop_BombBundle_02", Some("Shop_Board_Bundle_10")), 0);
        assert!(y == once);
    }

    #[test]
    fn stock_goods_keep_their_sign_and_a_bundle_the_stock_map_leaves_bare_gets_one() {
        let stock: Byml = shop();
        let mut y: Byml = stock.clone();
        assert_eq!(change(&mut y, &stock, 0, "Shop_DekuStickBundle_Medium", Some("Shop_Board_Bundle_05")), 0);
        assert!(y == stock);
        assert_eq!(change(&mut y, &stock, 1, "Shop_DekuNutBundle_01", None), 0);
        assert!(y == stock);
        assert_eq!(change(&mut y, &stock, 1, "Shop_DekuNutBundle_01", Some("Shop_Board_Bundle_05")), 1);
        assert_eq!(names(&y, BARE), vec!["Shop_Board_Bundle_05"]);
    }

    fn placed(y: &Byml, shelf: u64) -> ([f32; 3], f32) {
        let n: &Node = by(y, linked(y, shelf, BUNDLE)[0]).unwrap();
        (at(n).unwrap(), yaw(n))
    }

    #[test]
    fn a_new_sign_stands_on_the_line_of_its_board_however_deep_its_item_sits() {
        let mut stock: Byml = shop();
        let l: &mut Vec<Node> = actors_mut(&mut stock).unwrap();
        l.push(actor(13, "Shop_DekuStick", 4, (1.0, 0.0, 0.5), &[("Reference", 31)]));
        l.push(actor(31, SOLD_OUT, 0, (1.2, 0.1, 0.4), &[]));
        l.iter_mut().find(|a| hash_of(a) == Some(1)).unwrap().get_mut("Links").and_then(|x| x.as_arr_mut()).unwrap().push(Node::Map(vec![("Dst".to_string(), Node::U64(13)), ("Name".to_string(), s("ForSale"))]));
        for deep in [-0.3f32, 0.0, 0.3] {
            let mut stock: Byml = stock.clone();
            let (dx, dz): (f32, f32) = (deep * 0.389418, deep * 0.921061);
            let shelf: &mut Node = actors_mut(&mut stock).unwrap().iter_mut().find(|a| hash_of(a) == Some(RIGHT)).unwrap();
            shelf.set("Translate", Node::Arr(vec![Node::F32(2.0 + dx), Node::F32(1.3), Node::F32(dz)]));
            let mut y: Byml = stock.clone();
            assert_eq!(change(&mut y, &stock, 5, "Shop_BombBundle_02", Some("Shop_Board_Bundle_10")), 1);
            let (p, face): ([f32; 3], f32) = placed(&y, RIGHT);
            assert!((p[1] - 1.0).abs() < 1e-4 && (face - 0.4).abs() < 1e-4, "{p:?} {face}");
            assert!((p[0] - 2.048353).abs() < 1e-4 && (p[2] + 0.258678).abs() < 1e-4, "{p:?}");
        }
    }

    #[test]
    fn a_board_without_a_sign_takes_the_depth_of_the_other_board_of_its_side() {
        for (dx, dz) in [(-0.193265f32, -0.229453f32), (0.0, 0.0), (0.193265, 0.229453)] {
            let mut stock: Byml = shop();
            let l: &mut Vec<Node> = actors_mut(&mut stock).unwrap();
            l.push(actor(14, "Shop_DekuStick", 2, (-2.0 + dx, dz, 0.5), &[]));
            l.iter_mut().find(|a| hash_of(a) == Some(1)).unwrap().get_mut("Links").and_then(|x| x.as_arr_mut()).unwrap().push(Node::Map(vec![("Dst".to_string(), Node::U64(14)), ("Name".to_string(), s("ForSale"))]));
            let mut y: Byml = stock.clone();
            assert_eq!(change(&mut y, &stock, 2, "Shop_BombBundle_02", Some("Shop_Board_Bundle_10")), 1);
            let (p, face): ([f32; 3], f32) = placed(&y, 14);
            assert!((p[0] + 2.25).abs() < 1e-4 && (p[2] - 0.1).abs() < 1e-4 && (face - 0.7).abs() < 1e-4, "{p:?} {face}");
        }
    }

    #[test]
    fn a_side_without_signs_mirrors_the_other_however_its_items_are_turned() {
        for (turn, off) in [(-1.2f32, 0.0f32), (-0.5, 0.06), (0.9, -0.06)] {
            let mut stock: Byml = shop();
            let l: &mut Vec<Node> = actors_mut(&mut stock).unwrap();
            l.push(actor(13, "Shop_DekuStick", 4, (1.0 + off, 0.0, turn), &[]));
            let right: &mut Node = l.iter_mut().find(|a| hash_of(a) == Some(RIGHT)).unwrap();
            right.set("Rotate", Node::Arr(vec![Node::F32(0.0), Node::F32(turn), Node::F32(0.0)]));
            right.set("Translate", Node::Arr(vec![Node::F32(2.0 + off), Node::F32(1.0), Node::F32(0.0)]));
            l.iter_mut().find(|a| hash_of(a) == Some(1)).unwrap().get_mut("Links").and_then(|x| x.as_arr_mut()).unwrap().push(Node::Map(vec![("Dst".to_string(), Node::U64(13)), ("Name".to_string(), s("ForSale"))]));
            let mut y: Byml = stock.clone();
            for (slot, shelf, want) in [(5, RIGHT, [2.230673f32, 0.122945]), (4, 13, [1.645689, -0.369780])] {
                assert_eq!(change(&mut y, &stock, slot, "Shop_BombBundle_02", Some("Shop_Board_Bundle_10")), 1);
                let (p, face): ([f32; 3], f32) = placed(&y, shelf);
                assert!((p[0] - want[0] - off).abs() < 1e-4 && (p[1] - 1.0).abs() < 1e-4 && (p[2] - want[1]).abs() < 1e-4 && (face + 0.7).abs() < 1e-4, "{slot} {p:?} {face}");
            }
        }
    }

    #[test]
    fn a_flipped_rotation_faces_the_other_way() {
        let flipped: Node = Node::Map(vec![("Rotate".to_string(), Node::Arr(vec![Node::F32(PI), Node::F32(1.0), Node::F32(PI)]))]);
        assert!((yaw(&flipped) - (PI - 1.0)).abs() < 1e-6);
    }

    #[test]
    fn only_a_counted_bundle_that_is_not_money_has_a_sign() {
        let row = |id: &str, unit: Option<&str>, n: i32| {
            let mut r: Node = Node::Map(Vec::new());
            if let Some(u) = unit {
                r.set(UNIT, s(u));
            }
            r.set(COUNT, Node::I32(n));
            r.set(rows::ROW_ID, s(id));
            r
        };
        let t: Byml = Byml { root: Node::Arr(vec![row("A", Some("Item_Bomb"), 5), row("B", Some("Item_Bombchu"), 1), row("C", None, 1), row("D", Some("Work/Actor/Obj_Rupee_Green.gyml"), 20)]), version: 7, big: false };
        assert_eq!(of(&t, "A").as_deref(), Some("Shop_Board_Bundle_05"));
        assert_eq!((of(&t, "B"), of(&t, "C"), of(&t, "D"), of(&t, "E")), (None, None, None, None));
    }
}
