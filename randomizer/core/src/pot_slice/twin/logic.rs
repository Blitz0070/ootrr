//! The scene logic of the twins. A broken twin creates its pickup (as a broken crate creates a
//! Gold Skulltula in the game), and the pickup's `Dead` output, true once it is taken, drives a
//! node that sets the saved flag of the location (as the game does for the pickups Zora 009
//! asks for). The graph starts from a small graph of the game, as the enemy gates do.

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb};
use crate::error::{Error as E, Res};

pub const GRAPH: &str = crate::difficulty::gates::GRAPH;
pub const BASE: &str = "Gimmick_GoldTwin";
pub const ACTOR: &str = "ActorLogicSimpleActor";
pub const SET: &str = "TriggerGameDataSetBoolTrue";
pub const NAME: &str = "InstanceName";
pub const FLAG: &str = "GameDataNameBool";
pub const DRIVE: &str = "IsDrive";
pub const DEAD: &str = "Dead";
pub const CREATE: &str = "Logic_Create";
/// How many twins share one logic group.
pub const CHUNK: usize = 16;
const INT: usize = 0;
pub const BOOL: usize = 1;
pub const STR: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: String,
    /// The id of the pickup the twin reveals.
    pub pick: String,
    pub flag: String,
}

/// The module path a scene names and the file the graph is written to.
pub fn names(tag: u16) -> (String, String) {
    let n: String = format!("{BASE}_{tag:04x}");
    (format!("Logic/Module/{BASE}/{n}.logic.module.ain"), format!("Logic/{n}.logic.module.ainb"))
}

pub fn unused(a: &Ainb, id: &str) -> Res<()> {
    if (0..a.els.len()).any(|i| a.prop_str(i, NAME) == Some(id)) {
        return Err(E::Msg(format!("gold twins: the graph already has a node named {id}")));
    }
    Ok(())
}

fn actor(a: &mut Ainb, id: &str, after: Option<usize>) -> Res<usize> {
    unused(a, id)?;
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let name: Vec<u8> = a.pool.add(id).to_le_bytes().to_vec();
    let seed: String = format!("{} {id}", super::SEED);
    let mut s: Spec = Spec::node(ACTOR, &seed).prop(STR, NAME, name);
    s = match after {
        Some(at) => s.linked(BOOL, CREATE, at, 0),
        None => s.idle(BOOL, CREATE, 1u32.to_le_bytes().to_vec()),
    };
    s = s.idle(BOOL, "Logic_Delete", zero.clone()).idle(BOOL, "RespawnTrigger", zero).out(BOOL, DEAD).spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    a.add_node(&s)
}

/// Adds the pickup that the node `twin` reveals and the setter of the flag that follows it.
pub fn reveal(a: &mut Ainb, twin: usize, m: &Member) -> Res<()> {
    let taken: usize = actor(a, &m.pick, Some(twin))?;
    let flag: Vec<u8> = a.pool.add(&m.flag).to_le_bytes().to_vec();
    let seed: String = format!("{} {} set", super::SEED, m.id);
    let mut t: Spec = Spec::node(SET, &seed).idle(INT, "GameDataArrayIndex", (-1i32).to_le_bytes().to_vec()).linked(BOOL, DRIVE, taken, 0).constant(STR, FLAG, flag);
    t.role = QUERY;
    a.add_node(&t)?;
    Ok(())
}

pub fn wire(a: &mut Ainb, ms: &[Member]) -> Res<()> {
    for m in ms {
        let twin: usize = actor(a, &m.id, None)?;
        reveal(a, twin, m)?;
    }
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("gold twins: the logic graph no longer checks out: {}", bad.join(", "))));
    }
    Ok(())
}

pub fn build(template: &[u8], ms: &[Member]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(template)?;
    wire(&mut a, ms)?;
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out {
        return Err(E::Format("gold twins: the logic graph does not read back"));
    }
    Ok(out)
}

fn source(a: &Ainb, i: usize, input: &str) -> Option<usize> {
    let x = a.input(BOOL, a.find_in(i, BOOL, input)?)?;
    (x.src >= 0 && x.plug == 0 && super::steer::NODES.iter().any(|n| n.0 == a.el_name(x.src as usize))).then_some(x.src as usize)
}

/// What a graph wires, read back from its nodes: each twin, the pickup it creates and the flag
/// that is set from the pickup.
pub fn wired(a: &Ainb) -> Vec<Member> {
    let mut out: Vec<Member> = Vec::new();
    for i in a.find_els(SET) {
        let Some(flag) = a.in_str(i, FLAG).filter(|f| f.starts_with(super::FLAG_HEAD)) else { continue };
        let Some(src) = source(a, i, DRIVE) else { continue };
        let Some(id) = a.prop_str(src, NAME) else { continue };
        if let Some(twin) = source(a, src, CREATE).and_then(|t| a.prop_str(t, NAME)) {
            out.push(Member { id: twin.to_string(), pick: id.to_string(), flag: flag.to_string() });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::romfs::Romfs;

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    #[test]
    fn module_names_follow_the_pattern_of_the_game() {
        let (m, g): (String, String) = names(0x5c7);
        assert_eq!(m, "Logic/Module/Gimmick_GoldTwin/Gimmick_GoldTwin_05c7.logic.module.ain");
        assert_eq!(g, "Logic/Gimmick_GoldTwin_05c7.logic.module.ainb");
    }

    #[test]
    fn each_twin_drives_the_setter_of_its_own_flag() {
        let Some(rf) = real() else { return };
        let was: Vec<u8> = rf.read(GRAPH).unwrap();
        let ms: Vec<Member> = (0..CHUNK).map(|i| Member { id: format!("Obj_Pot_A_01_Gold_{i:04x}"), pick: format!("Obj_Rupee_Red_{i:04x}"), flag: format!("RandoBrk.{i:016x}") }).collect();
        let out: Vec<u8> = build(&was, &ms).unwrap();
        let (a, b): (Ainb, Ainb) = (Ainb::parse(&was).unwrap(), Ainb::parse(&out).unwrap());
        assert_eq!(b.els.len(), a.els.len() + 3 * ms.len());
        assert_eq!(wired(&b), ms);
        assert!(wired(&a).is_empty());
        for i in a.els.len()..b.els.len() {
            assert_eq!(b.role(i), QUERY);
        }
        // A pickup exists only once its twin is dead, and a twin always.
        for m in &ms {
            let at = |id: &str| (0..b.els.len()).find(|&i| b.prop_str(i, NAME) == Some(id)).unwrap();
            assert_eq!(source(&b, at(&m.id), CREATE), None);
            assert_eq!(source(&b, at(&m.pick), CREATE), Some(at(&m.id)));
        }
        assert!(build(&out, &ms[..1]).is_err(), "a twin may be wired once");
        // The game wires its own setters the same way: an idle index, a linked drive, a constant name.
        let game: Ainb = Ainb::parse(&rf.read("Logic/HidingHole_Level_Hole_03_Prefab_026b.logic.module.ainb").unwrap()).unwrap();
        let g: usize = game.find_els(SET)[0];
        assert_eq!(game.role(g), QUERY);
        assert_eq!(game.in_str(g, FLAG), Some("HidingHole_AFK_ON"));
    }
}
