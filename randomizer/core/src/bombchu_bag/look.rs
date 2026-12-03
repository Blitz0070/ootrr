use crate::bombchu_bag::{BAG, PROJECT};
use crate::error::{Error as E, Res};
use crate::fres::merge::{check, collapse, merge, Merged, Place};
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::zs;

pub const CHU_MODEL: &str = "Item_Bombchu";
pub const BONE: &str = "Skl_Root";
/// The bombs that hang off the bomb bag: the Bombchu Bag shows a Bombchu instead.
pub const BOMBS: [&str; 2] = ["Bomb_2__Mt_Obj_Bomb", "Metal_1_1__Mt_Obj_Bomb_Metal"];
const FLAG: &[u8] = b"LoadAttachAnim.flag";
pub const PLACE: Place = Place { scale: [0.3, 0.27, 0.22], at: [0.0, 0.055, 0.057] };

pub struct Look {
    pub out: Out,
    /// The bag's attached animations under the new project name. The bag model carries
    /// `LoadAttachAnim.flag`, and the game looks that file up by project: without it the game
    /// crashes when the bag's actor is built (the scene holding the bag never loads).
    pub anim: Out,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

pub fn model_file() -> String {
    format!("Model/{PROJECT}.{BAG}.bfres.zs")
}

pub fn attached(project: &str) -> String {
    format!("Model/{project}.anim.bfres.zs")
}

pub fn bag_file() -> String {
    format!("Model/{BAG}.{BAG}.bfres.zs")
}

pub fn chu_file() -> String {
    format!("Model/{CHU_MODEL}.{CHU_MODEL}.bfres.zs")
}

pub fn make(rf: &mut Romfs) -> Res<Look> {
    let z: Vec<u8> = rf.read(&bag_file())?;
    let bag: Vec<u8> = rf.zs.decompress(&z)?;
    let chu: Vec<u8> = rf.read_zs(&chu_file())?;
    let m: Merged = merge(&bag, &chu, PLACE, BONE).map_err(|e| E::Msg(format!("bombchu bag: the bag and chu models do not merge: {e}")))?;
    let mut m: Merged = m;
    collapse(&mut m.bytes, &BOMBS).map_err(|e| E::Msg(format!("bombchu bag: the bag's bombs cannot be hidden: {e}")))?;
    check(&m.bytes).map_err(|e| E::Msg(format!("bombchu bag: the merged model fails its check: {e}")))?;
    let out: Out = Out { path: model_file(), old: 0, new: m.bytes.len(), z: zs::compress_raw(&m.bytes, zs::dict_of(&z))? };
    if !m.bytes.windows(FLAG.len()).any(|w| w == FLAG) {
        return Err(E::Msg("bombchu bag: the bag model no longer asks for attached animations, drop the copy".to_string()));
    }
    let az: Vec<u8> = rf.read(&attached(BAG))?;
    let anim: Out = Out { path: attached(PROJECT), old: 0, new: rf.zs.decompress(&az)?.len(), z: az };
    Ok(Look { out, anim, min: m.min, max: m.max })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_a_new_project_of_the_bag_model() {
        assert_eq!(model_file(), "Model/Item_BombchuBag.Item_BombBag_Small.bfres.zs");
        assert_eq!(bag_file(), "Model/Item_BombBag_Small.Item_BombBag_Small.bfres.zs");
        assert!(PLACE.scale.iter().all(|s| *s > 0.0 && *s < 0.5));
        assert!(PLACE.scale[0] > PLACE.scale[1] && PLACE.scale[2] < PLACE.scale[1]);
    }

    #[test]
    fn the_real_models_merge_with_the_chu_face_out_front() {
        let Some(root) = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from).filter(|p| p.join("Model").is_dir()) else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let l: Look = make(&mut rf).unwrap();
        assert_eq!(l.out.path, model_file());
        assert_eq!(l.anim.path, "Model/Item_BombchuBag.anim.bfres.zs");
        assert_eq!(rf.zs.decompress(&l.anim.z).unwrap(), rf.read_zs(&attached(BAG)).unwrap());
        assert!(l.max[2] > 0.09, "{:?}", l.max);
        let raw: Vec<u8> = rf.zs.decompress(&l.out.z).unwrap();
        let m: crate::fres::model::Model = crate::fres::model::read(&raw).unwrap();
        for sh in &m.shapes {
            let v: &crate::fres::model::Vtx = &m.vtx[usize::from(sh.vbi)];
            let p: crate::fres::model::Attr = crate::fres::model::Model::attr(v, "_p0").unwrap();
            let flat: bool = (0..v.count).all(|i| {
                let q: usize = m.gpu + v.offset + v.stride * i + p.offset;
                raw[q..q + 6].iter().all(|b| *b == 0)
            });
            assert_eq!(flat, BOMBS.contains(&sh.name.as_str()), "{}", sh.name);
        }
        let plain: Vec<u8> = rf.read_zs(&bag_file()).unwrap();
        let chu: Vec<u8> = rf.read_zs(&chu_file()).unwrap();
        let whole: Merged = merge(&plain, &chu, PLACE, BONE).unwrap();
        assert_eq!(whole.bytes.len(), raw.len());
        let changed: usize = whole.bytes.iter().zip(raw.iter()).filter(|(a, b)| a != b).count();
        let bombs: usize = m.shapes.iter().filter(|s| BOMBS.contains(&s.name.as_str())).map(|s| m.vtx[usize::from(s.vbi)].count * 6).sum();
        assert!(changed > 0 && changed <= bombs, "{changed} bytes differ, the bombs hold {bombs}");
        assert!(l.min[2] > -0.089, "{:?}", l.min);
        let raw: Vec<u8> = rf.zs.decompress(&l.out.z).unwrap();
        assert_eq!(raw.len(), l.out.new);
        check(&raw).unwrap();
    }
}
