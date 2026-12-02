use std::collections::BTreeSet as BS;
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::msbt::Msbt;
use crate::pickup_pack::actor::{own_name_ref, pouch_file, NAME_REF, POUCH_ACTOR, POUCH_REF};
use crate::pickup_pack::closure::{actor_file, local, work};
use crate::pickup_pack::kit::AT_MAX;
use crate::pickup_pack::pack_of;
use crate::pickup_pack::rows::{self, ACTOR_INFO, ACTOR_NAME, DEAL, GAME_ACTOR_INFO, POUCH_INFO, QUIET_DEAL, ROW_ID, STOCK};
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst, TABLE_PATH};
use crate::sarc;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::edit::Built;
use crate::slice::silver::{room, Room, CONTENT};
use crate::zs;

pub const PREFIX: &str = "TBox_Silver_";
pub const MAX_NAME: usize = 24;
pub const ITEM_NAME: &str = "Silver Rupee";
pub const TABLES: [&str; 3] = [ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO];
pub const RUPEE_POUCH: &str = "Component/PouchContentParam/RupeeDefault.game__component__PouchContentParam.bgyml";
pub const QUIET: &str = "Item_Dungeon_Compass";
pub const CATEGORY: &str = "PouchCategory";
pub const KEY_ITEM: &str = "KeyItem";
pub const RUPEE_ROW: [&str; 2] = ["MaxNumGameData", "SmallBagActor"];
pub const RUPEE_PARAM: [&str; 4] = ["MaxNumGameData", "SmallBagActor", "PickedUpEmitXlinkKey", "IsAutoSaveAfterPlayGet"];
pub const GET_TYPE: &str = "GetType";
pub const SPECIAL: &str = "SpecialDeal";
pub const LOOK: &str = "Obj_RupeeToken_Silver";
pub const LOOK_MODEL: &str = "Component/ModelInfo/Obj_RupeeToken_Silver.engine__component__ModelInfo.bgyml";
pub const MODEL_REF: &str = "ModelInfoRef";
pub const PLAIN: &str = "TBox_Rupee_Gold";
pub const FMDB: &str = "FmdbName";
pub const TINT_NAME: &str = "ModelVariationFmabName";
pub const TINTS: &str = "ModelVariationAnims";
pub const HEAPS: [&str; 2] = ["InstanceHeapSize", "PreActorRenderInfoHeapSize"];

pub fn name(tag: &str) -> String {
    format!("{PREFIX}{tag}")
}

pub fn fresh(n: &str) -> [String; 2] {
    [actor_file(n), pouch_file(n)]
}

pub fn quiet_of(raw: &[u8]) -> Res<Vec<u8>> {
    let es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let f: String = pouch_file(QUIET);
    Ok(sarc::get(&es, &f).ok_or_else(|| E::Msg(format!("silver: {QUIET} has no pouch parameters")))?.data.clone())
}

pub fn pouch(quiet: &[u8], n: &str) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(quiet)?;
    if y.root.get(SPECIAL) != Some(&Node::U32(crate::flags::hash_name(QUIET_DEAL))) {
        return Err(E::Msg(format!("silver: {QUIET} is not {QUIET_DEAL} in its pouch parameters, the game files differ")));
    }
    y.root.remove(GET_TYPE);
    y.root.set(POUCH_ACTOR, Node::Str(work(&actor_file(n))));
    y.root.set(AT_MAX, Node::Bool(true));
    y.write()
}

pub fn model_of(raw: &[u8]) -> Res<Vec<u8>> {
    let es: Vec<sarc::Entry> = sarc::parse(raw)?;
    Ok(sarc::get(&es, LOOK_MODEL).ok_or_else(|| E::Msg(format!("silver: {LOOK} has no model parameters")))?.data.clone())
}

