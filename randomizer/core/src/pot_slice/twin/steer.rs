//! Twins of breakables that a logic group of the scene steers, such as the rocks of the Kokiri
//! Forest ring. The group gets its own copy of its graph, since the two ages share some graphs
//! and each location has its own flag. In the copy the twin is created, deleted and respawned on
//! the same conditions as the actor of the game, and whatever read that actor (a puzzle that
//! waits for every rock, a delay that brings a crate back) reads either of the two.

use super::logic::{self, Member, BOOL, CREATE, DEAD, NAME, STR};
use crate::ainb::build::{Spec, IDLE, QUERY};
use crate::ainb::{audit, Ainb};
use crate::error::{Error as E, Res};
use crate::gerudo_card::{give_queries, multi_node, qpos, queries, rewire, BOOL_IN, OR, TRUE_OUT};

/// The node classes a steered breakable uses, with their outputs in order.
pub const NODES: [(&str, &[&str]); 2] = [(logic::ACTOR, &[DEAD, "Logic_Alive"]), ("ActorLogicLiftableActor", &[DEAD, "Lifted", "Logic_Alive", "NoLifted"])];
pub const INPUTS: [&str; 3] = [CREATE, "Logic_Delete", "RespawnTrigger"];

/// A breakable of the graph, named by its id, and the twin that joins it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Steered {
    pub of: String,
    pub member: Member,
}

/// A graph copied for one logic group: the graph of the game, the file of the copy and its twins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub from: String,
    pub path: String,
    pub twins: Vec<Steered>,
}

/// The file of the graph a scene names as `module`.
pub fn file_of(module: &str) -> Option<String> {
    let n: &str = module.rsplit('/').next()?.strip_suffix(".ain")?;
    Some(format!("Logic/{n}.ainb"))
}

fn node_of(a: &Ainb, id: &str) -> Option<(usize, &'static [&'static str])> {
    let hits: Vec<usize> = (0..a.els.len()).filter(|&i| a.prop_str(i, NAME) == Some(id)).collect();
    let [i] = hits.as_slice() else { return None };
    NODES.iter().find(|n| n.0 == a.el_name(*i)).map(|n| (*i, n.1))
}

/// True when the breakable `id` is one plain node whose conditions a twin can share.
pub fn can(a: &Ainb, id: &str) -> bool {
    let Some((i, _)) = node_of(a, id) else { return false };
    (0..6).all(|k| a.input_ids(i, k).len() == if k == BOOL { INPUTS.len() } else { 0 })
        && INPUTS.iter().all(|n| a.find_in(i, BOOL, n).and_then(|g| a.input(BOOL, g)).is_some_and(|x| x.src >= -1))
}

fn multi(a: &Ainb, j: usize) -> Option<(usize, u16)> {
    let e: &[u8] = a.multi.get(8 * j..8 * j + 4)?;
    Some((u16::from_le_bytes([e[0], e[1]]) as usize, u16::from_le_bytes([e[2], e[3]])))
}

/// The entries of the multi input `g`, as a range of the multi table.
fn entries(a: &Ainb, g: usize) -> std::ops::Range<usize> {
    match a.input(BOOL, g) {
        Some(x) if x.src <= -100 => {
            let s: usize = (-100 - i32::from(x.src)) as usize;
            s..s + x.plug.max(0) as usize
        }
        _ => 0..0,
    }
}

/// Every input that reads the node `of`: the reader, its input and the outputs it reads.
pub fn readers(a: &Ainb, of: usize) -> Vec<(usize, usize, Vec<u16>)> {
    let mut out: Vec<(usize, usize, Vec<u16>)> = Vec::new();
    for i in 0..a.els.len() {
        for g in a.input_ids(i, BOOL) {
            let Some(x) = a.input(BOOL, g) else { continue };
            let outs: Vec<u16> = if x.src >= 0 {
                if x.src as usize == of { vec![x.plug as u16] } else { Vec::new() }
            } else {
                entries(a, g).filter_map(|j| multi(a, j)).filter(|e| e.0 == of).map(|e| e.1).collect()
            };
            if !outs.is_empty() {
                out.push((i, g, outs));
            }
        }
    }
    out
}

