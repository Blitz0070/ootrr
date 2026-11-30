//! Builds many pickups in one go.
//!
//! [`super::write::run_with`] and [`super::kit::run_with`] build one pickup each: every call reads
//! and writes the three actor tables and the size table, and carries every earlier pack. That
//! takes over a second each with a few hundred pickups, and an Archipelago room can have that many
//! (crate::ap::pickup). This makes the same packs and rows, and writes each table once.

use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::Byml;
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::pickup_pack::build::{plan_with, Plan};
use crate::pickup_pack::closure::is_byml;
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO};
use crate::pickup_pack::write::{add_rows, start};
use crate::pickup_pack::{kit, lift, meter, model, pack_of, Layers, Spec, BASE, DONOR, PACK_DICT};
use crate::pickup_persist::{respawn_flags, verdict_with, Extra};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst, TABLE_PATH};
use crate::sarc::{self, Entry};
use crate::staging::MARGIN;
use crate::zs;

const TABLES: [&str; 3] = [ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO];

/// A pickup to build from an item. `kit` for one that a Gold Skulltula leaves.
#[derive(Clone, Debug)]
pub struct Job {
    pub spec: Spec,
    pub layers: Layers,
    pub kit: bool,
}

/// The pack of `name`, from the mod in `base` when the game has none.
fn source(rf: &mut Romfs, base: Option<&PB>, name: &str) -> Res<Vec<Entry>> {
    let p: String = pack_of(name);
    let made: Option<&PB> = base.filter(|_| !rf.root.join(&p).is_file());
    sarc::parse(&start(rf, made, &p)?)
}

fn plan(rf: &mut Romfs, base: Option<&PB>, game: &Byml, token: &[Entry], j: &Job) -> Res<(Plan, Layers)> {
    let (s, l): (&Spec, &Layers) = (&j.spec, &j.layers);
    let refuse = |why: &str| E::Msg(format!("{} cannot be built with the others: {why}", s.name));
    if !l.tags.is_empty() || l.ammo || l.magic || meter::applies(&s.item) {
        return Err(refuse("it edits more than its own rows"));
    }
    if rf.root.join(pack_of(&s.name)).is_file() {
        return Err(refuse("the game already ships it"));
    }
    let item: Vec<Entry> = source(rf, base, &s.item)?;
    if kit::shipped(&item) {
        return Err(refuse("it is already a world pickup"));
    }
    let full: Layers = lift::layers_in(game, &s.item, &model::layers_in(rf, game, l));
    let mut packs: Vec<Vec<Entry>> = vec![source(rf, base, BASE)?, source(rf, base, DONOR)?, item];
    if j.kit {
        packs.push(token.to_vec());
    }
    if let Some(m) = l.model.as_deref() {
        let es: Vec<Entry> = source(rf, base, m)?;
        packs.push(es.into_iter().filter(|e| is_byml(&e.data)).collect());
    }
    let pl: Plan = if j.kit { kit::plan_with(&packs, s, &full)? } else { plan_with(&packs, s, &full)? };
    if j.kit {
        kit::verify(&sarc::parse(&pl.sarc)?, &s.name, token)?;
    }
    Ok((pl, full))
}