pub fn clone_pack(raw: &[u8], quiet: &[u8], model: &[u8], tag: &str) -> Res<Vec<u8>> {
    let n: String = name(tag);
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let from: String = actor_file(CONTENT);
    let mut y: Byml = Byml::parse(&sarc::get(&es, &from).ok_or_else(|| E::Msg(format!("silver: {CONTENT} has no actor parameter file")))?.data)?;
    let c: &mut Node = y.root.get_mut("Components").ok_or_else(|| E::Msg(format!("silver: {CONTENT} has no components")))?;
    if c.get(POUCH_REF).and_then(Node::as_str) != Some(local(RUPEE_POUCH).as_str()) {
        return Err(E::Msg(format!("silver: {CONTENT} does not name {RUPEE_POUCH}, the game files differ")));
    }
    c.set(NAME_REF, Node::Str(own_name_ref(&n)));
    c.set(POUCH_REF, Node::Str(local(&pouch_file(&n))));
    c.set(MODEL_REF, Node::Str(local(LOOK_MODEL)));
    es.retain(|e| e.name != from && e.name != RUPEE_POUCH);
    sarc::set(&mut es, &actor_file(&n), y.write()?);
    sarc::set(&mut es, &pouch_file(&n), pouch(quiet, &n)?);
    sarc::set(&mut es, LOOK_MODEL, model.to_vec());
    sarc::write(&es)
}

pub fn quiet_row(r: &mut Node) {
    rows::quiet(r);
    r.set(CATEGORY, Node::Str(KEY_ITEM.to_string()));
    for k in RUPEE_ROW {
        r.remove(k);
    }
}

pub fn add_rows(tables: &mut [Vec<u8>; 3], tag: &str) -> Res<()> {
    let n: String = name(tag);
    for (i, t) in TABLES.iter().enumerate() {
        let mut y: Byml = Byml::parse(&tables[i])?;
        if rows::find(&y, &n).is_some() {
            return Err(E::Msg(format!("silver: {n} already has a row in {t}, a second patch is refused")));
        }
        let mut r: Node = rows::need(&y, CONTENT, t)?.clone();
        r.set(ROW_ID, Node::Str(n.clone()));
        if *t == ACTOR_INFO {
            r.set(ACTOR_NAME, Node::Str(n.clone()));
            let like: Node = rows::need(&y, PLAIN, t)?.clone();
            let look: Node = rows::need(&y, LOOK, t)?.clone();
            let fmdb: Node = look.get(FMDB).cloned().ok_or_else(|| E::Msg(format!("silver: {LOOK} names no model")))?;
            r.set(FMDB, fmdb);
            r.remove(TINT_NAME);
            for k in HEAPS {
                let v: Node = like.get(k).cloned().ok_or_else(|| E::Msg(format!("silver: {PLAIN} has no {k}")))?;
                r.set(k, v);
            }
        }
        if *t == GAME_ACTOR_INFO {
            r.remove(TINTS);
        }
        if *t == POUCH_INFO {
            quiet_row(&mut r);
        }
        rows::insert(&mut y, r)?;
        tables[i] = y.write()?;
    }
    Ok(())
}

pub fn put_text(m: &mut Msbt, n: &str, title: &str, msg: &str) -> Res<()> {
    m.put_markup(&format!("{n}_Name"), title)?;
    m.put_markup(&format!("{n}_GetMessage"), msg)?;
    let cap: Vec<u8> = m.raw(&format!("{QUIET}_GetCaption")).map(|x| x.to_vec()).ok_or_else(|| E::Msg(format!("{QUIET} has no get caption")))?;
    let label: String = format!("{n}_GetCaption");
    if m.raw(&label).is_none() {
        m.add_raw(&label, cap)?;
    }
    Ok(())
}

pub fn put_texts(m: &mut Msbt, tag: &str) -> Res<()> {
    let r: &Room = room(tag).ok_or_else(|| E::Msg(format!("{tag} is not a silver rupee room")))?;
    put_text(m, &name(tag), ITEM_NAME, r.text)
}

pub fn open_state(rf: &mut Romfs, base: &P) -> Res<(Rst, [Vec<u8>; 3], [Option<u32>; 3])> {
    let tp: PB = base.join(TABLE_PATH);
    let rst: Rst = if tp.is_file() { Rst::parse(&rf.zs.decompress(&fs::read(&tp)?)?)? } else { rsizetable::load(rf)? };
    let mut tables: [Vec<u8>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut dicts: [Option<u32>; 3] = [None; 3];
    for (i, t) in TABLES.iter().enumerate() {
        (tables[i], dicts[i]) = load(rf, base, t)?;
    }
    Ok((rst, tables, dicts))
}

pub fn save_state(base: &P, rst: &Rst, tables: &[Vec<u8>; 3], dicts: &[Option<u32>; 3]) -> Res<()> {
    for (i, t) in TABLES.iter().enumerate() {
        write(base, t, &tables[i], dicts[i])?;
    }
    let tp: PB = base.join(TABLE_PATH);
    if let Some(d) = tp.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&tp, rst.to_zs()?)?;
    Ok(())
}

