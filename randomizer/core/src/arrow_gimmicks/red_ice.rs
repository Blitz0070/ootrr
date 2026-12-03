use super::graph::{element_hit, kids, or_into, selectors_fed, source, write, OR};
use crate::ainb::Ainb;
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::{rewrite, Out};

pub const PACKS: [&str; 7] = ["Obj_RedIce_A_01", "Obj_RedIce_A_02", "Obj_RedIce_A_04", "Obj_RedIce_A_06", "Obj_RedIce_A_07", "Obj_RedIce_A_08", "Obj_RedIce_A_09"];
pub const PARAM: &str = "Actor/Obj_RedIce_A_01.engine__actor__ActorParam.bgyml";
pub const AI: &str = "AI/Obj_RedIce_A_01.root.ainb";
pub const MESSAGE: &str = "QueryMessageBlueFireReceiveMessage";
pub const FIXED: i16 = 0;
pub const RECEIVED: i16 = 1;
pub const FROZEN: i32 = 1;

pub fn melt_gates(a: &Ainb) -> Res<(usize, usize)> {
    let m: usize = match a.find_els(MESSAGE).as_slice() {
        [m] => *m,
        _ => return Err(Error::Format("arrows: the red ice AI has no single blue fire message query, the game files differ")),
    };
    let named: Vec<usize> = a.find_els(OR).into_iter().filter(|&i| source(a, i, "ValueA") == Some((m, FIXED))).collect();
    let mut hits: Vec<(usize, usize)> = Vec::new();
    for gate in selectors_fed(a, m, RECEIVED) {
        for k in kids(a, gate) {
            if named.iter().any(|&d| a.el_type(k) == super::graph::SELECTOR && source(a, k, "Input") == Some((d, 0))) {
                hits.push((gate, k));
            }
        }
    }
    match hits.as_slice() {
        [one] => Ok(*one),
        _ => Err(Error::Msg(format!("arrows: expected one blue fire melt gate in the red ice AI, found {}", hits.len()))),
    }
}

pub fn edit_ai(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let (gate, target): (usize, usize) = melt_gates(&a)?;
    let hit: usize = element_hit(&mut a, FROZEN, "ootrr blue fire arrows hit")?;
    or_into(&mut a, gate, "Input", hit, "ootrr blue fire arrows melt")?;
    or_into(&mut a, target, "Input", hit, "ootrr blue fire arrows target")?;
    write(&a)
}

pub fn edit_pack(raw: &[u8], life: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    super::give_life(&mut es, PARAM, life)?;
    let e: &mut Entry = es.iter_mut().find(|e| e.name == AI).ok_or_else(|| Error::Msg(format!("arrows: a red ice pack has no {AI}")))?;
    e.data = edit_ai(&e.data)?;
    sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, life: &[u8]) -> Res<Vec<Out>> {
    PACKS.iter().map(|p| rewrite(rf, &super::pack_of(p), |raw| edit_pack(raw, life))).collect()
}
