use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::sync::{Mutex, MutexGuard};

use super::{Archive, FileRef, Game, err};
use crate::error::Res;
use crate::modpack::rel;
use ootrr_game::files::{Files, Folder, stale};

enum At {
    Folder(usize),
    Pack(usize, FileRef),
}

pub struct Packed {
    packs: Vec<Archive>,
    folders: Vec<Folder>,
    at: BM<String, At>,
    cache: PB,
    kept: Mutex<BS<(usize, u32)>>,
}

impl Packed {
    pub fn new(cache: &P) -> Packed {
        Packed { packs: Vec::new(), folders: Vec::new(), at: BM::new(), cache: cache.to_path_buf(), kept: Mutex::new(BS::new()) }
    }

    pub fn add_pack(&mut self, a: Archive) -> Res<()> {
        let g: Game = a.game()?;
        let i: usize = self.packs.len();
        for (k, f) in g.newest.files {
            if let Some(r) = k.strip_prefix("romfs/") {
                self.at.insert(r.to_string(), At::Pack(i, f));
            }
        }
        self.packs.push(a);
        self.settle();
        Ok(())
    }

    pub fn add_folder(&mut self, root: &P, files: impl IntoIterator<Item = String>) {
        let i: usize = self.folders.len();
        for r in files {
            self.at.insert(r, At::Folder(i));
        }
        self.folders.push(Folder::new(root));
        self.settle();
    }

    fn settle(&mut self) {
        let old: BS<String> = stale(self.at.keys());
        self.at.retain(|k, _| !old.contains(k));
    }

    fn held(&self) -> MutexGuard<'_, BS<(usize, u32)>> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn unpack(&self, i: usize, f: &FileRef) -> Res<Vec<u8>> {
        let key: (usize, u32) = (i, f.id);
        let at: PB = self.cache.join(format!("{i}-{}", f.id));
        let kept: bool = self.held().contains(&key);
        if kept
            && let Ok(b) = fs::read(&at)
            && b.len() as u64 == f.size
        {
            return Ok(b);
        }
        let b: Vec<u8> = self.packs[i].read(f)?;
        let mut g: MutexGuard<'_, BS<(usize, u32)>> = self.held();
        if !g.contains(&key) {
            if fs::write(&at, &b).is_ok() {
                g.insert(key);
            } else {
                let _ = fs::remove_file(&at);
            }
        }
        Ok(b)
    }

    fn under<'a>(&'a self, sub: &str) -> impl Iterator<Item = &'a String> + use<'a> {
        let top: String = format!("{}/", sub.trim_end_matches('/'));
        self.at.range(top.clone()..).map(|(k, _)| k).take_while(move |k| k.starts_with(&top))
    }
}