pub fn record_pack(rst: &mut Rst, base: &P, peers: &[(String, usize)], n: &str, raw: &[u8], dict: Option<u32>, extra: &[String]) -> Res<()> {
    let es: Vec<sarc::Entry> = sarc::parse(raw)?;
    for path in extra {
        let len: usize = sarc::get(&es, path).map(|e| e.data.len()).ok_or_else(|| E::Msg(format!("{n} lacks {path}")))?;
        rst.set_size(path, file_size(rst, peers, path, len)?)?;
    }
    rst.set_size(&pack_of(n), pack_size(raw.len())?)?;
    write(base, &pack_of(n), raw, dict)
}

pub fn check_quiet_packs(rf: &mut Romfs, base: &P, names: &[String], extra: &dyn Fn(&Rst, &[sarc::Entry], &Byml, &str) -> Res<()>) -> Res<()> {
    let rst: Rst = Rst::parse(&rf.zs.decompress(&fs::read(base.join(TABLE_PATH))?)?)?;
    let mut ys: Vec<Byml> = Vec::new();
    for t in TABLES {
        ys.push(Byml::parse(&load(rf, base, t)?.0)?);
    }
    for n in names {
        let raw: Vec<u8> = rf.zs.decompress(&fs::read(base.join(pack_of(n)))?)?;
        if rst.get(&pack_of(n)) != Some(pack_size(raw.len())?) {
            return Err(E::Msg(format!("{n} has the wrong size table entry")));
        }
        let es: Vec<sarc::Entry> = sarc::parse(&raw)?;
        let y: Byml = Byml::parse(&sarc::get(&es, &actor_file(n)).ok_or_else(|| E::Msg(format!("{n} has no actor parameter file")))?.data)?;
        let c: Option<&Node> = y.root.get("Components");
        let text = |k: &str| c.and_then(|c| c.get(k)).and_then(Node::as_str).map(str::to_string);
        if text(NAME_REF) != Some(own_name_ref(n)) || text(POUCH_REF) != Some(local(&pouch_file(n))) {
            return Err(E::Msg(format!("{n} does not name its own name and pouch files")));
        }
        for path in fresh(n) {
            if rst.get(&path).is_none() {
                return Err(E::Msg(format!("{path} has no size table entry")));
            }
        }
        extra(&rst, &es, &y, n)?;
        quiet_check(&es, &ys[2], n)?;
        if rows::find(&ys[0], n).and_then(|r| r.get(ACTOR_NAME)).and_then(Node::as_str) != Some(n.as_str()) {
            return Err(E::Msg(format!("{n} does not name itself in the actor table, its chest text would be another item's")));
        }
        for (i, t) in TABLES.iter().enumerate() {
            if rows::find(&ys[i], n).is_none() {
                return Err(E::Msg(format!("{n} has no row in {t}")));
            }
        }
    }
    for y in &ys {
        if !rows::sorted(y)? {
            return Err(E::Format("an actor table is no longer sorted"));
        }
    }
    Ok(())
}

pub fn load(rf: &mut Romfs, base: &P, path: &str) -> Res<(Vec<u8>, Option<u32>)> {
    let p: PB = base.join(path);
    let z: Vec<u8> = if p.is_file() { fs::read(&p)? } else { rf.read(path)? };
    Ok((rf.zs.decompress(&z)?, zs::dict_of(&z)))
}

pub fn write(base: &P, path: &str, raw: &[u8], dict: Option<u32>) -> Res<()> {
    let p: PB = base.join(path);
    if let Some(d) = p.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&p, zs::compress_raw(raw, dict)?)?;
    Ok(())
}

pub fn stage(rf: &mut Romfs, base: &P, tags: &BS<&'static str>) -> Res<Vec<String>> {
    if tags.is_empty() {
        return Ok(Vec::new());
    }
    let (mut rst, mut tables, dicts): (Rst, [Vec<u8>; 3], [Option<u32>; 3]) = open_state(rf, base)?;
    let vz: Vec<u8> = rf.read(&pack_of(CONTENT))?;
    let vanilla: Vec<u8> = rf.zs.decompress(&vz)?;
    let peers: Vec<(String, usize)> = sarc::parse(&vanilla)?.into_iter().map(|e| (e.name, e.data.len())).collect();
    let quiet: Vec<u8> = quiet_of(&rf.read_zs(&pack_of(QUIET))?)?;
    let model: Vec<u8> = model_of(&rf.read_zs(&pack_of(LOOK))?)?;
    let mut made: Vec<String> = Vec::new();
    for tag in tags {
        let n: String = name(tag);
        if n.len() > MAX_NAME {
            return Err(E::Msg(format!("silver: the chest content name {n} is too long")));
        }
        let raw: Vec<u8> = clone_pack(&vanilla, &quiet, &model, tag)?;
        record_pack(&mut rst, base, &peers, &n, &raw, zs::dict_of(&vz), &fresh(&n))?;
        add_rows(&mut tables, tag)?;
        made.push(n);
    }
    save_state(base, &rst, &tables, &dicts)?;
    Ok(made)
}

