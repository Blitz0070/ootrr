use super::graph::{element_hit, or_into, source, write};
use crate::ainb::Ainb;
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::{rewrite, Out};

pub const PACKS: [&str; 3] = ["Obj_SolarSwitch_A_01", "Obj_SolarSwitch_A_02", "Obj_SolarSwitch_A_03"];
pub const PARAM: &str = "Actor/Obj_SolarSwitch_A_01.engine__actor__ActorParam.bgyml";
pub const IRRADIATED: &str = "QueryChemicalIsIrradiated";
pub const SET_BOOL: &str = "ExecuteBlackboardSetBool";
pub const KEY: &str = "IsHit";
pub const LIGHT: i32 = 10;

pub fn lit_setters(a: &Ainb) -> Vec<usize> {
    let lights: Vec<usize> = a.find_els(IRRADIATED);
    a.find_els(SET_BOOL)
        .into_iter()
        .filter(|&i| a.prop_str(i, "BlackboardKey") == Some(KEY))
        .filter(|&i| source(a, i, "Bool").is_some_and(|(s, p)| p == 0 && lights.contains(&s)))
        .collect()
}

pub fn edit_ai(raw: &[u8]) -> Res<Option<Vec<u8>>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let setters: Vec<usize> = lit_setters(&a);
    if setters.is_empty() {
        return Ok(None);
    }
    let hit: usize = element_hit(&mut a, LIGHT, "ootrr sunlight arrows hit")?;
    for (n, i) in setters.into_iter().enumerate() {
        or_into(&mut a, i, "Bool", hit, &format!("ootrr sunlight arrows lit {n}"))?;
    }
    write(&a).map(Some)
}

pub fn edit_pack(raw: &[u8], life: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    super::give_life(&mut es, PARAM, life)?;
    let mut n: usize = 0;
    for e in es.iter_mut().filter(|e| e.name.starts_with("AI/") && e.name.ends_with(".root.ainb")) {
        if let Some(b) = edit_ai(&e.data)? {
            e.data = b;
            n += 1;
        }
    }
    if n == 0 {
        return Err(Error::Format("arrows: a sun switch pack has no AI that reads the light, the game files differ"));
    }
    sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, life: &[u8]) -> Res<Vec<Out>> {
    PACKS.iter().map(|p| rewrite(rf, &super::pack_of(p), |raw| edit_pack(raw, life))).collect()
}
