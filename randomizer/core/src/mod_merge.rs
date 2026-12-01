
use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::TITLE_ID;
use crate::byml::{Byml, Node};
use crate::pickup_pack::rows;
use crate::error::{Error as E, Res};
use crate::msbt;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst, TABLE_PATH};
use crate::sarc::{self, Entry};
use crate::staging::MARGIN;
use crate::zs;

const OLD_RECORD: &str = "Merged mods.txt";
const SEED_MARKS: [&str; 2] = ["Spoiler.txt", "Seed.ootrr"];
const LISTED: usize = 12;

pub struct MergedMod {
    pub name: String,
    pub files: usize,
    pub bytes: u64,
    pub shared: Vec<String>,
}

impl MergedMod {
    pub fn leaf(&self) -> &str {
        leaf(&self.name)
    }
}

#[derive(Default)]
pub struct Merged {
    pub notes: Vec<String>,
    pub mods: Vec<MergedMod>,
}

fn is_seed(dir: &P) -> bool {
    SEED_MARKS.iter().any(|m| dir.join(m).is_file()) || fs::read_to_string(dir.join(crate::mod_out::MOD_JSON)).is_ok_and(|t| t.contains(crate::mod_out::SEED_DETAILS))
}

pub struct Other {
    pub name: String,
    pub dir: PB,
    pub files: BS<String>,
}

pub struct Found {
    pub mods: Vec<Other>,
    pub seeds: Vec<String>,
    pub off: Vec<String>,
}

fn leaf(n: &str) -> &str {
    n.rsplit('/').next().unwrap_or(n)
}

fn walk(dir: &P, rel: &str, out: &mut BS<String>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let n: String = e.file_name().to_string_lossy().into_owned();
        let r: String = if rel.is_empty() { n } else { format!("{rel}/{n}") };
        let p: PB = e.path();
        if p.is_dir() {
            walk(&p, &r, out);
        } else if p.is_file() {
            out.insert(r);
        }
    }
}

pub fn files_of(romfs: &P) -> BS<String> {
    let mut out: BS<String> = BS::new();
    walk(romfs, "", &mut out);
    out
}

pub fn eden_off(load: &P) -> BS<String> {
    let mut out: BS<String> = BS::new();
    let Some(root) = load.parent() else {
        return out;
    };
    let Ok(ini) = fs::read_to_string(root.join("config").join("qt-config.ini")) else {
        return out;
    };
    let ours: String = u64::from_str_radix(TITLE_ID, 16).map(|v| v.to_string()).unwrap_or_default();
    let mut ids: BM<String, String> = BM::new();
    let mut names: Vec<(String, String)> = Vec::new();
    let mut inside: bool = false;
    for l in ini.lines() {
        let l: &str = l.trim();
        if l.starts_with('[') {
            inside = l == "[DisabledAddOns]";
            continue;
        }
        let Some((k, v)) = l.split_once('=').filter(|_| inside) else {
            continue;
        };
        let parts: Vec<&str> = k.split('\\').collect();
        match parts.as_slice() {
            [n, "title_id"] => {
                ids.insert(n.to_string(), v.trim().to_string());
            }
            [n, "disabled", _, "d"] => names.push((n.to_string(), v.trim().to_string())),
            _ => {}
        }
    }
    for (n, name) in names {
        let id: &str = ids.get(&n).map(|s| s.as_str()).unwrap_or("");
        if id == ours || id.eq_ignore_ascii_case(TITLE_ID) {
            out.insert(name);
        }
    }
    out
}

pub fn others(load: &P, own: &str) -> Found {
    let mut found: Vec<(String, PB)> = Vec::new();
    rsizetable::enabled_mods(load, "", 0, &mut found);
    let off: BS<String> = eden_off(load);
    let mut f: Found = Found { mods: Vec::new(), seeds: Vec::new(), off: Vec::new() };
    for (name, dir) in found {
        let l: &str = leaf(&name);
        if l == own {
            continue;
        }
        if off.contains(l) {
            f.off.push(name);
            continue;
        }
        if is_seed(&dir) {
            f.seeds.push(name);
            continue;
        }
        let files: BS<String> = files_of(&dir.join("romfs"));
        f.mods.push(Other { name, dir, files });
    }
    f.mods.sort_by_key(|m| leaf(&m.name).to_ascii_lowercase());
    f
}

