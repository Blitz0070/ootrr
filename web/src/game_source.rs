//! Where the game files come from, and how a job gets one root to read them from.
//!
//! A game is an extracted folder or a packed `.nup` / `.nx`, optionally with a separate
//! v1.1.1 update that is also a folder or a package. The build and the tracker read one
//! root through `Romfs`, so a job prepares one:
//!
//! - Folders only: the game folder itself, or, with an update, the link-only view of
//!   `game_view` (no game data is copied).
//! - A package anywhere: a root that is not a real path, served by `container::files`. Every
//!   file of the game can be read through it, and only the files a job reads are unpacked,
//!   when it reads them, into a temporary folder in the app's data folder. The folder is
//!   deleted when the job ends. Files that come from a folder are read where they are.

use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::io;
use std::path::{Path as P, PathBuf as PB};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ootrr_core::container::files::Packed;
use ootrr_core::container::{Archive, FileRef, Game};
use ootrr_core::files::Mount;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Side {
    /// A romfs folder.
    Folder(PB),
    /// A `.nup` or `.nx` file.
    Pack(PB),
}

#[derive(Clone, Debug)]
pub struct Source {
    pub base: Side,
    /// A separate v1.1.1 update laid over a v1.0.0 `base`.
    pub update: Option<Side>,
    /// `base` is a package holding both the base game and its v1.1.1 update.
    pub update_in_pack: bool,
}

impl Source {
    pub fn folder(r: PB) -> Source {
        Source { base: Side::Folder(r), update: None, update_in_pack: false }
    }

    pub fn packed(&self) -> bool {
        matches!(self.base, Side::Pack(_)) || matches!(self.update, Some(Side::Pack(_)))
    }

    /// There is a v1.1.1 update whose files can be added to a mod.
    pub fn has_update(&self) -> bool {
        self.update.is_some() || self.update_in_pack
    }

    /// The job step that prepares the files, when there is one.
    pub fn step(&self) -> Option<&'static str> {
        if self.packed() {
            Some(PACK_STEP)
        } else if self.update.is_some() {
            Some(VIEW_STEP)
        } else {
            None
        }
    }
}

pub const VIEW_STEP: &str = "Lay the v1.1.1 update over the v1.0.0 game (links only, nothing is copied)";
pub const PACK_STEP: &str = "Open the game package (each file is unpacked when it is needed)";

/// What a container holds, for checking it: its newest tree's romfs file names.
pub struct PackInfo {
    pub kind: &'static str,
    pub files: BS<String>,
    pub standalone: bool,
    /// The newest tree is an update and the base is in the same file.
    pub update_in_pack: bool,
}

pub fn pack_info(p: &P) -> Result<PackInfo, String> {
    let a: Archive = Archive::open(p).map_err(|e| e.to_string())?;
    let g: Game = a.game().map_err(|e| e.to_string())?;
    let files: BS<String> = g.newest.files.keys().filter_map(|k| k.strip_prefix("romfs/")).map(|s| s.to_string()).collect();
    Ok(PackInfo { kind: a.kind(), files, standalone: g.newest.standalone, update_in_pack: g.newest.update && g.base.is_some() })
}

/// One root to read the game from, through `Romfs`. What a package unpacked is removed on drop.
pub struct Prepared {
    pub romfs: PB,
    mount: Option<Mount>,
    temp: Option<PB>,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        self.mount = None;
        if let Some(t) = &self.temp {
            let _ = remove_ours(t);
        }
    }
}

const MARK: &str = ".ootrr-unpack";
static SEQ: AtomicU64 = AtomicU64::new(0);

fn pid() -> u32 {
    if cfg!(target_os = "wasi") { 0 } else { std::process::id() }
}

fn unpack_root(data: &P) -> PB {
    data.join("ootrr").join("unpack")
}

/// Removes a folder only when it carries our marker. `remove_dir_all` removes links
/// themselves and never follows them, so a hard link back to a game folder only drops a link.
fn remove_ours(t: &P) -> io::Result<()> {
    if t.join(MARK).is_file() { fs::remove_dir_all(t) } else { Ok(()) }
}