impl Files for Packed {
    fn kind(&self) -> &'static str {
        "package"
    }

    fn read(&self, r: &str) -> Res<Option<Vec<u8>>> {
        rel(r)?;
        match self.at.get(r) {
            None => Ok(None),
            Some(At::Pack(i, f)) => Ok(Some(self.unpack(*i, f)?)),
            Some(At::Folder(i)) => self.folders[*i].read(r)?.map(Some).ok_or_else(|| err("the file is gone from the game folder")),
        }
    }

    fn head(&self, r: &str, n: usize) -> Res<Option<Vec<u8>>> {
        rel(r)?;
        if let Some(At::Folder(i)) = self.at.get(r) {
            return self.folders[*i].head(r, n)?.map(Some).ok_or_else(|| err("the file is gone from the game folder"));
        }
        Ok(self.read(r)?.map(|mut b| {
            b.truncate(n);
            b
        }))
    }

    fn size(&self, r: &str) -> Res<Option<u64>> {
        rel(r)?;
        match self.at.get(r) {
            None => Ok(None),
            Some(At::Pack(_, f)) => Ok(Some(f.size)),
            Some(At::Folder(i)) => self.folders[*i].size(r)?.map(Some).ok_or_else(|| err("the file is gone from the game folder")),
        }
    }

    fn has_dir(&self, sub: &str) -> Res<bool> {
        rel(sub)?;
        Ok(self.under(sub).next().is_some())
    }

    fn list(&self, sub: &str) -> Res<Option<Vec<String>>> {
        rel(sub)?;
        let out: Vec<String> = self.under(sub).cloned().collect();
        Ok((!out.is_empty()).then_some(out))
    }

    fn tops(&self) -> Res<Vec<String>> {
        let all: BS<&str> = self.at.keys().filter_map(|k| k.split_once('/').map(|x| x.0)).collect();
        Ok(all.into_iter().map(|s| s.to_string()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::fixture::{Item, write};
    use crate::container::nup::{KIND_BASE, KIND_UPDATE};
    use crate::romfs::Romfs;
    use ootrr_game::files::Mount;
    use std::sync::Arc;

    const BASE: u64 = 0x0400486024DEC000;

    fn tmp(tag: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr_packed_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("cache")).unwrap();
        d
    }

    fn sample(p: &PB) {
        let base = vec![Item::Dir("Pack", vec![Item::File("a", b"old", true)])];
        let upd = vec![
            Item::Dir("Pack", vec![Item::File("a", b"newer", true), Item::Dir("Actor", vec![Item::File("b", b"bb", false)])]),
            Item::Dir("Packed", vec![Item::File("c", b"", false)]),
        ];
        write(p, &[(BASE, 0, KIND_BASE, 0, base, vec![]), (BASE + 0x800, 131072, KIND_UPDATE, 0, upd, vec![Item::File("main", b"m", false)])]);
    }

    #[test]
    fn a_package_serves_every_file_it_holds_on_demand() {
        let d: PB = tmp("all");
        let p: PB = d.join("g.nup");
        sample(&p);
        let mut x: Packed = Packed::new(&d.join("cache"));
        x.add_pack(Archive::open(&p).unwrap()).unwrap();
        let at: PB = d.join("romfs");
        let _m: Mount = Mount::new(&at, Arc::new(x)).unwrap();
        let rf: Romfs = Romfs::bare(&at);
        let cached = || fs::read_dir(d.join("cache")).unwrap().count();
        assert!(rf.has("Pack/a").unwrap() && !rf.has("Pack").unwrap() && !rf.has("Pack/nope").unwrap() && !rf.has("main").unwrap());
        assert_eq!((rf.size("Pack/a").unwrap(), rf.size("Packed/c").unwrap()), (Some(5), Some(0)));
        assert_eq!(rf.list("Pack").unwrap(), ["Pack/Actor/b", "Pack/a"]);
        assert!(rf.has_dir("Pack").unwrap() && rf.has_dir("Pack/Actor").unwrap() && !rf.has_dir("Pack/a").unwrap() && !rf.has_dir("Pac").unwrap());
        assert!(rf.list("Nope").unwrap_err().to_string().contains("the game package has no Nope"));
        assert_eq!(rf.tops().unwrap(), ["Pack", "Packed"]);
        assert_eq!(cached(), 0, "looking a file up unpacks nothing");
        assert_eq!(rf.read("Pack/a").unwrap(), b"newer");
        assert_eq!((rf.read("Pack/a").unwrap(), rf.head("Pack/a", 2).unwrap()), (b"newer".to_vec(), b"ne".to_vec()));
        assert_eq!(cached(), 1);
        assert_eq!(rf.read("Packed/c").unwrap(), b"");
        assert!(rf.read("../x").is_err() && rf.has("/x").is_err());
        assert!(!at.exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn an_update_folder_wins_over_the_package_and_a_package_over_a_folder() {
        let d: PB = tmp("mixed");
        let p: PB = d.join("g.nup");
        sample(&p);
        let f: PB = d.join("folder");
        fs::create_dir_all(f.join("Pack")).unwrap();
        fs::write(f.join("Pack").join("a"), b"mine").unwrap();
        fs::write(f.join("Pack").join("only"), b"only").unwrap();
        let names = || ["Pack/a".to_string(), "Pack/only".to_string()];
        let mut up: Packed = Packed::new(&d.join("cache"));
        up.add_pack(Archive::open(&p).unwrap()).unwrap();
        up.add_folder(&f, names());
        assert_eq!(up.read("Pack/a").unwrap().unwrap(), b"mine");
        assert_eq!(up.head("Pack/a", 2).unwrap().unwrap(), b"mi");
        assert_eq!(up.read("Pack/Actor/b").unwrap().unwrap(), b"bb");
        let mut base: Packed = Packed::new(&d.join("cache"));
        base.add_folder(&f, names());
        base.add_pack(Archive::open(&p).unwrap()).unwrap();
        assert_eq!(base.read("Pack/a").unwrap().unwrap(), b"newer");
        assert_eq!(base.read("Pack/only").unwrap().unwrap(), b"only");
        assert_eq!(base.list("Pack").unwrap().unwrap(), ["Pack/Actor/b", "Pack/a", "Pack/only"]);
        fs::remove_file(f.join("Pack").join("only")).unwrap();
        assert!(base.read("Pack/only").is_err() && base.size("Pack/only").is_err(), "a file that vanished is an error, not a missing file");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_the_update_renamed_is_served_in_its_new_version_only() {
        let d: PB = tmp("stale");
        let p: PB = d.join("g.nup");
        let base = vec![Item::File("UI.Product.100.zs", b"old", false), Item::File("Font.Product.100.zs", b"font", false)];
        let upd = vec![Item::File("UI.Product.111.zs", b"new", false)];
        write(&p, &[(BASE, 0, KIND_BASE, 0, base, vec![]), (BASE + 0x800, 131072, KIND_UPDATE, 0, upd, vec![])]);
        let mut x: Packed = Packed::new(&d.join("cache"));
        x.add_pack(Archive::open(&p).unwrap()).unwrap();
        assert!(x.read("UI.Product.100.zs").unwrap().is_none());
        assert_eq!(x.read("UI.Product.111.zs").unwrap().unwrap(), b"new");
        assert_eq!(x.read("Font.Product.100.zs").unwrap().unwrap(), b"font");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_file_stops_the_read_and_a_lost_cache_is_read_again() {
        let d: PB = tmp("bad");
        let p: PB = d.join("g.nup");
        write(&p, &[(BASE, 0, KIND_BASE, 0, vec![Item::File("a", b"first", false), Item::File("z", b"last", false)], vec![])]);
        let mut x: Packed = Packed::new(&d.join("cache"));
        x.add_pack(Archive::open(&p).unwrap()).unwrap();
        assert_eq!(x.read("a").unwrap().unwrap(), b"first");
        for e in fs::read_dir(d.join("cache")).unwrap() {
            fs::remove_file(e.unwrap().path()).unwrap();
        }
        assert_eq!(x.read("a").unwrap().unwrap(), b"first");
        fs::remove_dir_all(d.join("cache")).unwrap();
        assert_eq!(x.read("a").unwrap().unwrap(), b"first");
        drop(x);
        let mut b: Vec<u8> = fs::read(&p).unwrap();
        let hit: usize = b.windows(4).rposition(|w| w == b"last").unwrap();
        b[hit] ^= 0xFF;
        fs::write(&p, &b).unwrap();
        let mut x: Packed = Packed::new(&d.join("cache"));
        x.add_pack(Archive::open(&p).unwrap()).unwrap();
        assert!(x.size("z").unwrap().is_some());
        assert!(x.read("z").unwrap_err().to_string().contains("SHA-256"));
        let _ = fs::remove_dir_all(&d);
    }
}
