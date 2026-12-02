//! The actor class of a gold twin: the game's pack with the actor file under the twin's name and
//! a model info that names the gold project, plus a copy of each table row of the game's actor.
//! The twin respawns like the `_Respawn` pots of the game, which differ from the plain pots in
//! three things: the game data setting, the death parameter and the missing `IsRespawn`.

use std::path::Path as P;

use super::Kind;
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::pickup_pack::actor::MODEL_REF;
use crate::pickup_pack::build::pool_of;
use crate::pickup_pack::closure::{actor_file, chain, local, norm, Pool, COMPONENTS};
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO};
use crate::pickup_pack::tag::{Table, TAG};
use crate::pickup_pack::write::start;
use crate::pickup_pack::{pack_of, PACK_DICT};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::{edit_staged, Out};
use crate::zs;

pub const PROJECT: &str = "ModelProjectName";
pub const FMDB: &str = "FmdbName";
pub const SETTING: &str = "ActorGameDataSetting";
pub const ALWAYS: &str = "?Component/ActorGameDataSetting/AlwaysRespawn.game__component__ActorGameDataSetting.bgyml";
pub const DEATH: &str = "DeathRef";
/// The pot the respawning setup is taken from, and the two death files it carries for it.
pub const DONOR: &str = "Obj_Pot_A_02_Respawn";
pub const DEATHS: [&str; 2] = [
    "Component/DeathParam/Obj_AllowDeathDuringEventIfNotAffiliationAIGroup_AlwaysRespawn.game__component__DeathParam.bgyml",
    "Component/DeathParam/Obj_AllowDeathDuringEventIfNotAffiliationAIGroup.game__component__DeathParam.bgyml",
];
pub const TABLES: [&str; 2] = [ACTOR_INFO, GAME_ACTOR_INFO];

pub fn info_path(name: &str) -> String {
    format!("Component/ModelInfo/{name}.engine__component__ModelInfo.bgyml")
}

/// The game file whose size-table entry the twin's actor file is sized from.
pub fn inner_peer(path: &str) -> Option<String> {
    super::KINDS.iter().find(|k| actor_file(&k.name()) == path).map(|k| actor_file(k.from))
}

fn bad(k: &Kind, what: &str) -> E {
    E::Msg(format!("gold twins: {} {what}, the game files differ", k.from))
}

/// The death files of the respawning pot, after a check that it is set up as expected.
pub fn deaths(rf: &mut Romfs) -> Res<Vec<Entry>> {
    let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(DONOR))?)?;
    let c = chain(&pool_of(&[es.clone()])?, DONOR)?.comps;
    if c.get(SETTING).map(|s| s.as_str()) != Some(ALWAYS) || c.get(DEATH).map(|s| s.as_str()) != Some(local(DEATHS[0]).as_str()) {
        return Err(E::Msg(format!("gold twins: {DONOR} is not set up to always respawn, the game files differ")));
    }
    DEATHS.iter().map(|d| sarc::get(&es, d).cloned().ok_or_else(|| E::Msg(format!("gold twins: {DONOR} has no {d}, the game files differ")))).collect()
}

/// The twin's pack, made from the pack of the game's actor and the death files of `deaths`.
pub fn twin(src: &[Entry], k: &Kind, deaths: &[Entry]) -> Res<Vec<Entry>> {
    let name: String = k.name();
    let p: Pool = pool_of(&[src.to_vec()])?;
    let file: String = chain(&p, k.from)?.comps.get(MODEL_REF).and_then(|r| norm(r)).ok_or_else(|| bad(k, "has no model"))?;
    let mut info: Byml = p.byml(&file)?;
    if info.root.get(PROJECT).and_then(|v| v.as_str()) != Some(k.project) || info.root.get(FMDB).and_then(|v| v.as_str()) != Some(k.fmdb) {
        return Err(bad(k, "shows another model"));
    }
    info.root.set(PROJECT, Node::Str(k.gold_project()));
    let (from, to): (String, String) = (actor_file(k.from), actor_file(&name));
    let mut es: Vec<Entry> = src.to_vec();
    if sarc::get(&es, &to).is_some() || sarc::get(&es, &info_path(&name)).is_some() {
        return Err(bad(k, "already has a gold twin in its pack"));
    }
    let e: &mut Entry = es.iter_mut().find(|e| e.name == from).ok_or_else(|| bad(k, "has no actor file in its pack"))?;
    let mut y: Byml = Byml::parse(&e.data)?;
    let c: &mut Node = y.root.get_mut(COMPONENTS).ok_or_else(|| bad(k, "has no components"))?;
    c.set(MODEL_REF, Node::Str(local(&info_path(&name))));
    c.set(SETTING, Node::Str(ALWAYS.to_string()));
    c.set(DEATH, Node::Str(local(DEATHS[0])));
    e.name = to;
    e.data = y.write()?;
    sarc::set(&mut es, &info_path(&name), info.write()?);
    for d in deaths {
        sarc::set(&mut es, &d.name, d.data.clone());
    }
    Ok(es)
}