/// Removes temporary unpacks that an earlier run of the app left behind.
fn sweep(root: &P) {
    let mine: String = format!("{}-", pid());
    for e in fs::read_dir(root).into_iter().flatten().flatten() {
        let n: String = e.file_name().to_string_lossy().into_owned();
        if !n.starts_with(&mine) {
            let _ = remove_ours(&e.path());
        }
    }
}

pub fn prepare(src: &Source) -> Result<Prepared, String> {
    let data = || crate::datadir::base().ok_or_else(|| "Game folder: there is no app data folder to work in. Set OOTRR_DATA_DIR.".to_string());
    if !src.packed() {
        return match (&src.base, &src.update) {
            (Side::Folder(b), None) => Ok(Prepared { romfs: b.clone(), mount: None, temp: None }),
            (Side::Folder(b), Some(Side::Folder(u))) => crate::game_view::layered(&data()?, b, u).map(|r| Prepared { romfs: r, mount: None, temp: None }).map_err(|e| format!("Game folder: {e}")),
            _ => unreachable!(),
        };
    }
    packed(src, &data()?)
}

fn packed(src: &Source, data: &P) -> Result<Prepared, String> {
    let root: PB = unpack_root(data);
    fs::create_dir_all(&root).map_err(|e| format!("Game package: {e}"))?;
    sweep(&root);
    let dir: PB = root.join(format!("{}-{}", pid(), SEQ.fetch_add(1, Ordering::Relaxed)));
    let _ = fs::remove_dir_all(&dir);
    let cache: PB = dir.join("files");
    fs::create_dir_all(&cache).and_then(|_| fs::write(dir.join(MARK), b"Temporary game files for one job. Safe to delete.")).map_err(|e| format!("Game package: {e}"))?;
    let mut out: Prepared = Prepared { romfs: dir.join("romfs"), mount: None, temp: Some(dir) };
    let mut files: Packed = Packed::new(&cache);
    for side in std::iter::once(&src.base).chain(src.update.iter()) {
        match side {
            Side::Folder(r) => files.add_folder(r, crate::game_view::files(r).map_err(|e| format!("Game folder: {e}"))?),
            Side::Pack(p) => Archive::open(p).and_then(|a| files.add_pack(a)).map_err(|e| format!("Game package: {e}"))?,
        }
    }
    out.mount = Some(Mount::new(&out.romfs, Arc::new(files)).map_err(|e| format!("Game package: {e}"))?);
    Ok(out)
}

/// The v1.1.1 update's own `romfs` and `exefs` files, for adding to a mod.
enum UpdateFiles {
    Dir(PB),
    Pack(Archive, BM<String, FileRef>),
}

fn update_files(src: &Source) -> Result<UpdateFiles, String> {
    let from_pack = |p: &P| -> Result<UpdateFiles, String> {
        let a: Archive = Archive::open(p).map_err(|e| e.to_string())?;
        let ch: BM<String, FileRef> = a.game().map_err(|e| e.to_string())?.changed();
        Ok(UpdateFiles::Pack(a, ch))
    };
    match (&src.update, src.update_in_pack, &src.base) {
        (Some(Side::Folder(r)), _, _) => match r.file_name().and_then(|n| n.to_str()) {
            Some(n) if n.eq_ignore_ascii_case("romfs") => Ok(UpdateFiles::Dir(r.parent().unwrap().to_path_buf())),
            _ => Err("the update files can only be added when the update's romfs folder sits next to its exefs folder".to_string()),
        },
        (Some(Side::Pack(p)), _, _) => from_pack(p),
        (None, true, Side::Pack(p)) => from_pack(p),
        _ => Err("there is no separate v1.1.1 update to add".to_string()),
    }
}

