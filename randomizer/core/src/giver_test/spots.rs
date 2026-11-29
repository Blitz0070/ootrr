use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::{Byml, Node};
use crate::difficulty::ambush::{euler, floats, list, text, vec3};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::giver_test::scrub::{LAND, MAP};
use crate::giver_test::{story, LINE};
use crate::modpack::{Host, Pack};
use crate::pickup_pack::write::start;
use crate::placement::hash_of;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst, TABLE_PATH};
use crate::settings::seed::SeedFile;
use crate::slice::edit::Built;
use crate::staging::MARGIN;
use crate::zs;
use crate::TITLE_ID;

pub struct Spot {
    pub name: &'static str,
    pub file: &'static str,
    pub ids: &'static [u64],
    pub kind: Option<&'static str>,
    pub at: [f32; 3],
    pub turn: Option<f32>,
    pub floor: Option<f32>,
}

pub const SPOTS: [Spot; 6] = [
    Spot { name: "the chest of KF Midos Top Left Chest", file: LAND, ids: &[12786193094758345086], kind: Some("Obj_TBox_A_01"), at: [-48.353, 111.516, -22.149], turn: Some(69.7), floor: None },
    Spot { name: "the pot of KF House of Twins Pot 1", file: LAND, ids: &[15406610986108637956], kind: Some("Obj_Pot_A_01"), at: [-61.484, 112.813, -29.082], turn: Some(65.5), floor: None },
    Spot { name: "the item of KF Sarias House Recovery Heart 1", file: LAND, ids: &[8217415107461137996, 11501932305561522817], kind: None, at: [-1.694, 110.540, -10.688], turn: None, floor: Some(111.764175) },
    Spot { name: "the Kokiri of the story give", file: MAP, ids: &[619224767235411499], kind: Some(story::NPC), at: KID, turn: Some(KID_TURN), floor: None },
    Spot { name: "his first standing place", file: MAP, ids: &[2830701510092353486], kind: Some("AnchorAction1"), at: KID, turn: Some(KID_TURN), floor: None },
    Spot { name: "his second standing place", file: MAP, ids: &[8553589469559150475], kind: Some("AnchorAction2"), at: KID, turn: Some(KID_TURN), floor: None },
];
pub const KID: [f32; 3] = [-14.292, 110.039, -0.194];
pub const KID_TURN: f32 = -42.5;

pub fn put(y: &mut Byml, s: &Spot) -> Res<[f32; 3]> {
    let acts: &mut Vec<Node> = list(y, "Actors")?;
    let hits: Vec<usize> = (0..acts.len()).filter(|i| hash_of(&acts[*i]).is_some_and(|h| s.ids.contains(&h))).collect();
    let [i] = hits.as_slice() else {
        return Err(E::Msg(format!("{LINE}: {} is in the Kokiri Forest map {} times and not once, the game files differ", s.name, hits.len())));
    };
    let a: &mut Node = &mut acts[*i];
    if let Some(k) = s.kind
        && text(a, "Gyaml") != k
    {
        return Err(E::Msg(format!("{LINE}: {} is a {} and not a {k}, the game files differ", s.name, text(a, "Gyaml"))));
    }
    let was: [f32; 3] = vec3(a, "Translate").ok_or_else(|| E::Msg(format!("{LINE}: {} has no position, the game files differ", s.name)))?;
    let up: f32 = s.floor.map(|f| was[1] - f).unwrap_or(0.0);
    let at: [f32; 3] = [s.at[0], s.at[1] + up, s.at[2]];
    a.set("Translate", floats(at));
    if let Some(t) = s.turn {
        a.set("Rotate", floats(euler(0.0, t.to_radians())));
    }
    Ok(at)
}