pub fn add_rows(y: &mut Byml, table: &str, kinds: &[&'static Kind]) -> Res<()> {
    for k in kinds {
        let name: String = k.name();
        if rows::find(y, &name).is_some() {
            return Err(E::Msg(format!("gold twins: {name} already has a row in {table}")));
        }
        let mut r: Node = rows::pouch_row(rows::need(y, k.from, table)?, &name);
        if table == ACTOR_INFO {
            if r.get(PROJECT).and_then(|v| v.as_str()) != Some(k.project) {
                return Err(bad(k, "has an actor row that names another model"));
            }
            r.set(PROJECT, Node::Str(k.gold_project()));
        } else {
            r.remove(rows::RESPAWN);
        }
        rows::insert(y, r)?;
    }
    Ok(())
}

pub fn add_tags(t: &mut Table, kinds: &[&'static Kind]) -> Res<()> {
    for k in kinds {
        let name: String = k.name();
        if t.find(&name).is_some() {
            return Err(E::Msg(format!("gold twins: the tag table already holds {name}")));
        }
        let own: Vec<String> = t.tags_of(k.from);
        if !own.is_empty() {
            t.insert(&name, &own)?;
        }
    }
    Ok(())
}

pub fn stage(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>, kinds: &[&'static Kind]) -> Res<()> {
    let ds: Vec<Entry> = deaths(rf)?;
    for k in kinds {
        let path: String = pack_of(&k.name());
        if rf.has(&path)? {
            return Err(E::Msg(format!("gold twins: the game already ships {}", k.name())));
        }
        let src: String = pack_of(k.from);
        let id: u32 = dict_id(&rf.read(&src)?).unwrap_or(PACK_DICT);
        let raw: Vec<u8> = sarc::write(&twin(&sarc::parse(&start(rf, Some(&work.to_path_buf()), &src)?)?, k, &ds)?)?;
        outs.push(Out { path, old: 0, new: raw.len(), z: zs::compress_raw(&raw, Some(id))? });
    }
    for table in TABLES {
        edit_staged(rf, outs, work, table, true, |raw| {
            let mut y: Byml = Byml::parse(raw)?;
            add_rows(&mut y, table, kinds)?;
            y.write()
        })?;
    }
    edit_staged(rf, outs, work, TAG, true, |raw| {
        let mut t: Table = Table::parse(raw)?;
        add_tags(&mut t, kinds)?;
        t.write()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pickup_pack::closure::Chain;
    use crate::pot_slice::twin::KINDS;

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    #[test]
    fn each_twin_is_the_game_s_actor_with_another_model_project_that_always_respawns() {
        let Some(mut rf) = real() else { return };
        let ds: Vec<Entry> = deaths(&mut rf).unwrap();
        assert_eq!(ds.len(), DEATHS.len());
        for k in &KINDS {
            let src: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(k.from)).unwrap()).unwrap();
            let es: Vec<Entry> = twin(&src, k, &ds).unwrap();
            let fresh: usize = ds.iter().filter(|e| sarc::get(&src, &e.name).is_none()).count();
            assert_eq!(es.len(), src.len() + 1 + fresh, "{}", k.from);
            assert!(ds.iter().all(|e| sarc::get(&es, &e.name).unwrap().data == e.data), "{}", k.from);
            assert!(sarc::get(&es, &actor_file(k.from)).is_none());
            for e in src.iter().filter(|e| e.name != actor_file(k.from)) {
                assert_eq!(sarc::get(&es, &e.name).unwrap().data, e.data, "{} {}", k.from, e.name);
            }
            let (old, new): (Chain, Chain) = (chain(&pool_of(&[src]).unwrap(), k.from).unwrap(), chain(&pool_of(&[es.clone()]).unwrap(), &k.name()).unwrap());
            let diff: Vec<&String> = new.comps.iter().filter(|(c, v)| old.comps.get(*c) != Some(*v)).map(|(c, _)| c).collect();
            assert_eq!(diff, [SETTING, DEATH, MODEL_REF], "{}", k.from);
            assert_eq!((new.comps[SETTING].as_str(), new.comps[DEATH].clone()), (ALWAYS, local(DEATHS[0])));
            let mut x: crate::pickup_persist::Extra = crate::pickup_persist::Extra::default();
            x.add_pack(&k.name(), &sarc::write(&es).unwrap()).unwrap();
            let v: crate::pickup_persist::Verdict = crate::pickup_persist::verdict_with(&mut rf, &std::collections::HashMap::new(), &x, &k.name()).unwrap();
            assert_eq!((v.respawn, v.setting.as_str(), v.table.as_str()), (false, crate::pickup_persist::ALWAYS, "Default_AlwaysRespawn"), "{}", k.from);
            let ch: Vec<Byml> = crate::pickup_persist::chain(&mut rf, &v.table).unwrap();
            for r in ["LifeDepleted", "Burned", "Exploded", "Frozen", "PickedUp"] {
                assert!(!crate::pickup_persist::cell_of(&ch, r).dead, "{} {r}", k.from);
            }
            assert_eq!(old.comps.len(), new.comps.len());
            let y: Byml = Byml::parse(&sarc::get(&es, &info_path(&k.name())).unwrap().data).unwrap();
            assert_eq!(y.root.get(PROJECT).and_then(|v| v.as_str()), Some(k.gold_project().as_str()));
            assert_eq!(y.root.get(FMDB).and_then(|v| v.as_str()), Some(k.fmdb));
            assert!(twin(&es, k, &ds).is_err());
        }
    }

    #[test]
    fn the_tables_gain_one_row_per_twin_and_keep_every_other_row() {
        let Some(mut rf) = real() else { return };
        let all: Vec<&'static Kind> = KINDS.iter().collect();
        let mut at: Vec<Vec<usize>> = Vec::new();
        for table in TABLES {
            let was: Byml = rf.read_byml(table).unwrap();
            let mut y: Byml = was.clone();
            add_rows(&mut y, table, &all).unwrap();
            assert!(rows::sorted(&y).unwrap());
            let (a, b): (&[Node], &[Node]) = (was.root.as_arr().unwrap(), y.root.as_arr().unwrap());
            assert_eq!(b.len(), a.len() + KINDS.len());
            let names: Vec<String> = KINDS.iter().map(|k| k.name()).collect();
            let kept: Vec<&Node> = b.iter().filter(|r| !rows::id(r).is_some_and(|i| names.iter().any(|n| n == i))).collect();
            assert!(kept.iter().zip(a.iter()).all(|(x, z)| *x == z));
            for k in &KINDS {
                let (mut mine, theirs): (Node, &Node) = (rows::find(&y, &k.name()).unwrap().clone(), rows::find(&y, k.from).unwrap());
                mine.set(rows::ROW_ID, Node::Str(k.from.to_string()));
                if table == ACTOR_INFO {
                    assert_eq!(mine.get(PROJECT).and_then(|v| v.as_str()), Some(k.gold_project().as_str()));
                    mine.set(PROJECT, Node::Str(k.project.to_string()));
                } else {
                    assert!(mine.get(rows::RESPAWN).is_none() && theirs.get(rows::RESPAWN) == Some(&Node::Bool(true)), "{}", k.from);
                    mine.set(rows::RESPAWN, Node::Bool(true));
                }
                assert_eq!(&mine, theirs, "{}", k.from);
            }
            at.push(KINDS.iter().map(|k| b.iter().position(|r| rows::id(r) == Some(k.name().as_str())).unwrap()).collect());
            assert!(add_rows(&mut y, table, &all).is_err());
        }
        assert_eq!(at[0], at[1], "the two actor tables must stay row for row");
        let mut t: Table = Table::parse(&rf.read_zs(TAG).unwrap()).unwrap();
        let before: Table = t.clone();
        add_tags(&mut t, &all).unwrap();
        for k in &KINDS {
            assert_eq!(t.tags_of(&k.name()), before.tags_of(k.from), "{}", k.from);
        }
        assert!(Table::parse(&t.write().unwrap()).unwrap() == t);
    }
}