pub fn check(rf: &mut Romfs, base: &P, names: &[String]) -> Res<()> {
    check_quiet_packs(rf, base, names, &|rst: &Rst, es: &[sarc::Entry], y: &Byml, n: &str| {
        let model: Option<&str> = y.root.get("Components").and_then(|c| c.get(MODEL_REF)).and_then(Node::as_str);
        if model != Some(local(LOOK_MODEL).as_str()) || sarc::get(es, LOOK_MODEL).is_none() || rst.get(LOOK_MODEL).is_none() {
            return Err(E::Msg(format!("silver: {n} does not look like a silver rupee")));
        }
        Ok(())
    })
}

pub fn quiet_check(es: &[sarc::Entry], pouches: &Byml, n: &str) -> Res<()> {
    let f: String = pouch_file(n);
    let y: Byml = Byml::parse(&sarc::get(es, &f).ok_or_else(|| E::Msg(format!("silver: {n} lacks {f}")))?.data)?;
    let who: Option<&str> = y.root.get(POUCH_ACTOR).and_then(Node::as_str);
    if who != Some(work(&actor_file(n)).as_str()) || y.root.get(SPECIAL) != Some(&Node::U32(crate::flags::hash_name(QUIET_DEAL))) {
        return Err(E::Msg(format!("silver: {n} is not its own quiet pouch item")));
    }
    if RUPEE_PARAM.iter().any(|k| y.root.get(k).is_some()) || sarc::get(es, RUPEE_POUCH).is_some() {
        return Err(E::Msg(format!("silver: {n} still carries the green rupee's pouch parameters")));
    }
    let r: &Node = rows::find(pouches, n).ok_or_else(|| E::Msg(format!("silver: {n} has no pouch row")))?;
    let text = |k: &str| r.get(k).and_then(Node::as_str);
    if text(DEAL) != Some(QUIET_DEAL) || text(CATEGORY) != Some(KEY_ITEM) || r.get(STOCK).is_some() || RUPEE_ROW.iter().any(|k| r.get(k).is_some()) {
        return Err(E::Msg(format!("silver: {n} still has a green rupee's pouch row")));
    }
    Ok(())
}

pub fn wanted(d: &Data, seed: &SeedFile) -> Res<BS<&'static str>> {
    Ok(crate::slice::silver::grants(d, seed)?.into_values().collect())
}

pub fn after(seed: &SeedFile, romfs: &P, mut b: Built) -> Res<Built> {
    let d: Data = Data::load()?;
    let tags: BS<&'static str> = wanted(&d, seed)?;
    if tags.is_empty() {
        return Ok(b);
    }
    let mut rf: Romfs = Romfs::open(romfs)?;
    let base: PB = b.root.join("romfs");
    let made: Vec<String> = stage(&mut rf, &base, &tags)?;
    check(&mut rf, &base, &made)?;
    b.counts.files += made.len();
    b.report.push_str(&report(&made));
    b.report.push('\n');
    Ok(b)
}

