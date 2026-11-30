use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::io::{self, Read};
use std::path::{Path as P, PathBuf as PB};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::error::{Error, Res};
use crate::modpack::rel;

pub trait Files: Send + Sync {
    fn kind(&self) -> &'static str;
    fn read(&self, r: &str) -> Res<Option<Vec<u8>>>;
    fn head(&self, r: &str, n: usize) -> Res<Option<Vec<u8>>>;
    fn size(&self, r: &str) -> Res<Option<u64>>;
    fn has_dir(&self, sub: &str) -> Res<bool>;
    fn list(&self, sub: &str) -> Res<Option<Vec<String>>>;
    fn tops(&self) -> Res<Vec<String>>;
}

pub struct Folder {
    root: PB,
}

fn absent(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
}

fn known<T>(x: io::Result<T>) -> Res<Option<T>> {
    match x {
        Ok(v) => Ok(Some(v)),
        Err(e) if absent(&e) => Ok(None),
        Err(e) => Err(Error::from(e)),
    }
}

impl Folder {
    pub fn new(root: &P) -> Folder {
        Folder { root: root.to_path_buf() }
    }
}

impl Files for Folder {
    fn kind(&self) -> &'static str {
        "folder"
    }

    fn read(&self, r: &str) -> Res<Option<Vec<u8>>> {
        known(fs::read(self.root.join(rel(r)?)))
    }

    fn head(&self, r: &str, n: usize) -> Res<Option<Vec<u8>>> {
        let Some(f) = known(fs::File::open(self.root.join(rel(r)?)))? else { return Ok(None) };
        let mut out: Vec<u8> = Vec::with_capacity(n);
        f.take(n as u64).read_to_end(&mut out)?;
        Ok(Some(out))
    }

    fn size(&self, r: &str) -> Res<Option<u64>> {
        Ok(known(fs::metadata(self.root.join(rel(r)?)))?.filter(|m| m.is_file()).map(|m| m.len()))
    }

    fn has_dir(&self, sub: &str) -> Res<bool> {
        Ok(known(fs::metadata(self.root.join(rel(sub)?)))?.is_some_and(|m| m.is_dir()))
    }

    fn list(&self, sub: &str) -> Res<Option<Vec<String>>> {
        if !self.has_dir(sub)? {
            return Ok(None);
        }
        let mut stack: Vec<PB> = vec![self.root.join(rel(sub)?)];
        let mut out: Vec<String> = Vec::new();
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d)? {
                let e: fs::DirEntry = e?;
                let p: PB = e.path();
                if e.file_type()?.is_dir() || p.is_dir() {
                    stack.push(p);
                } else {
                    let r: &P = p.strip_prefix(&self.root).map_err(|_| Error::BadPath(p.display().to_string()))?;
                    out.push(r.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        out.sort();
        Ok(Some(out))
    }

    fn tops(&self) -> Res<Vec<String>> {
        let mut out: Vec<String> = Vec::new();
        for e in fs::read_dir(&self.root)? {
            let e: fs::DirEntry = e?;
            if e.file_type()?.is_dir() || e.path().is_dir() {
                out.push(e.file_name().to_string_lossy().into_owned());
            }
        }
        out.sort();
        Ok(out)
    }
}

const VERSION: &str = ".Product.";

fn version(r: &str) -> Option<(&str, u32, &str)> {
    let i: usize = r.rfind(VERSION)? + VERSION.len();
    let (n, tail): (&str, &str) = r[i..].split_once('.')?;
    Some((&r[..i], n.parse().ok()?, tail))
}

pub fn stale<'a>(all: impl Iterator<Item = &'a String> + Clone) -> BS<String> {
    let mut top: BM<(&str, &str), u32> = BM::new();
    for (a, n, b) in all.clone().filter_map(|r| version(r)) {
        let v: &mut u32 = top.entry((a, b)).or_insert(n);
        *v = n.max(*v);
    }
    all.filter(|r| version(r).is_some_and(|(a, n, b)| top[&(a, b)] > n)).cloned().collect()
}

static MOUNTS: Mutex<BM<PB, Arc<dyn Files>>> = Mutex::new(BM::new());

fn mounts() -> MutexGuard<'static, BM<PB, Arc<dyn Files>>> {
    MOUNTS.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Mount {
    root: PB,
}

impl Mount {
    pub fn new(root: &P, files: Arc<dyn Files>) -> Res<Mount> {
        if fs::symlink_metadata(root).is_ok() {
            return Err(Error::Msg(format!("{} is a real path, so game files cannot be served from it", root.display())));
        }
        let mut g: MutexGuard<'static, BM<PB, Arc<dyn Files>>> = mounts();
        if g.contains_key(root) {
            return Err(Error::Msg(format!("{} already serves game files", root.display())));
        }
        g.insert(root.to_path_buf(), files);
        Ok(Mount { root: root.to_path_buf() })
    }
}