fn merge_msbt(base: Option<&[u8]>, cur: &[u8], new: &[u8]) -> Res<(Vec<u8>, Vec<String>)> {
    let b: Option<msbt::Msbt> = base.map(msbt::parse).transpose()?;
    let mut c: msbt::Msbt = msbt::parse(cur)?;
    let n: msbt::Msbt = msbt::parse(new)?;
    let mut both: Vec<String> = Vec::new();
    for (label, _) in n.names() {
        let nv: &[u8] = n.raw(label).ok_or(E::Format("msbt: a label points past its strings"))?;
        let bv: Option<&[u8]> = b.as_ref().and_then(|b| b.raw(label));
        if Some(nv) == bv {
            continue;
        }
        match c.raw(label).map(|v| v.to_vec()) {
            Some(cv) => {
                if Some(cv.as_slice()) != bv && cv != nv {
                    both.push(label.to_string());
                }
                c.set_raw(label, nv.to_vec())?;
            }
            None => {
                c.add_raw(label, nv.to_vec())?;
            }
        }
    }
    Ok((c.write()?, both))
}

fn merge_sarc(file: &str, base: &[Entry], layers: &[(String, Vec<Entry>)], log: &mut Vec<String>) -> Vec<Entry> {
    let game: BM<&str, &[u8]> = base.iter().map(|e| (e.name.as_str(), e.data.as_slice())).collect();
    let mut out: Vec<Entry> = base.to_vec();
    let mut owner: BM<String, String> = BM::new();
    for (who, ents) in layers {
        for e in ents {
            let was: Option<&[u8]> = game.get(e.name.as_str()).copied();
            if was == Some(e.data.as_slice()) {
                continue;
            }
            if let Some(prev) = owner.get(&e.name).cloned() {
                let cur: Vec<u8> = sarc::get(&out, &e.name).map(|x| x.data.clone()).unwrap_or_default();
                if cur == e.data {
                    continue;
                }
                let text: Option<(Vec<u8>, Vec<String>)> = if e.name.ends_with(".msbt") { merge_msbt(was, &cur, &e.data).ok() } else { None };
                match text {
                    Some((d, both)) => {
                        sarc::set(&mut out, &e.name, d);
                        if both.is_empty() {
                            log.push(format!("  {file}: {} merged message by message ({prev} and {who})", e.name));
                        } else {
                            log.push(format!(
                                "  {file}: {} merged message by message ({prev} and {who}). {who} kept its version of {} messages both changed: {}",
                                e.name,
                                both.len(),
                                both.iter().take(4).cloned().collect::<Vec<_>>().join(", ")
                            ));
                        }
                    }
                    None => {
                        sarc::set(&mut out, &e.name, e.data.clone());
                        log.push(format!("  {file}: {} is changed by both {prev} and {who}, so {who}'s version is used", e.name));
                    }
                }
            } else {
                sarc::set(&mut out, &e.name, e.data.clone());
            }
            owner.insert(e.name.clone(), who.clone());
        }
    }
    out
}

fn rows_of(raw: &[u8]) -> Option<Byml> {
    let y: Byml = Byml::parse(raw).ok()?;
    let ok: bool = y.root.as_arr().is_some_and(|rs| rs.iter().all(|r| rows::id(r).is_some()));
    ok.then_some(y)
}

