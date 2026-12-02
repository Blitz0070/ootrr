//! The gold look: a copy of each breakable's model under a new project name that reads a gold
//! copy of its albedo texture. The broken pieces keep the game's texture.

use super::{Kind, KINDS};
use crate::error::{Error as E, Res};
use crate::key_colors::look::{mean, metal};
use crate::romfs::Romfs;
use crate::song_models::{rename, tex_file};
use crate::staging::Out;
use crate::tex::repaint;
use crate::zs;

pub const GOLD: [u8; 3] = [255, 196, 38];

pub fn model_file(project: &str, fmdb: &str) -> String {
    format!("Model/{project}.{fmdb}.bfres.zs")
}

pub fn attached(project: &str) -> String {
    format!("Model/{project}.anim.bfres.zs")
}

/// The game file whose size-table entry a gold file starts from.
pub fn size_peer(path: &str) -> Option<String> {
    for k in &KINDS {
        if path == model_file(&k.gold_project(), k.fmdb) {
            return Some(model_file(k.project, k.fmdb));
        }
        if path == tex_file(k.gold) {
            return Some(tex_file(k.tex));
        }
        if path == attached(&k.gold_project()) {
            return Some(attached(k.project));
        }
    }
    None
}

pub fn model(raw: &[u8], k: &Kind) -> Res<Vec<u8>> {
    let mut b: Vec<u8> = raw.to_vec();
    if rename(&mut b, k.tex, k.gold)? == 0 {
        return Err(E::Msg(format!("gold twins: the model of {} does not read {}, the game files differ", k.from, k.tex)));
    }
    Ok(b)
}

pub fn texture(raw: &[u8], k: &Kind) -> Res<Vec<u8>> {
    let mut t: Vec<u8> = raw.to_vec();
    let m: f32 = mean(&t)?;
    if repaint::repaint(&mut t, &|px| metal(px, GOLD, m))?.changed == 0 {
        return Err(E::Msg(format!("gold twins: the texture of {} could not be recoloured", k.from)));
    }
    if rename(&mut t, k.tex, k.gold)? == 0 {
        return Err(E::Msg(format!("gold twins: the texture file of {} does not name {}, the game files differ", k.from, k.tex)));
    }
    Ok(t)
}

pub fn stage(rf: &mut Romfs, outs: &mut Vec<Out>, kinds: &[&'static Kind]) -> Res<()> {
    for k in kinds {
        let project: String = k.gold_project();
        let mp: String = model_file(&project, k.fmdb);
        if rf.has(&mp)? || rf.has(&tex_file(k.gold))? {
            return Err(E::Msg(format!("gold twins: the game already ships the gold look of {}", k.from)));
        }
        let mz: Vec<u8> = rf.read(&model_file(k.project, k.fmdb))?;
        let m: Vec<u8> = model(&rf.zs.decompress(&mz)?, k)?;
        outs.push(Out { path: mp, old: 0, new: m.len(), z: zs::compress_raw(&m, zs::dict_of(&mz))? });
        let tz: Vec<u8> = rf.read(&tex_file(k.tex))?;
        let t: Vec<u8> = texture(&rf.zs.decompress(&tz)?, k)?;
        outs.push(Out { path: tex_file(k.gold), old: 0, new: t.len(), z: zs::compress_raw(&t, zs::dict_of(&tz))? });
        let ap: String = attached(&project);
        if rf.has(&attached(k.project))? && !outs.iter().any(|o| o.path == ap) {
            let z: Vec<u8> = rf.read(&attached(k.project))?;
            let n: usize = rf.zs.decompress(&z)?.len();
            outs.push(Out { path: ap, old: 0, new: n, z });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tex::{bntx, surface};

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    #[test]
    fn every_gold_file_has_a_game_file_to_take_its_size_from() {
        for k in &KINDS {
            assert_eq!(size_peer(&model_file(&k.gold_project(), k.fmdb)), Some(model_file(k.project, k.fmdb)));
            assert_eq!(size_peer(&tex_file(k.gold)), Some(tex_file(k.tex)));
            assert_eq!(size_peer(&attached(&k.gold_project())), Some(attached(k.project)));
            assert_eq!(size_peer(&model_file(k.project, k.fmdb)), None);
        }
    }

    #[test]
    fn each_kind_gets_a_model_that_reads_a_yellow_texture_of_the_same_size() {
        let Some(mut rf) = real() else { return };
        let all: Vec<&'static Kind> = KINDS.iter().collect();
        let mut outs: Vec<Out> = Vec::new();
        stage(&mut rf, &mut outs, &all).unwrap();
        let paths: std::collections::BTreeSet<&str> = outs.iter().map(|o| o.path.as_str()).collect();
        assert_eq!(paths.len(), outs.len(), "a file is written twice");
        for k in &KINDS {
            let m: &Out = outs.iter().find(|o| o.path == model_file(&k.gold_project(), k.fmdb)).unwrap();
            let was: Vec<u8> = rf.read_zs(&model_file(k.project, k.fmdb)).unwrap();
            let now: Vec<u8> = rf.zs.decompress(&m.z).unwrap();
            assert_eq!(now.len(), was.len(), "{}", k.from);
            let has = |b: &[u8], s: &str| b.windows(s.len()).any(|w| w == s.as_bytes());
            assert!(has(&now, k.gold) && !has(&now, k.tex), "{}", k.from);
            let t: &Out = outs.iter().find(|o| o.path == tex_file(k.gold)).unwrap();
            let old: Vec<u8> = rf.read_zs(&tex_file(k.tex)).unwrap();
            let new: Vec<u8> = rf.zs.decompress(&t.z).unwrap();
            assert_eq!(new.len(), old.len(), "{}", k.from);
            let ts: Vec<bntx::Tex> = bntx::parse(&new).unwrap();
            assert_eq!(ts[0].name, k.gold);
            let img = surface::decode(&new, &ts[0]).unwrap();
            let (mut r, mut g, mut b): (u64, u64, u64) = (0, 0, 0);
            for c in img.px.chunks_exact(4) {
                r += u64::from(c[0]);
                g += u64::from(c[1]);
                b += u64::from(c[2]);
            }
            assert!(r > g && g > 2 * b, "{} is not yellow: {r} {g} {b}", k.from);
            assert_eq!(rf.has(&attached(k.project)).unwrap(), outs.iter().any(|o| o.path == attached(&k.gold_project())), "{}", k.from);
        }
    }
}
