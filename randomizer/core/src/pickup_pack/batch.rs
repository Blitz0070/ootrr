use std::collections::{BTreeSet as BS, HashMap as HM};
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::pickup_pack::build::{plan_with, pool_of, Plan};
use crate::pickup_pack::closure::{chain, is_byml};
use crate::pickup_pack::magic;
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO};
use crate::pickup_pack::tag::{self, Table, TAG};
use crate::pickup_pack::write::{add_rows, start};
use crate::pickup_pack::{is_actor_name, kit, lift, model, pack_of, Layers, Spec, BASE, DONOR, PACK_DICT};
use crate::pickup_persist::{flags_of, verdict_with, Extra, Verdict};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst, TABLE_PATH};
use crate::sarc::{self, Entry};
use crate::staging::MARGIN;
use crate::zs;

const TABLES: [&str; 3] = [ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO];

#[derive(Clone, Debug)]
pub struct Job {
    pub spec: Spec,
    pub layers: Layers,
    pub kit: bool,
}

fn put(base: &P, rel: &str, d: &[u8]) -> Res<()> {
    let p: PB = base.join(rel);
    if let Some(dir) = p.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(p, d)?;
    Ok(())
}

fn source(cache: &mut HM<(String, bool), Vec<Entry>>, rf: &mut Romfs, base: Option<&PB>, name: &str, prefer_base: bool) -> Res<Vec<Entry>> {
    let p: String = pack_of(name);
    let from_base: bool = base.is_some_and(|b| b.join(&p).is_file()) && (prefer_base || !rf.has(&p)?);
    let k: (String, bool) = (name.to_string(), from_base);
    if let Some(es) = cache.get(&k) {
        return Ok(es.clone());
    }
    let raw: Vec<u8> = if from_base { start(rf, base, &p)? } else { rf.read_zs(&p)? };
    let es: Vec<Entry> = sarc::parse(&raw)?;
    cache.insert(k, es.clone());
    Ok(es)
}

fn resolve_layers(rf: &Romfs, game: &Byml, jobs: &[Job]) -> Res<Vec<Layers>> {
    jobs.iter()
        .map(|j| {
            let posed: Layers = model::layers_in(rf, game, &j.layers)?;
            Ok(lift::layers_in(game, &j.spec.item, &posed))
        })
        .collect()
}

fn plan(cache: &mut HM<(String, bool), Vec<Entry>>, rf: &mut Romfs, base: Option<&PB>, token: &[Entry], j: &Job, full: &Layers) -> Res<(Plan, bool)> {
    let s: &Spec = &j.spec;
    if !is_actor_name(&s.name) || !is_actor_name(&s.item) {
        return Err(E::Msg(format!("{} or {} is not a plain actor name", s.name, s.item)));
    }
    if rf.has(&pack_of(&s.name))? {
        return Err(E::Msg(format!("the game already ships {}, use that actor", s.name)));
    }
    let p: String = pack_of(&s.item);
    if !rf.has(&p)? && !base.is_some_and(|b| b.join(&p).is_file()) {
        return Err(E::Msg(format!("the game has no actor pack for {}", s.item)));
    }
    let item: Vec<Entry> = source(cache, rf, base, &s.item, !j.kit)?;
    let from_pickup: bool = kit::shipped(&item);
    if !j.kit && from_pickup {
        return Err(E::Msg(format!("{} is already a world pickup, so the thin pickup template does not fit", s.item)));
    }
    if j.kit && from_pickup && full.model.is_some() {
        return Err(E::Format("pickup kit: a shipped pickup keeps its own model, the model layer is only for an item"));
    }
    let mut packs: Vec<Vec<Entry>> = Vec::new();
    if j.kit {
        if !from_pickup {
            packs.push(source(cache, rf, base, BASE, false)?);
            packs.push(source(cache, rf, base, DONOR, false)?);
        } else if !kit::touch(&pool_of(&[item.clone()])?, &s.item)? {
            packs.push(source(cache, rf, base, BASE, false)?);
        }
        packs.push(item);
        packs.push(token.to_vec());
    } else {
        packs.push(source(cache, rf, base, BASE, true)?);
        packs.push(source(cache, rf, base, DONOR, true)?);
        packs.push(item);
    }
    if let Some(m) = full.model.as_deref() {
        let es: Vec<Entry> = source(cache, rf, base, m, !j.kit)?;
        packs.push(es.into_iter().filter(|e| is_byml(&e.data)).collect());
    }
    let pl: Plan = if j.kit { kit::plan_with(&packs, s, full)? } else { plan_with(&packs, s, full)? };
    if j.kit {
        kit::verify(&sarc::parse(&pl.sarc)?, &s.name, token)?;
    }
    if full.magic {
        let es: Vec<Entry> = sarc::parse(&pl.sarc)?;
        let pool: crate::pickup_pack::closure::Pool = pool_of(&[es])?;
        let own: String = magic::table_file(&s.name);
        let points: bool = chain(&pool, &s.name)?.comps.get(magic::TABLE_REF).map(|v| v.as_str()) == Some(format!("?{own}").as_str());
        let held: bool = pool.get(&own).is_some() && pl.fresh.iter().any(|f| f.0 == own);
        if !points || !held {
            return Err(E::Format("audit: the game parameter table of the pack does not match the magic layer"));
        }
    }
    Ok((pl, from_pickup))
}

