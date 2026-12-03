//! Bombchu drops, always on: the ordinary resource table of pots, grass, crates, rocks and trees
//! (DropTable_ResourceSupply_00) gets a Bombchu entry. The game has none anywhere (all 67 drop
//! tables in the actor packs were checked on 2026-12-02). The table holds an unused Deku Stick
//! entry (weight 0), which becomes the Bombchu entry and takes half of the Bomb weight, so the
//! file keeps its size and the other drops keep their odds.

use std::path::Path as P;

use crate::byml::{Byml, Node};
use crate::difficulty::drops::{BOMB, CHUS, STICK};
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const TABLE: &str = "Drop/DropSubTable/DropTable_ResourceSupply_00.game__drop__DropSubTable.bgyml";
/// Every actor pack that carries [`TABLE`] (the same bytes in each one).
pub const PACKS: [&str; 26] = [
    "Land_Tree_Base_M",
    "Obj_BrokenBox_A_01",
    "Obj_BrokenBox_A_01_Dream",
    "Obj_BrokenBox_A_03",
    "Obj_Gerudo_PalmTree_A_01",
    "Obj_LiftRock_A_01",
    "Obj_Plant_Grass_A_01",
    "Obj_Plant_Grass_A_01_Respawn",
    "Obj_Pot_A_01",
    "Obj_Pot_A_02",
    "Obj_Pot_A_02_Respawn",
    "Obj_Pot_A_03",
    "Obj_Pot_A_03_Dream",
    "Obj_Pot_A_04",
    "Obj_Pot_A_05",
    "Obj_Pot_A_05_Dream",
    "Obj_Pot_A_05_Respawn",
    "Obj_Pot_A_06",
    "Obj_Pot_A_06_Dream",
    "Obj_Pot_A_07",
    "Obj_Pot_A_07_Respawn",
    "Obj_Pot_A_08",
    "Obj_Pot_A_08_Respawn",
    "Obj_Tree_A_01",
    "Obj_Tree_A_02",
    "Obj_Tree_Tutorial_A_01",
];
pub const NOTE: &str = "Pots, grass, crates, small rocks and trees can drop Bombchus: half of their Bomb drops are Bombchus. Untested in the game.";

pub fn pack(name: &str) -> String {
    format!("Pack/Actor/{name}.pack.zs")
}

fn get_u32(n: &Node, k: &str) -> Option<u32> {
    match n.get(k) {
        Some(Node::U32(v)) => Some(*v),
        _ => None,
    }
}

fn get_i32(n: &Node, k: &str) -> Option<i32> {
    match n.get(k) {
        Some(Node::I32(v)) => Some(*v),
        _ => None,
    }
}

/// The table with its unused Stick entry turned into Bombchus and half of the Bomb weight moved
/// there. Refuses a table that already drops Bombchus or lacks either entry.
pub fn edit_table(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let items: &mut Vec<Node> = y.root.get_mut("Items").and_then(|x| x.as_arr_mut()).ok_or(Error::Format("chu drops: no Items"))?;
    if items.iter().any(|it| get_u32(it, "Type") == Some(CHUS)) {
        return Err(Error::Format("chu drops: the table already drops Bombchus"));
    }
    let bomb: usize = items.iter().position(|it| get_u32(it, "Type") == Some(BOMB)).ok_or(Error::Format("chu drops: no Bomb entry"))?;
    let stick: usize = items.iter().position(|it| get_u32(it, "Type") == Some(STICK) && get_i32(it, "DropProbability") == Some(0)).ok_or(Error::Format("chu drops: no unused Stick entry"))?;
    let all: i32 = get_i32(&items[bomb], "DropProbability").unwrap_or(0);
    let chus: i32 = all / 2;
    if chus <= 0 {
        return Err(Error::Format("chu drops: the Bomb entry has no weight"));
    }
    items[bomb].set("DropProbability", Node::I32(all - chus));
    items[stick].set("DropProbability", Node::I32(chus));
    items[stick].set("Type", Node::U32(CHUS));
    let out: Vec<u8> = y.write()?;
    if out.len() > raw.len() {
        return Err(Error::Format("chu drops: the table grew"));
    }
    Ok(out)
}

pub fn edit_pack(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let e: &mut Entry = es.iter_mut().find(|e| e.name == TABLE).ok_or(Error::Format("chu drops: a pack lost its resource table"))?;
    e.data = edit_table(&e.data)?;
    sarc::write(&es)
}