/// Builds `jobs` on the mod in `base`, and writes them there. With no base it only checks them.
/// Returns what they add, for the checks of the spots that use them.
pub fn run(romfs: &P, base: Option<&PB>, jobs: &[Job]) -> Res<Extra> {
    let mut x: Extra = Extra::default();
    if jobs.is_empty() {
        return Ok(x);
    }
    let mut rf: Romfs = Romfs::open(romfs)?;
    let token: Vec<Entry> = kit::token_pack(&mut rf)?;
    let shared: Vec<String> = if jobs.iter().any(|j| j.kit) {
        kit::clean_base(&rf, base)?;
        kit::world(&mut rf)?;
        kit::shared_files(&token)?
    } else {
        Vec::new()
    };
    let mut raws: Vec<Vec<u8>> = Vec::new();
    for t in TABLES {
        raws.push(start(&mut rf, base, t)?);
    }
    let mut ys: [Byml; 3] = [Byml::parse(&raws[0])?, Byml::parse(&raws[1])?, Byml::parse(&raws[2])?];
    let had: Vec<usize> = ys.iter().map(|y| y.root.as_arr().map_or(0, |a| a.len())).collect();
    let mut rst: Rst = match base.map(|b| b.join(TABLE_PATH)).filter(|p| p.is_file()) {
        Some(p) => Rst::parse(&rf.zs.decompress(&fs::read(p)?)?)?,
        None => rsizetable::load(&mut rf)?,
    };
    let game: Byml = rf.read_byml(ACTOR_INFO)?;
    let id: u32 = dict_id(&rf.read(&pack_of(BASE))?).unwrap_or(PACK_DICT);
    for j in jobs {
        let (pl, l): (Plan, Layers) = plan(&mut rf, base, &game, &token, j)?;
        add_rows(&mut ys, &j.spec, &l, &pl.identity)?;
        rows::need(&ys[2], &pl.identity, POUCH_INFO)?;
        kit::fresh_sizes(&mut rst, &pl, &shared)?;
        x.add_pack(&j.spec.name, &pl.sarc)?;
        if let Some(b) = base {
            fs::write(b.join(pack_of(&j.spec.name)), zs::compress_raw(&pl.sarc, Some(id))?)?;
        }
    }
    for (y, n) in ys.iter().zip(&had) {
        if !rows::sorted(y)? || y.root.as_arr().map_or(0, |a| a.len()) != n + jobs.len() {
            return Err(E::Format("pickups: an actor table is not the one it started from plus one sorted row each"));
        }
    }
    let outs: Vec<Vec<u8>> = ys.iter().map(|y| y.write()).collect::<Res<_>>()?;
    x.add_table(&outs[1])?;
    let flags = respawn_flags(&mut rf)?;
    for j in jobs {
        let v = verdict_with(&mut rf, &flags, &x, &j.spec.name)?;
        if !v.stays() {
            return Err(E::Msg(format!("{} would not stay collected once taken ({})", j.spec.name, v.why())));
        }
    }
    if let Some(b) = base {
        for (i, t) in TABLES.iter().enumerate() {
            let id: Option<u32> = dict_id(&rf.read(t)?);
            fs::write(b.join(t), zs::compress_raw(&outs[i], id)?)?;
            rst.grow(t, raws[i].len() as u64, outs[i].len() as u64, MARGIN)?;
        }
        fs::write(b.join(TABLE_PATH), rst.to_zs()?)?;
    }
    Ok(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modpack::Host;
    use crate::pickup_pack::write::Opts;
    use crate::pickup_pack::Style;

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            return Some(p);
        }
        eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
        None
    }

    fn jobs() -> Vec<Job> {
        let one = |name: &str, kit: bool| Job {
            spec: Spec { item: crate::ap::item::TEMPLATE.to_string(), name: name.to_string(), style: Style::Touch, heap: None },
            layers: Layers { spin: true, model: Some(crate::ap::item::logo::DONOR.to_string()), ..Layers::default() },
            kit,
        };
        vec![one("Obj_AP_0123456789ab", false), one("Obj_AP_0123456789ab_GH", true), one("Obj_AP_ba9876543210", false)]
    }

    /// The mod folder that building the pickups one by one gives.
    fn single(root: &P, load: &P, js: &[Job]) -> PB {
        let mut base: Option<PB> = None;
        for j in js {
            let o: Opts = Opts { host: Host::Longshot, base: base.clone(), rst_from: None, places: Vec::new(), dry: false };
            let d = if j.kit { kit::run_with(root, load, "single", &j.spec, &o, &[], &j.layers) } else { crate::pickup_pack::write::run_with(root, load, "single", &j.spec, &o, &j.layers) };
            base = d.unwrap().root.map(|r| r.join("romfs"));
        }
        base.unwrap()
    }

    #[test]
    fn a_batch_builds_what_one_by_one_builds() {
        let Some(root) = real() else { return };
        let load: PB = std::env::temp_dir().join(format!("ootrr_batch_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let js: Vec<Job> = jobs();
        let want: PB = single(&root, &load, &js[..1]);
        let got: PB = load.join("batch");
        for sub in ["Pack/Actor", "RSDB", "System/Resource"] {
            fs::create_dir_all(got.join(sub)).unwrap();
            for e in fs::read_dir(want.join(sub)).unwrap().flatten() {
                fs::copy(e.path(), got.join(sub).join(e.file_name())).unwrap();
            }
        }
        let want: PB = single(&root, &load, &js);
        let x: Extra = run(&root, Some(&got), &js[1..]).unwrap();
        assert_eq!(x.packs.len(), 2);
        assert!(js[1..].iter().all(|j| x.flags.get(&j.spec.name) == Some(&true)));
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut read = |d: &P, p: &str| rf.zs.decompress(&fs::read(d.join(p)).unwrap()).unwrap();
        let (a, b): (Rst, Rst) = (Rst::parse(&read(&want, TABLE_PATH)).unwrap(), Rst::parse(&read(&got, TABLE_PATH)).unwrap());
        let packs: Vec<String> = js.iter().map(|j| pack_of(&j.spec.name)).collect();
        for p in packs.iter().map(|s| s.as_str()).chain(TABLES) {
            assert_eq!(read(&want, p), read(&got, p), "{p}");
            if !TABLES.contains(&p) {
                assert_eq!(a.get(p), b.get(p), "{p}");
                for e in sarc::parse(&read(&want, p)).unwrap() {
                    assert_eq!(a.get(&e.name), b.get(&e.name), "{}", e.name);
                }
            } else {
                assert!(b.get(p).unwrap() as usize >= read(&got, p).len(), "{p}");
            }
        }
        let dry: Extra = run(&root, None, &js).unwrap();
        assert_eq!(dry.packs.len(), 3);
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn a_pickup_that_edits_other_rows_or_a_shipped_one_is_refused() {
        let Some(root) = real() else { return };
        let mut j: Job = jobs().remove(0);
        j.layers.ammo = true;
        assert!(run(&root, None, &[j.clone()]).unwrap_err().to_string().contains("more than its own rows"));
        j.layers.ammo = false;
        j.spec.item = "Obj_Shield_Deku".to_string();
        assert!(run(&root, None, &[j]).unwrap_err().to_string().contains("already a world pickup"));
    }
}