fn merge_rows(file: &str, base: &Byml, layers: &[(String, Byml)], log: &mut Vec<String>) -> Vec<Node> {
    let game: BM<&str, &Node> = base.root.as_arr().unwrap_or(&[]).iter().filter_map(|r| Some((rows::id(r)?, r))).collect();
    let mut out: BM<Vec<u8>, Node> = game.iter().map(|(k, r)| (k.as_bytes().to_vec(), (*r).clone())).collect();
    let mut owner: BM<String, String> = BM::new();
    for (who, y) in layers {
        for r in y.root.as_arr().unwrap_or(&[]) {
            let Some(name) = rows::id(r) else {
                continue;
            };
            if game.get(name).is_some_and(|g| *g == r) {
                continue;
            }
            if let Some(prev) = owner.get(name) {
                if out.get(name.as_bytes()) != Some(r) {
                    log.push(format!("  {file}: row {name} is changed by both {prev} and {who}, so {who}'s version is used"));
                }
            }
            out.insert(name.as_bytes().to_vec(), r.clone());
            owner.insert(name.to_string(), who.clone());
        }
    }
    out.into_values().collect()
}

fn read_raw(rf: &mut Romfs, path: &P) -> Res<Vec<u8>> {
    rf.zs.decompress(&fs::read(path)?)
}

fn short(n: &str) -> &str {
    leaf(n)
}