impl Drop for Mount {
    fn drop(&mut self) {
        mounts().remove(&self.root);
    }
}

pub fn open(root: &P) -> Arc<dyn Files> {
    let held: Option<Arc<dyn Files>> = mounts().get(root).map(Arc::clone);
    held.unwrap_or_else(|| Arc::new(Folder::new(root)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr_files_{n}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("Pack").join("Actor")).unwrap();
        fs::write(d.join("Pack").join("Actor").join("A.bin"), b"abcdef").unwrap();
        fs::write(d.join("Pack").join("B.bin"), b"").unwrap();
        d
    }

    #[test]
    fn a_folder_tells_a_missing_file_from_a_failed_read() {
        let d: PB = dir("folder");
        let f: Folder = Folder::new(&d);
        assert_eq!(f.read("Pack/Actor/A.bin").unwrap().unwrap(), b"abcdef");
        assert_eq!(f.head("Pack/Actor/A.bin", 4).unwrap().unwrap(), b"abcd");
        assert_eq!(f.head("Pack/B.bin", 4).unwrap().unwrap(), b"");
        assert_eq!(f.size("Pack/Actor/A.bin").unwrap(), Some(6));
        assert_eq!((f.size("Pack/Actor").unwrap(), f.size("Pack/Nope").unwrap()), (None, None));
        assert!(f.read("Pack/Nope").unwrap().is_none());
        assert!(f.head("Nope/Nope", 4).unwrap().is_none());
        assert!(f.read("Pack/Actor").is_err());
        assert!(f.read("../x").is_err() && f.size("/x").is_err());
        assert!(f.has_dir("Pack/Actor").unwrap() && !f.has_dir("Pack/B.bin").unwrap() && !f.has_dir("Nope").unwrap());
        assert_eq!(f.list("Pack").unwrap().unwrap(), ["Pack/Actor/A.bin", "Pack/B.bin"]);
        assert!(f.list("Nope").unwrap().is_none());
        assert_eq!(f.tops().unwrap(), ["Pack"]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn only_the_newest_version_of_a_file_is_current() {
        let all: Vec<String> = ["S/UI.Product.100.bars.zs", "S/UI.Product.111.bars.zs", "S/UI.Product.111.byml.zs", "T/UI.Product.100.bars.zs", "S/Plain.zs", "S/X.Product.zs"].map(|s| s.to_string()).to_vec();
        assert_eq!(stale(all.iter()).into_iter().collect::<Vec<String>>(), ["S/UI.Product.100.bars.zs"]);
    }

    fn sources(d: &P, out: &mut Vec<PB>) {
        for e in fs::read_dir(d).unwrap() {
            let p: PB = e.unwrap().path();
            if p.is_dir() {
                sources(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    #[test]
    fn no_build_code_reads_the_game_path_around_romfs() {
        let top: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut all: Vec<PB> = Vec::new();
        for d in ["randomizer/game/src", "randomizer/cosmetics/src", "randomizer/core/src", "web/src"] {
            sources(&top.join(d), &mut all);
        }
        assert!(all.len() > 200, "{} files", all.len());
        let mut bad: Vec<String> = Vec::new();
        for p in &all {
            let t: String = fs::read_to_string(p).unwrap();
            let code = t.lines().enumerate().take_while(|(_, l)| !l.starts_with("mod tests {") && !l.starts_with("pub mod tests {"));
            for (n, l) in code {
                let joined: bool = l.match_indices("romfs.join(").any(|(i, _)| !l[..i].ends_with(|c: char| c == '_' || c.is_alphanumeric()));
                let direct: bool = ["fs::read(romfs", "fs::metadata(romfs", "fs::read_dir(romfs", "File::open(romfs"].iter().any(|x| l.contains(x));
                if joined || direct {
                    bad.push(format!("{}:{}: {}", p.display(), n + 1, l.trim()));
                }
            }
        }
        assert!(bad.is_empty(), "a game package is not a folder, read the game through Romfs (read, read_opt, head, size, has, has_dir, list):\n{}", bad.join("\n"));
    }

    #[test]
    fn a_mount_serves_its_root_until_it_is_dropped_and_never_hides_a_real_path() {
        let d: PB = dir("mount");
        let at: PB = d.join("served");
        let m: Mount = Mount::new(&at, Arc::new(Folder::new(&d))).unwrap();
        assert!(!at.exists());
        assert_eq!(open(&at).size("Pack/Actor/A.bin").unwrap(), Some(6));
        assert!(Mount::new(&at, Arc::new(Folder::new(&d))).is_err());
        assert!(Mount::new(&d, Arc::new(Folder::new(&d))).is_err());
        drop(m);
        assert_eq!(open(&at).size("Pack/Actor/A.bin").unwrap(), None);
        let _ = fs::remove_dir_all(&d);
    }
}