pub fn after(seed: &SeedFile, romfs: &P, load: &P, mod_name: &str, host: Host, mut b: Built) -> Res<Built> {
    if seed.giver_test.is_none() {
        return Ok(b);
    }
    let mut rf: Romfs = Romfs::open(romfs)?;
    let root: PB = b.root.join("romfs");
    let own: PB = root.join(TABLE_PATH);
    let mut rst: Rst = if own.is_file() { Rst::parse(&rf.zs.decompress(&fs::read(&own)?)?)? } else { rsizetable::load(&mut rf)? };
    let pk: Pack = Pack::create_for(load, TITLE_ID, mod_name, host)?;
    if pk.root != b.root {
        return Err(E::Msg(format!("{LINE}: the moved givers went to {} and not to the seed mod {}", pk.root.display(), b.root.display())));
    }
    for file in [MAP, LAND] {
        let modded: bool = file.split('/').fold(root.clone(), |a, s| a.join(s)).is_file();
        let first: Vec<u8> = start(&mut rf, Some(&root), file)?;
        let mut y: Byml = Byml::parse(&first)?;
        for s in SPOTS.iter().filter(|s| s.file == file) {
            let at: [f32; 3] = put(&mut y, s)?;
            b.report.push_str(&format!("{LINE}: {} is moved to {} {} {}\n", s.name, at[0], at[1], at[2]));
        }
        let raw: Vec<u8> = y.write()?;
        let old: usize = if modded { first.len() } else { rf.read_zs(file)?.len() };
        pk.write_romfs(file, &zs::compress_raw(&raw, dict_id(&rf.read(file)?))?)?;
        if raw.len() > old {
            rst.grow(file, old as u64, raw.len() as u64, MARGIN)?;
        }
        b.counts.files += usize::from(!modded);
    }
    pk.write_romfs(TABLE_PATH, &rst.to_zs()?)?;
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::ambush::yaw_of;
    use crate::difficulty::ground;
    use crate::giver_test::tests::real;

    fn acts(y: &Byml) -> &[Node] {
        y.root.get("Actors").unwrap().as_arr().unwrap()
    }

    #[test]
    fn each_move_changes_only_the_place_and_turn_of_its_own_actor() {
        let Some(p) = real() else { return };
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        for file in [MAP, LAND] {
            let was: Byml = rf.read_byml(file).unwrap();
            let mut y: Byml = was.clone();
            for s in SPOTS.iter().filter(|s| s.file == file) {
                put(&mut y, s).unwrap();
            }
            let now: Byml = Byml::parse(&y.write().unwrap()).unwrap();
            let (a, b): (&[Node], &[Node]) = (acts(&was), acts(&now));
            assert_eq!(a.len(), b.len());
            let mut moved: Vec<u64> = Vec::new();
            for (x, z) in a.iter().zip(b) {
                let h: u64 = hash_of(z).unwrap();
                let Some(s) = SPOTS.iter().find(|s| s.file == file && s.ids.contains(&h)) else {
                    assert_eq!(x, z, "{h}");
                    continue;
                };
                let (from, at): ([f32; 3], [f32; 3]) = (vec3(x, "Translate").unwrap(), vec3(z, "Translate").unwrap());
                let up: f32 = s.floor.map(|f| from[1] - f).unwrap_or(0.0);
                assert_eq!(at, [s.at[0], s.at[1] + up, s.at[2]], "{}", s.name);
                if let Some(t) = s.turn {
                    assert!((yaw_of(vec3(z, "Rotate").unwrap()).unwrap().to_degrees() - t).abs() < 0.01, "{}", s.name);
                }
                let mut back: Node = z.clone();
                back.set("Translate", x.get("Translate").unwrap().clone());
                if let Some(r) = x.get("Rotate") {
                    back.set("Rotate", r.clone());
                }
                assert_eq!(&back, x, "{}: more than the place changed", s.name);
                moved.push(h);
            }
            assert_eq!(moved.len(), SPOTS.iter().filter(|s| s.file == file).count());
        }
    }

    #[test]
    fn nothing_else_in_the_village_map_names_a_moved_actor_except_the_kokiri_his_standing_places() {
        let Some(p) = real() else { return };
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let kid: u64 = SPOTS[3].ids[0];
        for file in [MAP, LAND] {
            let y: Byml = rf.read_byml(file).unwrap();
            for a in acts(&y) {
                let named: Vec<u64> = a
                    .get("Links")
                    .and_then(|l| l.as_arr())
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(|l| match l.get("Dst") {
                        Some(Node::U64(h)) => Some(*h),
                        _ => None,
                    })
                    .collect();
                if hash_of(a) == Some(kid) {
                    assert_eq!(named, [SPOTS[4].ids[0], SPOTS[5].ids[0]]);
                } else {
                    assert!(!named.iter().any(|h| SPOTS.iter().any(|s| s.ids.contains(h))), "{} links a moved giver", text(a, "Gyaml"));
                }
            }
        }
    }

    #[test]
    fn each_spot_is_near_the_walk_mesh_and_the_item_keeps_its_height_over_the_ground() {
        let Some(p) = real() else { return };
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let g: ground::Ground = ground::load(&mut rf, "KokiriForest_Child").unwrap().unwrap();
        for s in &SPOTS {
            let (h, _): (f32, u32) = g.floor_near(s.at[0], s.at[1], s.at[2], 0.7, 0.7).unwrap_or_else(|| panic!("no floor near {}", s.name));
            println!("{}: walk mesh {h}, placed on {}", s.name, s.at[1]);
        }
        let heart: &Spot = SPOTS.iter().find(|s| s.floor.is_some()).unwrap();
        let mut y: Byml = rf.read_byml(LAND).unwrap();
        assert_eq!(put(&mut y, heart).unwrap()[1], heart.at[1]);
        let mut y: Byml = rf.read_byml(LAND).unwrap();
        assert_eq!(crate::pickup_pack::lift::raise(&mut y, heart.ids[0], 0.366), 1);
        assert!((put(&mut y, heart).unwrap()[1] - heart.at[1] - 0.366).abs() < 1e-4);
    }

    #[test]
    fn a_map_without_the_actor_or_with_another_actor_under_its_hash_is_refused() {
        let Some(p) = real() else { return };
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let chest: &Spot = &SPOTS[0];
        assert!(put(&mut rf.read_byml(MAP).unwrap(), chest).is_err());
        let odd: Spot = Spot { kind: Some("Obj_Pot_A_01"), ..SPOTS[0] };
        let e: String = put(&mut rf.read_byml(LAND).unwrap(), &odd).err().unwrap().to_string();
        assert!(e.contains("the game files differ"), "{e}");
    }
}