fn old_len(rf: &mut Romfs, base: &P, modded: bool, path: &str, first: &[u8]) -> Res<usize> {
    if !modded && base.join(path).is_file() {
        return Ok(rf.read_zs(path)?.len());
    }
    Ok(first.len())
}

pub fn run(romfs: &P, base: Option<&PB>, jobs: &[Job]) -> Res<Extra> {
    let mut x: Extra = Extra::default();
    if jobs.is_empty() {
        return Ok(x);
    }
    let mut rf: Romfs = Romfs::open(romfs)?;
    let has_kit: bool = jobs.iter().any(|j| j.kit);
    let token: Vec<Entry> = if has_kit { kit::token_pack(&mut rf)? } else { Vec::new() };
    let shared: Vec<String> = if has_kit {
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
    let names: BS<&str> = jobs.iter().map(|j| j.spec.name.as_str()).collect();
    let had: Vec<(usize, usize)> = ys
        .iter()
        .map(|y| {
            let list: &[Node] = y.root.as_arr().unwrap_or(&[]);
            let seen: usize = list.iter().filter(|r| rows::id(r).is_some_and(|i| names.contains(i))).count();
            (list.len(), seen)
        })
        .collect();
    let rst_path: Option<PB> = base.map(|b| b.join(TABLE_PATH)).filter(|p| p.is_file());
    let modded: bool = rst_path.is_some();
    let mut rst: Rst = match rst_path {
        Some(p) => Rst::parse(&rf.zs.decompress(&fs::read(p)?)?)?,
        None => rsizetable::load(&mut rf)?,
    };
    let has_tags: bool = jobs.iter().any(|j| !j.layers.tags.is_empty());
    let (tag_raw, mut tags): (Vec<u8>, Option<Table>) = if has_tags {
        let raw: Vec<u8> = start(&mut rf, base, TAG)?;
        let t: Table = Table::parse(&raw)?;
        (raw, Some(t))
    } else {
        (Vec::new(), None)
    };
    let base_has_actor: bool = base.is_some_and(|b| b.join(ACTOR_INFO).is_file());
    let fulls: Vec<Layers> = if base_has_actor {
        let game: Byml = rf.read_byml(ACTOR_INFO)?;
        resolve_layers(&rf, &game, jobs)?
    } else {
        resolve_layers(&rf, &ys[0], jobs)?
    };
    let id: u32 = dict_id(&rf.read(&pack_of(BASE))?).unwrap_or(PACK_DICT);
    let mut cache: HM<(String, bool), Vec<Entry>> = HM::new();
    for (j, full) in jobs.iter().zip(fulls) {
        let (pl, from_pickup): (Plan, bool) = plan(&mut cache, &mut rf, base, &token, j, &full)?;
        if j.kit && from_pickup {
            kit::copy_rows(&mut ys, &pl)?;
        } else {
            add_rows(&mut ys, &j.spec, &full, &pl.identity)?;
        }
        rows::need(&ys[2], &pl.identity, POUCH_INFO)?;
        if !full.tags.is_empty()
            && let Some(t) = tags.as_mut()
        {
            *t = tag::add(t, &j.spec.item, &j.spec.name, &full.tags)?;
        }
        kit::fresh_sizes(&mut rst, &pl, &shared)?;
        x.add_pack(&j.spec.name, &pl.sarc)?;
        if let Some(b) = base {
            put(b, &pack_of(&j.spec.name), &zs::compress_raw(&pl.sarc, Some(id))?)?;
        }
    }
    for (y, &(n, seen)) in ys.iter().zip(&had) {
        if !rows::sorted(y)? || y.root.as_arr().map_or(0, |a| a.len()) + seen != n + names.len() {
            return Err(E::Format("pickups: an actor table is not the one it started from plus one sorted row each"));
        }
    }
    if let Some(t) = &tags {
        if !t.sorted() {
            return Err(E::Format("pickups: the tag table is not sorted"));
        }
        for j in jobs.iter().filter(|j| !j.layers.tags.is_empty()) {
            let want: BS<&str> = j.layers.tags.iter().map(|s| s.as_str()).collect();
            let got: Vec<String> = t.tags_of(&j.spec.name);
            if t.find(&j.spec.name).is_none() || got.iter().map(|s| s.as_str()).collect::<BS<&str>>() != want {
                return Err(E::Msg(format!("pickups: the tag row of {} holds {got:?}", j.spec.name)));
            }
        }
    }
    x.flags.extend(flags_of(&ys[1])?);
    let empty: HM<String, bool> = HM::new();
    for j in jobs {
        let v: Verdict = verdict_with(&mut rf, &empty, &x, &j.spec.name)?;
        if !v.stays() {
            return Err(E::Msg(format!("{} would not stay collected once taken ({})", j.spec.name, v.why())));
        }
    }
    if let Some(b) = base {
        for (i, t) in TABLES.iter().enumerate() {
            let out: Vec<u8> = ys[i].write()?;
            let id: Option<u32> = dict_id(&rf.read(t)?);
            put(b, t, &zs::compress_raw(&out, id)?)?;
            let old: usize = old_len(&mut rf, b, modded, t, &raws[i])?;
            rst.grow(t, old as u64, out.len() as u64, MARGIN)?;
        }
        if let Some(t) = &tags {
            let out: Vec<u8> = t.write()?;
            let id: Option<u32> = dict_id(&rf.read(TAG)?);
            put(b, TAG, &zs::compress_raw(&out, id)?)?;
            let old: usize = old_len(&mut rf, b, modded, TAG, &tag_raw)?;
            rst.grow(TAG, old as u64, out.len() as u64, MARGIN)?;
        }
        put(b, TABLE_PATH, &rst.to_zs()?)?;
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
    fn a_batch_with_every_layer_builds_what_one_by_one_builds() {
        let Some(root) = real() else { return };
        let load: PB = std::env::temp_dir().join(format!("ootrr_batch_layers_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let js: Vec<Job> = vec![
            Job {
                spec: Spec { item: "Item_Hookshot".to_string(), name: "Obj_Hookshot".to_string(), style: Style::Touch, heap: Some(199928) },
                layers: Layers { spin: true, ..Layers::default() },
                kit: false,
            },
            Job {
                spec: Spec { item: "Item_Hammer".to_string(), name: "Obj_Hammer_GH".to_string(), style: Style::Touch, heap: Some(199928) },
                layers: Layers { spin: true, ..Layers::default() },
                kit: true,
            },
            Job {
                spec: Spec { item: "Item_Range_Bow".to_string(), name: "Obj_Range_Bow".to_string(), style: Style::Touch, heap: Some(199928) },
                layers: Layers { ammo: true, spin: true, ..Layers::default() },
                kit: false,
            },
            Job {
                spec: Spec { item: "Item_FairyBless_MP".to_string(), name: "Obj_FairyBless_MP".to_string(), style: Style::Touch, heap: None },
                layers: Layers { magic: true, spin: true, ..Layers::default() },
                kit: false,
            },
            Job {
                spec: Spec { item: "Item_DinFire".to_string(), name: "Obj_DinFire".to_string(), style: Style::Touch, heap: Some(199928) },
                layers: Layers { spin: true, ..Layers::default() },
                kit: false,
            },
            Job {
                spec: Spec { item: "Item_Bottle_Letter".to_string(), name: "Obj_Bottle_LetterLand".to_string(), style: Style::Touch, heap: None },
                layers: Layers { tags: vec!["LetterBottle".to_string()], spin: true, ..Layers::default() },
                kit: false,
            },
            Job {
                spec: Spec { item: "Item_Ocarina_Time".to_string(), name: "Obj_Ocarina_TimeLand".to_string(), style: Style::Touch, heap: None },
                layers: Layers { model: Some("Dm_Item_Ocarina_Time".to_string()), spin: true, ..Layers::default() },
                kit: false,
            },
            Job {
                spec: Spec { item: "Item_Dungeon_Compass".to_string(), name: "Obj_Map_FireTemple".to_string(), style: Style::Touch, heap: None },
                layers: Layers { model: Some("Item_Dungeon_Map".to_string()), own: true, spin: true, ..Layers::default() },
                kit: false,
            },
            Job {
                spec: Spec { item: "Item_Dungeon_SmallKey".to_string(), name: "Obj_OOTRR_SmallKey_FireTemple".to_string(), style: Style::Press, heap: Some(199928) },
                layers: Layers { spin: true, ..Layers::default() },
                kit: false,
            },
        ];
        let want: PB = single(&root, &load, &js);
        let got: PB = load.join("batch");
        fs::create_dir_all(&got).unwrap();
        let x: Extra = run(&root, Some(&got), &js).unwrap();
        assert_eq!(x.packs.len(), js.len());
        assert!(js.iter().all(|j| x.flags.get(&j.spec.name) == Some(&true)));
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut read = |d: &P, p: &str| rf.zs.decompress(&fs::read(d.join(p)).unwrap()).unwrap();
        let (a, b): (Rst, Rst) = (Rst::parse(&read(&want, TABLE_PATH)).unwrap(), Rst::parse(&read(&got, TABLE_PATH)).unwrap());
        let packs: Vec<String> = js.iter().map(|j| pack_of(&j.spec.name)).collect();
        for p in packs.iter().map(|s| s.as_str()).chain(TABLES).chain([TAG]) {
            assert_eq!(read(&want, p), read(&got, p), "{p}");
            if !TABLES.contains(&p) && p != TAG {
                assert_eq!(a.get(p), b.get(p), "{p}");
                for e in sarc::parse(&read(&want, p)).unwrap() {
                    assert_eq!(a.get(&e.name), b.get(&e.name), "{}", e.name);
                }
            } else {
                assert!(b.get(p).unwrap() as usize >= read(&got, p).len(), "{p}");
            }
        }
        assert_eq!(a.get(TAG), b.get(TAG));
        let dry: Extra = run(&root, None, &js).unwrap();
        assert_eq!(dry.packs.len(), js.len());
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn a_bad_layer_or_shipped_pickup_is_refused() {
        let Some(root) = real() else { return };
        let mut j: Job = jobs().remove(0);
        j.layers.ammo = true;
        assert!(run(&root, None, &[j.clone()]).unwrap_err().to_string().contains("no starting bag"));
        j.layers.ammo = false;
        j.kit = true;
        j.layers.tags = vec!["LetterBottle".to_string()];
        assert!(run(&root, None, &[j.clone()]).unwrap_err().to_string().contains("model layer"));
        j.kit = false;
        j.layers.tags.clear();
        j.spec.item = "Obj_Shield_Deku".to_string();
        assert!(run(&root, None, &[j]).unwrap_err().to_string().contains("already a world pickup"));
    }
}