pub fn apply(root: &P, romfs: &P, load: &P, own: &str) -> Res<Merged> {
    let found: Found = others(load, own);
    let old: PB = root.join(OLD_RECORD);
    if old.is_file() {
        fs::remove_file(&old)?;
    }
    let mut notes: Vec<String> = Vec::new();
    if !found.seeds.is_empty() {
        notes.push(format!(
            "Other seeds are on and were not merged: {}. Turn them off, or the game mixes two seeds.",
            found.seeds.iter().map(|s| short(s)).collect::<Vec<_>>().join(", ")
        ));
    }
    if !found.off.is_empty() {
        notes.push(format!("Turned off in Eden, so not merged: {}.", found.off.iter().map(|s| short(s)).collect::<Vec<_>>().join(", ")));
    }
    if found.mods.is_empty() {
        notes.push("Mod merge: no other mods are on, so nothing was merged.".to_string());
        return Ok(Merged { notes, mods: Vec::new() });
    }
    let mut rf: Romfs = Romfs::open(romfs)?;
    let ours: PB = root.join("romfs");
    let seed_files: BS<String> = files_of(&ours);
    let mut writes: Vec<(String, Vec<u8>)> = Vec::new();
    let mut grew: Vec<(String, usize, usize)> = Vec::new();
    let mut per_mod: BM<String, Vec<String>> = BM::new();
    let mut lost: Vec<String> = Vec::new();
    let mut log: Vec<String> = Vec::new();
    let mut unread: Vec<String> = Vec::new();
    for f in &seed_files {
        if f == TABLE_PATH {
            continue;
        }
        let holders: Vec<&Other> = found.mods.iter().filter(|m| m.files.contains(f)).collect();
        if holders.is_empty() {
            continue;
        }
        let z: Vec<u8> = fs::read(ours.join(f))?;
        let raw: Vec<u8> = rf.zs.decompress(&z)?;
        if !raw.starts_with(b"SARC") {
            if let Some(seed_rows) = rows_of(&raw) {
                let base: Byml = match rf.read_opt(f)? {
                    Some(z) => rows_of(&rf.zs.decompress(&z)?).ok_or(E::Format("mod merge: the game's actor table is not a row list"))?,
                    None => Byml { root: Node::Arr(Vec::new()), ..seed_rows.clone() },
                };
                let mut layers: Vec<(String, Byml)> = Vec::new();
                for m in &holders {
                    match read_raw(&mut rf, &m.dir.join("romfs").join(f)).ok().and_then(|b| rows_of(&b)) {
                        Some(y) => {
                            layers.push((short(&m.name).to_string(), y));
                            per_mod.entry(m.name.clone()).or_default().push(f.clone());
                        }
                        None => unread.push(format!("{} ({f})", short(&m.name))),
                    }
                }
                let shape: Byml = seed_rows.clone();
                layers.push(("the seed".to_string(), seed_rows));
                let merged: Byml = Byml { root: Node::Arr(merge_rows(f, &base, &layers, &mut log)), ..shape };
                let out: Vec<u8> = merged.write()?;
                if out.len() > raw.len() {
                    grew.push((f.clone(), raw.len(), out.len()));
                }
                writes.push((f.clone(), zs::compress_raw(&out, zs::dict_of(&z))?));
                continue;
            }
            lost.push(format!("  {f}: the seed's copy is used, so {}'s changes to it are not", holders.iter().map(|m| short(&m.name)).collect::<Vec<_>>().join(", ")));
            continue;
        }
        let base: Vec<Entry> = match rf.read_opt(f)? {
            Some(z) => sarc::parse(&rf.zs.decompress(&z)?)?,
            None => Vec::new(),
        };
        let mut layers: Vec<(String, Vec<Entry>)> = Vec::new();
        for m in &holders {
            match read_raw(&mut rf, &m.dir.join("romfs").join(f)).and_then(|b| sarc::parse(&b)) {
                Ok(e) => {
                    layers.push((short(&m.name).to_string(), e));
                    per_mod.entry(m.name.clone()).or_default().push(f.clone());
                }
                Err(_) => unread.push(format!("{} ({f})", short(&m.name))),
            }
        }
        layers.push(("the seed".to_string(), sarc::parse(&raw)?));
        let merged: Vec<Entry> = merge_sarc(f, &base, &layers, &mut log);
        let out: Vec<u8> = sarc::write(&merged)?;
        if out.len() > raw.len() {
            grew.push((f.clone(), raw.len(), out.len()));
        }
        writes.push((f.clone(), zs::compress_raw(&out, zs::dict_of(&z))?));
    }
    let mut tables: Vec<String> = Vec::new();
    let mut t: Rst = match fs::read(ours.join(TABLE_PATH)) {
        Ok(z) => Rst::parse(&rf.zs.decompress(&z)?)?,
        Err(_) => rsizetable::load(&mut rf)?,
    };
    let mut table_changed: bool = false;
    for (f, old, new) in &grew {
        if t.grow(f, *old as u64, *new as u64, MARGIN)?.is_none() {
            t.set_size(f, (rsizetable::align(*new as u64) + rsizetable::align(MARGIN as u64)) as u32)?;
        }
        table_changed = true;
    }
    for m in &found.mods {
        if !m.files.contains(TABLE_PATH) {
            continue;
        }
        match read_raw(&mut rf, &m.dir.join("romfs").join(TABLE_PATH)).and_then(|b| Rst::parse(&b)) {
            Ok(other) => {
                t.absorb(&other);
                tables.push(short(&m.name).to_string());
                table_changed = true;
            }
            Err(_) => unread.push(format!("{} (size table)", short(&m.name))),
        }
    }
    for (f, z) in &writes {
        fs::write(ours.join(f), z)?;
    }
    if table_changed {
        let at: PB = ours.join(TABLE_PATH);
        if let Some(d) = at.parent() {
            fs::create_dir_all(d)?;
        }
        fs::write(at, t.to_zs()?)?;
    }
    let mut merged: Vec<MergedMod> = Vec::new();
    notes.push(format!("Mod merge: {} other mods are on.", found.mods.len()));
    for m in &found.mods {
        let bytes: u64 = m.files.iter().filter_map(|f| fs::metadata(m.dir.join("romfs").join(f)).ok()).map(|x| x.len()).sum();
        merged.push(MergedMod { name: m.name.clone(), files: m.files.len(), bytes, shared: per_mod.get(&m.name).cloned().unwrap_or_default() });
        let mut what: Vec<String> = Vec::new();
        if tables.iter().any(|s| s == short(&m.name)) {
            what.push("size table".to_string());
        }
        if let Some(fs_) = per_mod.get(&m.name) {
            let text: usize = fs_.iter().filter(|f| f.starts_with("Mals/")).count();
            let packs: usize = fs_.iter().filter(|f| f.starts_with("Pack/")).count();
            let tables_: usize = fs_.iter().filter(|f| f.starts_with("RSDB/")).count();
            let rest: usize = fs_.len() - text - packs - tables_;
            if text > 0 {
                what.push(format!("{text} text archives"));
            }
            if packs > 0 {
                what.push(format!("{packs} actor packs"));
            }
            if tables_ > 0 {
                what.push(format!("{tables_} actor tables"));
            }
            if rest > 0 {
                what.push(format!("{rest} other archives"));
            }
        }
        if what.is_empty() {
            notes.push(format!("  {}: shares no files with the seed, nothing to merge", short(&m.name)));
        } else {
            notes.push(format!("  {}: merged {}", short(&m.name), what.join(", ")));
        }
    }
    if !log.is_empty() {
        notes.push(format!("{} inner files are changed by more than one mod or the seed:", log.len()));
        notes.extend(log.iter().take(LISTED).cloned());
        if log.len() > LISTED {
            notes.push(format!("  and {} more", log.len() - LISTED));
        }
    }
    if !lost.is_empty() {
        notes.push("Shared files that could not be merged:".to_string());
        notes.extend(lost);
    }
    if !unread.is_empty() {
        notes.push(format!("Could not read, so not merged: {}.", unread.join(", ")));
    }
    notes.push("Keep these mods on, and keep this seed loading last, so its copies of shared files win. If you add, remove, update or turn off a mod, build the seed again.".to_string());
    Ok(Merged { notes, mods: merged })
}