/// Edits every pack in [`PACKS`] on top of what is already staged in `more` or written to `work`.
pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, work: &P) -> Res<()> {
    for name in PACKS {
        crate::staging::edit_staged(rf, more, work, &pack(name), true, edit_pack)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Romfs::open(&p).ok()
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn items(raw: &[u8]) -> Vec<(u32, i32)> {
        let y: Byml = Byml::parse(raw).unwrap();
        y.root.get("Items").unwrap().as_arr().unwrap().iter().map(|it| (get_u32(it, "Type").unwrap(), get_i32(it, "DropProbability").unwrap())).collect()
    }

    #[test]
    fn exactly_the_packs_listed_carry_the_table_and_all_carry_the_same_bytes() {
        let Some(mut rf) = real() else { return };
        let mut found: Vec<String> = Vec::new();
        let mut first: Option<Vec<u8>> = None;
        for p in rf.list("Pack/Actor").unwrap().into_iter().filter(|p| p.ends_with(".pack.zs")) {
            let raw: Vec<u8> = rf.read_zs(&p).unwrap();
            let Ok(es) = sarc::parse(&raw) else { continue };
            if let Some(e) = sarc::get(&es, TABLE) {
                match &first {
                    None => first = Some(e.data.clone()),
                    Some(f) => assert_eq!(f, &e.data, "{p}"),
                }
                found.push(p);
            }
        }
        found.sort();
        let mut want: Vec<String> = PACKS.iter().map(|n| pack(n)).collect();
        want.sort();
        assert_eq!(found, want);
    }

    #[test]
    fn half_the_bombs_become_bombchus_and_nothing_else_moves() {
        let Some(mut rf) = real() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pack(PACKS[0])).unwrap()).unwrap();
        let raw: Vec<u8> = sarc::get(&es, TABLE).unwrap().data.clone();
        let was: Vec<(u32, i32)> = items(&raw);
        let out: Vec<u8> = edit_table(&raw).unwrap();
        let now: Vec<(u32, i32)> = items(&out);
        assert_eq!(was.len(), now.len());
        let total = |v: &[(u32, i32)]| -> i32 { v.iter().map(|x| x.1).sum() };
        assert_eq!(total(&was), total(&now), "the other drops keep their odds");
        let bomb = |v: &[(u32, i32)]| -> i32 { v.iter().find(|x| x.0 == BOMB).unwrap().1 };
        let chus: i32 = now.iter().find(|x| x.0 == CHUS).unwrap().1;
        assert!(chus > 0);
        assert_eq!(bomb(&now) + chus, bomb(&was));
        assert!(!now.iter().any(|x| x.0 == STICK), "the Stick entry was the unused one");
        for (a, b) in was.iter().zip(&now) {
            if a.0 != BOMB && a.0 != STICK {
                assert_eq!(a, b);
            }
        }
        assert!(edit_table(&out).is_err(), "a second pass is refused");
        let y: Byml = Byml::parse(&out).unwrap();
        let it: &Node = y.root.get("Items").unwrap().as_arr().unwrap().iter().find(|it| get_u32(it, "Type") == Some(CHUS)).unwrap();
        assert_eq!(it.get("DropActorName").and_then(|x| x.as_str()), Some(""), "a typed drop like the Bombs");
    }

    #[test]
    fn staging_edits_every_pack_once_and_chains_on_staged_files() {
        let Some(mut rf) = real() else { return };
        let none: std::path::PathBuf = std::env::temp_dir().join("ootrr_chu_drops_no_work");
        let mut more: Vec<Out> = Vec::new();
        stage(&mut rf, &mut more, &none).unwrap();
        assert_eq!(more.len(), PACKS.len());
        for o in &more {
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            assert!(items(&sarc::get(&es, TABLE).unwrap().data).iter().any(|x| x.0 == CHUS), "{}", o.path);
            let old: Vec<Entry> = sarc::parse(&rf.read_zs(&o.path).unwrap()).unwrap();
            assert_eq!(es.len(), old.len());
            let moved: Vec<&str> = es.iter().filter(|e| sarc::get(&old, &e.name).is_none_or(|w| w.data != e.data)).map(|e| e.name.as_str()).collect();
            assert_eq!(moved, vec![TABLE], "{}", o.path);
        }
        assert!(stage(&mut rf, &mut more, &none).is_err(), "staged packs are edited, not read again from the game");
    }
}
