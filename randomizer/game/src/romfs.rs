use std::path::{Path as P, PathBuf as PB};
use std::sync::Arc;

use crate::byml::Byml;
use crate::error::{Error, Res};
use crate::files::{self, Files};
use crate::sarc;
use crate::zs::Zs;

const DICTS: &str = "Pack/ZsDic.pack.zs";

pub struct Romfs {
    root: PB,
    files: Arc<dyn Files>,
    pub zs: Zs,
}

impl Romfs {
    pub fn open(root: &P) -> Res<Romfs> {
        let mut rf: Romfs = Romfs::bare(root);
        let pack: Vec<u8> = rf.read_zs(DICTS)?;
        for e in sarc::parse(&pack)? {
            if e.name.ends_with(".zsdic") {
                rf.zs.add_dict(&e.data)?;
            }
        }
        Ok(rf)
    }

    pub fn bare(root: &P) -> Romfs {
        Romfs { root: root.to_path_buf(), files: files::open(root), zs: Zs::new() }
    }

    pub fn again(&self) -> Res<Romfs> {
        Romfs::open(&self.root)
    }

    fn failed(&self, r: &str, e: Error) -> Error {
        match e {
            Error::BadPath(_) => e,
            e => Error::Msg(format!("could not read {r} from the game {}: {e}", self.files.kind())),
        }
    }

    fn missing(&self, r: &str) -> Error {
        let k: &str = self.files.kind();
        let why: &str = if k == "folder" {
            "The mod build needs the game extracted with the 1.1.1 update installed, so this folder is probably an older version or an incomplete extraction"
        } else {
            "The mod build needs the whole game with the 1.1.1 update, so this package is probably an older version or holds only part of the game"
        };
        Error::Msg(format!("the game {k} has no {r}. {why}"))
    }

    pub fn read_opt(&self, r: &str) -> Res<Option<Vec<u8>>> {
        self.files.read(r).map_err(|e| self.failed(r, e))
    }

    pub fn read(&self, r: &str) -> Res<Vec<u8>> {
        self.read_opt(r)?.ok_or_else(|| self.missing(r))
    }

    pub fn head(&self, r: &str, n: usize) -> Res<Vec<u8>> {
        self.files.head(r, n).map_err(|e| self.failed(r, e))?.ok_or_else(|| self.missing(r))
    }

    pub fn size(&self, r: &str) -> Res<Option<u64>> {
        self.files.size(r).map_err(|e| self.failed(r, e))
    }

    pub fn has(&self, r: &str) -> Res<bool> {
        Ok(self.size(r)?.is_some())
    }

    pub fn has_dir(&self, sub: &str) -> Res<bool> {
        self.files.has_dir(sub).map_err(|e| self.failed(sub, e))
    }

    pub fn read_zs(&mut self, r: &str) -> Res<Vec<u8>> {
        let b: Vec<u8> = self.read(r)?;
        self.zs.decompress(&b)
    }

    pub fn read_byml(&mut self, r: &str) -> Res<Byml> {
        let b: Vec<u8> = if r.ends_with(".zs") { self.read_zs(r)? } else { self.read(r)? };
        Byml::parse(&b)
    }

    pub fn list(&self, sub: &str) -> Res<Vec<String>> {
        self.files.list(sub).map_err(|e| self.failed(sub, e))?.ok_or_else(|| self.missing(sub))
    }

    pub fn tops(&self) -> Res<Vec<String>> {
        self.files.tops()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Broken;

    impl Files for Broken {
        fn kind(&self) -> &'static str {
            "package"
        }

        fn read(&self, r: &str) -> Res<Option<Vec<u8>>> {
            if r == "Bad" { Err(Error::Format("damaged")) } else { Ok(None) }
        }

        fn head(&self, r: &str, _: usize) -> Res<Option<Vec<u8>>> {
            self.read(r)
        }

        fn size(&self, r: &str) -> Res<Option<u64>> {
            Ok(self.read(r)?.map(|b| b.len() as u64))
        }

        fn has_dir(&self, _: &str) -> Res<bool> {
            Ok(false)
        }

        fn list(&self, _: &str) -> Res<Option<Vec<String>>> {
            Ok(None)
        }

        fn tops(&self) -> Res<Vec<String>> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn a_failed_read_is_never_taken_for_a_missing_file_and_errors_name_the_source() {
        let at: PB = std::env::temp_dir().join(format!("ootrr_romfs_broken_{}", std::process::id()));
        let _m: files::Mount = files::Mount::new(&at, Arc::new(Broken)).unwrap();
        let rf: Romfs = Romfs::bare(&at);
        assert!(!rf.has("Gone").unwrap() && rf.read_opt("Gone").unwrap().is_none());
        assert!(rf.read("Gone").unwrap_err().to_string().starts_with("the game package has no Gone. "));
        for e in [rf.read_opt("Bad").unwrap_err(), rf.has("Bad").unwrap_err(), rf.read("Bad").unwrap_err(), rf.head("Bad", 1).unwrap_err()] {
            assert_eq!(e.to_string(), "could not read Bad from the game package: format: damaged");
        }
        assert!(Romfs::open(&at).is_err_and(|e| e.to_string().contains("the game package has no Pack/ZsDic.pack.zs")));
        let dir: PB = at.with_extension("none");
        assert!(Romfs::open(&dir).is_err_and(|e| e.to_string().contains("the game folder has no Pack/ZsDic.pack.zs")));
    }
}