pub fn title_taken(load: &P, own: &str) -> Res<Vec<String>> {
    let p = crate::title_logo::patch()?;
    let files: Vec<String> = crate::title_logo::touched(&p);
    let hit: BS<String> = others(load, own).mods.iter().filter(|m| files.iter().any(|f| m.files.contains(f))).map(|m| leaf(&m.name).to_string()).collect();
    Ok(hit.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, v: i32) -> Node {
        Node::Map(vec![(rows::ROW_ID.to_string(), Node::Str(id.to_string())), ("V".to_string(), Node::I32(v))])
    }

    fn table(rs: Vec<Node>) -> Byml {
        Byml { root: Node::Arr(rs), version: 7, big: false }
    }

    fn ids(rs: &[Node]) -> Vec<(String, i32)> {
        rs.iter()
            .map(|r| {
                let v: i32 = match r.get("V") {
                    Some(Node::I32(v)) => *v,
                    _ => -1,
                };
                (rows::id(r).unwrap_or("").to_string(), v)
            })
            .collect()
    }

    #[test]
    fn actor_tables_keep_every_side_new_and_changed_rows() {
        let base: Byml = table(vec![row("A", 1), row("B", 1), row("C", 1)]);
        let m: Byml = table(vec![row("A", 1), row("B", 2), row("C", 1), row("B_Child", 5)]);
        let seed: Byml = table(vec![row("A", 3), row("B", 1), row("C", 1), row("Obj_New", 9)]);
        let mut log: Vec<String> = Vec::new();
        let out: Vec<Node> = merge_rows("t", &base, &[("m".to_string(), m), ("the seed".to_string(), seed)], &mut log);
        assert_eq!(ids(&out), vec![("A".to_string(), 3), ("B".to_string(), 2), ("B_Child".to_string(), 5), ("C".to_string(), 1), ("Obj_New".to_string(), 9)]);
        assert!(log.is_empty());
        assert!(rows::sorted(&table(out)).unwrap_or(false));
    }

    #[test]
    fn a_row_two_sides_change_takes_the_later_side_and_is_named() {
        let base: Byml = table(vec![row("A", 1)]);
        let a: Byml = table(vec![row("A", 2)]);
        let b: Byml = table(vec![row("A", 4)]);
        let mut log: Vec<String> = Vec::new();
        let out: Vec<Node> = merge_rows("t", &base, &[("a".to_string(), a), ("b".to_string(), b)], &mut log);
        assert_eq!(ids(&out), vec![("A".to_string(), 4)]);
        assert_eq!(log.len(), 1);
        assert!(log[0].contains("row A"));
    }

    #[test]
    fn row_tables_are_told_apart_from_other_byml() {
        let t: Vec<u8> = table(vec![row("A", 1)]).write().unwrap();
        assert!(rows_of(&t).is_some());
        let other: Vec<u8> = Byml { root: Node::Arr(vec![Node::I32(1)]), version: 7, big: false }.write().unwrap();
        assert!(rows_of(&other).is_none());
    }
}