pub fn report(names: &[String]) -> String {
    format!("Silver Rupee items in chests use their own chest content actors ({}): a copy of the green rupee's with the silver rupee's model, as its own pouch item that adds nothing, whose get window says the Silver Rupee line.", names.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slice::silver::ROOMS;

    #[test]
    fn every_content_name_fits() {
        for r in &ROOMS {
            assert!(name(r.tag).len() <= MAX_NAME, "{}", r.tag);
        }
    }

    #[test]
    fn the_content_is_its_own_quiet_key_item_and_not_a_rupee() {
        let mut q: Node = Node::Map(Vec::new());
        q.set(SPECIAL, Node::U32(crate::flags::hash_name(QUIET_DEAL)));
        q.set(GET_TYPE, Node::U32(1));
        let raw: Vec<u8> = Byml { root: q.clone(), version: 7, big: false }.write().unwrap();
        let y: Byml = Byml::parse(&pouch(&raw, &name("Well")).unwrap()).unwrap();
        assert_eq!(y.root.get(POUCH_ACTOR).and_then(Node::as_str), Some("Work/Actor/TBox_Silver_Well.engine__actor__ActorParam.gyml"));
        assert_eq!(y.root.get(AT_MAX), Some(&Node::Bool(true)));
        assert!(y.root.get(GET_TYPE).is_none());
        q.set(SPECIAL, Node::U32(0));
        let loud: Vec<u8> = Byml { root: q, version: 7, big: false }.write().unwrap();
        assert!(pouch(&loud, &name("Well")).is_err());
        let mut r: Node = rows::tests::row(CONTENT, &[("MaxNumGameData", Node::Str("Rupee".to_string())), (CATEGORY, Node::Str("Rupee".to_string())), ("PouchGetType", Node::Str("Small".to_string())), (DEAL, Node::Str("None".to_string())), (STOCK, Node::Bool(true)), ("SmallBagActor", Node::Str("x".to_string()))]);
        quiet_row(&mut r);
        assert_eq!(r, rows::tests::row(CONTENT, &[(CATEGORY, Node::Str(KEY_ITEM.to_string())), ("PouchGetType", Node::Str("Small".to_string())), (DEAL, Node::Str(QUIET_DEAL.to_string()))]));
    }

    fn romfs() -> Option<PB> {
        std::env::var_os("OOTRR_ROMFS").map(PB::from)
    }

    #[test]
    fn staged_contents_pass_the_check_and_a_second_patch_is_refused() {
        let Some(game) = romfs() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&game).unwrap();
        let base: PB = std::env::temp_dir().join(format!("ootrr-silver-box-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let tags: BS<&'static str> = ROOMS.iter().map(|r| r.tag).collect();
        let made: Vec<String> = stage(&mut rf, &base, &tags).unwrap();
        assert_eq!(made.len(), ROOMS.len());
        check(&mut rf, &base, &made).unwrap();
        let vanilla: Vec<sarc::Entry> = sarc::parse(&rf.read_zs(&pack_of(CONTENT)).unwrap()).unwrap();
        for n in &made {
            let es: Vec<sarc::Entry> = sarc::parse(&rf.zs.decompress(&fs::read(base.join(pack_of(n))).unwrap()).unwrap()).unwrap();
            for e in &vanilla {
                if e.name != actor_file(CONTENT) && e.name != RUPEE_POUCH {
                    assert_eq!(sarc::get(&es, &e.name).map(|x| &x.data), Some(&e.data), "{n} {}", e.name);
                }
            }
        }
        let token: Vec<sarc::Entry> = sarc::parse(&rf.read_zs(&pack_of(LOOK)).unwrap()).unwrap();
        let infos: Byml = Byml::parse(&load(&mut rf, &base, ACTOR_INFO).unwrap().0).unwrap();
        let games: Byml = Byml::parse(&load(&mut rf, &base, GAME_ACTOR_INFO).unwrap().0).unwrap();
        for n in &made {
            let es: Vec<sarc::Entry> = sarc::parse(&rf.zs.decompress(&fs::read(base.join(pack_of(n))).unwrap()).unwrap()).unwrap();
            let y: Byml = Byml::parse(&sarc::get(&es, &actor_file(n)).unwrap().data).unwrap();
            assert_eq!(y.root.get("Components").and_then(|c| c.get(MODEL_REF)).and_then(Node::as_str), Some(local(LOOK_MODEL).as_str()), "{n} is not green");
            assert_eq!(sarc::get(&es, LOOK_MODEL).map(|e| &e.data), sarc::get(&token, LOOK_MODEL).map(|e| &e.data), "{n}");
            let a: &Node = rows::find(&infos, n).unwrap();
            assert_eq!(a.get(FMDB).and_then(Node::as_str), Some(LOOK), "{n}");
            assert_eq!(a.get(ACTOR_NAME).and_then(Node::as_str), Some(n.as_str()), "{n} would show the green rupee's get text");
            assert!(a.get(TINT_NAME).is_none(), "{n}");
            assert!(rows::find(&games, n).unwrap().get(TINTS).is_none(), "{n}");
        }
        assert!(stage(&mut rf, &base, &tags).is_err());
        let _ = fs::remove_dir_all(&base);
    }
}