/// Adds the update's own `romfs` and `exefs` files to the mod, under the mod's files: a
/// file the mod already writes is kept. Files are copied or written, never linked, so
/// nothing written to the mod later can reach the update; on APFS, Btrfs and ReFS a copy
/// is a clone that takes no extra space.
pub fn add_update(src: &Source, root: &P) -> Result<usize, String> {
    let mut n: usize = 0;
    let fresh = |rel: &str| -> Option<PB> {
        if rel.split('/').any(|x| x.starts_with('.')) {
            return None;
        }
        let to: PB = rel.split('/').fold(root.to_path_buf(), |a, s| a.join(s));
        (!to.exists() && fs::symlink_metadata(&to).is_err()).then_some(to)
    };
    let put = |to: &P, f: &dyn Fn(&P) -> io::Result<()>| -> Result<(), String> {
        fs::create_dir_all(to.parent().unwrap()).and_then(|_| f(to)).map_err(|e| e.to_string())
    };
    match update_files(src)? {
        UpdateFiles::Dir(top) => {
            for part in ["romfs", "exefs"] {
                let s: PB = top.join(part);
                if !s.is_dir() {
                    continue;
                }
                for f in crate::game_view::files(&s).map_err(|e| e.to_string())? {
                    let Some(to) = fresh(&format!("{part}/{f}")) else { continue };
                    let from: PB = f.split('/').fold(s.clone(), |a, x| a.join(x));
                    put(&to, &|t| fs::copy(&from, t).map(|_| ()))?;
                    n += 1;
                }
            }
        }
        UpdateFiles::Pack(a, files) => {
            for (k, f) in files {
                if !(k.starts_with("romfs/") || k.starts_with("exefs/")) {
                    continue;
                }
                let Some(to) = fresh(&k) else { continue };
                let b: Vec<u8> = a.read(&f).map_err(|e| e.to_string())?;
                put(&to, &|t| fs::write(t, &b))?;
                n += 1;
            }
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    use ootrr_core::container::fixture::{Item, write};
    use ootrr_core::container::nup::KIND_BASE;
    use ootrr_core::romfs::Romfs;

    const BASE: u64 = 0x0400486024DEC000;

    fn tmp(tag: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr_source_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_package_job_reads_any_file_and_leaves_nothing_behind() {
        let d: PB = tmp("job");
        let p: PB = d.join("g.nup");
        let game = vec![Item::Dir("Pack", vec![Item::File("a", b"packed", true)]), Item::Dir("Nobody", vec![Item::Dir("Listed", vec![Item::File("This.bgyml", b"read me", false)])])];
        write(&p, &[(BASE, 0, KIND_BASE, 0, game, vec![])]);
        let f: PB = d.join("update");
        fs::create_dir_all(f.join("Pack")).unwrap();
        fs::write(f.join("Pack").join("a"), b"updated").unwrap();
        let alone: Source = Source { base: Side::Pack(p.clone()), update: None, update_in_pack: false };
        let mixed: Source = Source { base: Side::Pack(p.clone()), update: Some(Side::Folder(f)), update_in_pack: false };
        for (src, want) in [(alone, "packed"), (mixed, "updated")] {
            let job: Prepared = packed(&src, &d.join("data")).unwrap();
            let romfs: PB = job.romfs.clone();
            assert!(!romfs.exists(), "a package is never served as a half-filled folder");
            let rf: Romfs = Romfs::bare(&romfs);
            assert_eq!(rf.read("Pack/a").unwrap(), want.as_bytes());
            assert_eq!(rf.read("Nobody/Listed/This.bgyml").unwrap(), b"read me");
            assert_eq!(rf.list("Nobody").unwrap(), ["Nobody/Listed/This.bgyml"]);
            assert!(!rf.has("Pack/none").unwrap());
            drop(job);
            assert_eq!(fs::read_dir(unpack_root(&d.join("data"))).unwrap().count(), 0);
        }
        let bad: Source = Source { base: Side::Pack(d.join("none.nup")), update: None, update_in_pack: false };
        assert!(packed(&bad, &d.join("data")).is_err());
        assert_eq!(fs::read_dir(unpack_root(&d.join("data"))).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&d);
    }
}