fn join(a: &mut Ainb, s: &Steered) -> Res<()> {
    let bad = |what: &str| E::Msg(format!("gold twins: the graph node {} {what}, the game files differ", s.of));
    if !can(a, &s.of) {
        return Err(bad("cannot be shared"));
    }
    let (of, outs) = node_of(a, &s.of).ok_or_else(|| bad("is missing"))?;
    for id in [&s.member.id, &s.member.pick] {
        logic::unused(a, id)?;
    }
    let reads: Vec<(usize, usize, Vec<u16>)> = readers(a, of);
    let class: &'static str = NODES.iter().find(|n| n.0 == a.el_name(of)).map(|n| n.0).ok_or_else(|| bad("has another class"))?;
    let seed: String = format!("{} {}", super::SEED, s.member.id);
    let name: Vec<u8> = a.pool.add(&s.member.id).to_le_bytes().to_vec();
    let mut n: Spec = Spec::node(class, &seed).prop(STR, NAME, name);
    for input in INPUTS {
        let x = a.find_in(of, BOOL, input).and_then(|g| a.input(BOOL, g)).ok_or_else(|| bad("lacks an input"))?;
        n = if x.src >= 0 {
            n.linked(BOOL, input, x.src as usize, x.plug)
        } else if x.flags == IDLE {
            n.idle(BOOL, input, x.val.clone())
        } else {
            n.constant(BOOL, input, x.val.clone())
        };
    }
    for (o, out) in outs.iter().enumerate() {
        let read: bool = *out == DEAD || reads.iter().any(|r| r.2.contains(&(o as u16)));
        n = if read { n.out(BOOL, out) } else { n.spare(BOOL, out) };
    }
    n.role = QUERY;
    let twin: usize = a.add_node(&n)?;
    // Everything but the name: a linked input also keeps the value it falls back on.
    for input in INPUTS {
        let (from, to) = a.find_in(of, BOOL, input).zip(a.find_in(twin, BOOL, input)).ok_or_else(|| bad("lacks an input"))?;
        let x: Vec<u8> = a.ins[BOOL][from * BOOL_IN + 4..(from + 1) * BOOL_IN].to_vec();
        a.ins[BOOL][to * BOOL_IN + 4..(to + 1) * BOOL_IN].copy_from_slice(&x);
    }
    let mut either: Vec<(u16, usize)> = Vec::new();
    for (i, g, used) in &reads {
        for o in used {
            if !either.iter().any(|e| e.0 == *o) {
                let x: usize = multi_node(a, OR, &format!("{seed} either {o}"), &[(of, *o), (twin, *o)])?;
                either.push((*o, x));
            }
        }
        let gate = |o: u16| either.iter().find(|e| e.0 == o).map(|e| e.1).ok_or_else(|| bad("lost a reader"));
        let x = a.input(BOOL, *g).ok_or_else(|| bad("lost an input"))?;
        if x.src >= 0 {
            rewire(a, *i, *g, x.src, x.name, gate(x.plug as u16)?, TRUE_OUT)?;
            continue;
        }
        let mut first: Option<usize> = None;
        let mut want: Vec<u16> = queries(a, *i);
        for j in entries(a, *g) {
            let Some((el, o)) = multi(a, j).filter(|e| e.0 == of) else { continue };
            debug_assert_eq!(el, of);
            let to: usize = gate(o)?;
            let e: u16 = u16::try_from(to).map_err(|_| E::Format("gold twins: the graph is too long"))?;
            a.multi[8 * j..8 * j + 2].copy_from_slice(&e.to_le_bytes());
            a.multi[8 * j + 2..8 * j + 4].copy_from_slice(&TRUE_OUT.to_le_bytes());
            first.get_or_insert(to);
            let q: u16 = qpos(a, to)?;
            if !want.contains(&q) {
                want.push(q);
            }
        }
        let to: usize = first.ok_or_else(|| bad("lost a reader"))?;
        let p = &mut a.params[*i];
        let (n0, s0): (usize, usize) = (p.pl[0][0] as usize, p.pl[0][1] as usize);
        for k in s0..s0 + n0 {
            if p.plugs[k].a as usize == of && p.plugs[k].b == x.name {
                p.plugs[k].a = to as u32;
            }
        }
        give_queries(a, *i, &want)?;
    }
    logic::reveal(a, twin, &s.member)
}

pub fn build(graph: &[u8], twins: &[Steered]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(graph)?;
    for s in twins {
        join(&mut a, s)?;
    }
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("gold twins: the copied graph no longer checks out: {}", bad.join(", "))));
    }
    let out: Vec<u8> = a.write()?;
    if Ainb::parse(&out)?.write()? != out {
        return Err(E::Format("gold twins: the copied graph does not read back"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gerudo_card::MULTI;
    use crate::romfs::Romfs;

    const RING: &str = crate::pot_slice::kf_ring::MODULE;

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn at(a: &Ainb, id: &str) -> usize {
        (0..a.els.len()).find(|&i| a.prop_str(i, NAME) == Some(id)).unwrap()
    }

    /// Every (source, output) an input reads.
    fn sources(a: &Ainb, g: usize) -> Vec<(usize, u16)> {
        let x = a.input(BOOL, g).unwrap();
        if x.src >= 0 { vec![(x.src as usize, x.plug as u16)] } else { entries(a, g).map(|j| multi(a, j).unwrap()).collect() }
    }

    #[test]
    fn graph_files_follow_the_module_names() {
        assert_eq!(file_of("Logic/Module/A/A_1234.logic.module.ain").as_deref(), Some("Logic/A_1234.logic.module.ainb"));
        assert_eq!(file_of("Logic/Module/A/A_1234"), None);
    }

    #[test]
    fn each_ring_rock_shares_its_conditions_and_its_readers_with_its_twin() {
        let Some(rf) = real() else { return };
        let raw: Vec<u8> = rf.read(RING).unwrap();
        for was in [raw.clone(), crate::pot_slice::kf_ring::patch_bytes(&raw).unwrap()] {
            let a: Ainb = Ainb::parse(&was).unwrap();
            let rocks: Vec<String> = (0..a.els.len()).filter_map(|i| a.prop_str(i, NAME)).filter(|n| n.starts_with("Obj_LiftRock_A_01_")).map(|n| n.to_string()).collect();
            assert!(rocks.len() >= 12, "{rocks:?}");
            let ts: Vec<Steered> = rocks
                .iter()
                .enumerate()
                .map(|(i, r)| Steered { of: r.clone(), member: Member { id: format!("Obj_LiftRock_A_01_Gold_{i:04x}"), pick: format!("Obj_Rupee_Red_{i:04x}"), flag: format!("RandoBrk.{i:016x}") } })
                .collect();
            let b: Ainb = Ainb::parse(&build(&was, &ts).unwrap()).unwrap();
            assert_eq!(logic::wired(&b), ts.iter().map(|t| t.member.clone()).collect::<Vec<_>>());
            let mut shared: usize = 0;
            for t in &ts {
                let (old, new): (usize, usize) = (at(&b, &t.of), at(&b, &t.member.id));
                assert_eq!(old, at(&a, &t.of));
                assert_eq!(b.el_name(new), a.el_name(old));
                for n in INPUTS {
                    let (x, z) = (b.input(BOOL, b.find_in(old, BOOL, n).unwrap()).unwrap(), b.input(BOOL, b.find_in(new, BOOL, n).unwrap()).unwrap());
                    assert_eq!((x.src, x.plug, x.flags, x.val), (z.src, z.plug, z.flags, z.val), "{} {n}", t.of);
                }
                // What read the rock before reads an OR of the rock and its twin now.
                for (i, g, outs) in readers(&a, old) {
                    let (was, now): (Vec<(usize, u16)>, Vec<(usize, u16)>) = (sources(&a, g), sources(&b, g));
                    assert_eq!(was.len(), now.len());
                    for (w, n) in was.iter().zip(&now).filter(|(w, _)| w.0 == old) {
                        assert!(outs.contains(&w.1));
                        assert_eq!((b.el_name(n.0), n.1), (OR, TRUE_OUT as u16));
                        assert_eq!(sources(&b, b.find_in(n.0, BOOL, MULTI).unwrap()), vec![(old, w.1), (new, w.1)]);
                        assert!(queries(&b, i).contains(&qpos(&b, n.0).unwrap()));
                        shared += 1;
                    }
                    let p = &b.params[i];
                    assert!(p.group(0).iter().all(|x| x.a as usize != old), "{} is still plugged into element {i}", t.of);
                }
            }
            assert!(shared >= 24, "{shared}");
            assert!(build(&b.write().unwrap(), &ts[..1]).is_err(), "a twin may join once");
        }
    }

    #[test]
    fn a_node_that_is_missing_is_not_shared() {
        let Some(rf) = real() else { return };
        let a: Ainb = Ainb::parse(&rf.read(RING).unwrap()).unwrap();
        assert!(!can(&a, "Obj_LiftRock_A_01_nope"));
    }
}
