use std::path::Path as P;

use crate::ainb::{audit, Ainb, Input};
use crate::boss_souls::{flags, Boss, Gate, Mode};
use crate::byml::Byml;
use crate::dungeon_grant::merge;
use crate::error::{Error as E, Res};
use crate::gerudo_card::{bool_node, multi_node, rewire, AND, BOOL, FALSE_OUT, OR, TRUE_OUT};
use crate::romfs::Romfs;
use crate::staging::{edit_staged, Out};

pub const SEED: &str = "ootrr boss soul";

pub fn call_of(a: &Ainb, b: &Boss) -> Res<usize> {
    match a.find_els(b.call).as_slice() {
        [i] => Ok(*i),
        v => Err(E::Msg(format!("boss souls: the room of {} calls its boss module {} times and not once, the game files differ", b.name, v.len()))),
    }
}

pub fn source(a: &Ainb, i: usize, input: &str, b: &Boss) -> Res<(usize, Input)> {
    let g: usize = a.find_in(i, BOOL, input).ok_or_else(|| E::Msg(format!("boss souls: the boss module of {} has no input {input}, the game files differ", b.name)))?;
    let x: Input = a.input(BOOL, g).ok_or(E::Format("boss souls: input out of range"))?;
    if x.src < 0 {
        return Err(E::Msg(format!("boss souls: {input} of {} is not linked to a node, the game files differ", b.name)));
    }
    Ok((g, x))
}

pub fn gate(a: &mut Ainb, b: &Boss) -> Res<usize> {
    let i: usize = call_of(a, b)?;
    for (input, _) in b.gates {
        source(a, i, input, b)?;
    }
    let soul: usize = bool_node(a, b.flag, &format!("{SEED} {} read", b.tag))?;
    let lacks: usize = multi_node(a, OR, &format!("{SEED} {} lacks", b.tag), &[(soul, 0)])?;
    for (n, (input, kind)) in b.gates.iter().enumerate() {
        let (g, x): (usize, Input) = source(a, i, input, b)?;
        let from: u16 = u16::try_from(x.plug).map_err(|_| E::Format("boss souls: bad output index"))?;
        let seed: String = format!("{SEED} {} gate {n}", b.tag);
        let gate: usize = match kind {
            Gate::Need => multi_node(a, AND, &seed, &[(x.src as usize, from), (soul, 0)])?,
            Gate::Lacks => multi_node(a, OR, &seed, &[(x.src as usize, from), (lacks, FALSE_OUT)])?,
        };
        let name: u32 = a.pool.add(input);
        rewire(a, i, g, x.src, name, gate, TRUE_OUT)?;
    }
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("boss souls: the room graph of {} no longer checks out: {}", b.name, bad.join(", "))));
    }
    Ok(b.gates.len())
}

pub fn patch(raw: &[u8], b: &Boss) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    gate(&mut a, b)?;
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || !audit(&back).is_empty() {
        return Err(E::Msg(format!("boss souls: the patched room graph of {} does not read back", b.name)));
    }
    Ok(out)
}

pub fn add_flags(raw: &[u8], m: Mode) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    crate::ap::saved::add_bools(&mut y, &flags(m))?;
    y.write()
}

pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, work: &P, m: Mode) -> Res<()> {
    merge(rf, more, crate::chest_slot::LIST, |raw: &[u8]| add_flags(raw, m))?;
    for b in m.bosses() {
        edit_staged(rf, more, work, b.module, false, |raw: &[u8]| patch(raw, b))?;
    }
    // The Jabu-Jabu boss door gate is Barinade's, so Ganondorf's soul alone leaves it.
    if m.dungeons() {
        crate::boss_souls::door::stage(rf, more, work)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap as BM;
    use std::path::PathBuf as PB;

    use super::*;
    use crate::boss_souls::BOSSES;
    use crate::byml::Node;

    fn root() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    fn reads(a: &Ainb, el: usize, flag: &str) -> bool {
        a.el_name(el) == crate::gerudo_card::GET_BOOL && a.in_str(el, "GameDataNameBool") == Some(flag)
    }

    fn srcs(a: &Ainb, el: usize) -> Vec<(usize, i16)> {
        let x: Input = a.input(BOOL, a.find_in(el, BOOL, crate::gerudo_card::MULTI).unwrap()).unwrap();
        let start: usize = (-100 - x.src as i64) as usize;
        (start..start + x.plug as usize).map(|k| (u16::from_le_bytes([a.multi[8 * k], a.multi[8 * k + 1]]) as usize, i16::from_le_bytes([a.multi[8 * k + 2], a.multi[8 * k + 3]]))).collect()
    }

    #[test]
    fn each_boss_room_creates_its_boss_and_trap_only_with_the_soul_and_nothing_else_changes() {
        let Some(r) = root() else { return };
        let rf: Romfs = Romfs::open(&r).unwrap();
        for b in &BOSSES {
            let raw: Vec<u8> = rf.read(b.module).unwrap();
            let old: Ainb = Ainb::parse(&raw).unwrap();
            let new: Ainb = Ainb::parse(&patch(&raw, b).unwrap()).unwrap();
            assert!(audit(&new).is_empty(), "{}", b.name);
            assert_eq!(new.els.len(), old.els.len() + 2 + b.gates.len(), "{}", b.name);
            let i: usize = call_of(&new, b).unwrap();
            assert_eq!(i, call_of(&old, b).unwrap());
            let soul: Vec<usize> = (0..new.els.len()).filter(|&e| reads(&new, e, b.flag)).collect();
            assert_eq!(soul.len(), 1, "{}", b.name);
            for (input, kind) in b.gates {
                let (_, was): (usize, Input) = source(&old, i, input, b).unwrap();
                let (_, now): (usize, Input) = source(&new, i, input, b).unwrap();
                let g: usize = now.src as usize;
                assert_eq!(now.plug, TRUE_OUT, "{} {input}", b.name);
                let want: &str = if *kind == Gate::Need { AND } else { OR };
                assert_eq!(new.el_name(g), want, "{} {input}", b.name);
                let s: Vec<(usize, i16)> = srcs(&new, g);
                assert_eq!(s[0], (was.src as usize, was.plug), "{} {input} keeps the game's own condition", b.name);
                match kind {
                    Gate::Need => assert_eq!(s[1], (soul[0], 0), "{} {input}", b.name),
                    Gate::Lacks => {
                        assert_eq!(s[1].1, FALSE_OUT as i16, "{} {input}", b.name);
                        assert_eq!(new.el_name(s[1].0), OR);
                        assert_eq!(srcs(&new, s[1].0), vec![(soul[0], 0)]);
                    }
                }
            }
            let gated: Vec<&str> = b.gates.iter().map(|g| g.0).collect();
            for e in 0..old.els.len() {
                for k in 0..6 {
                    for gi in old.input_ids(e, k) {
                        let (x, y): (Input, Input) = (old.input(k, gi).unwrap(), new.input(k, gi).unwrap());
                        if e == i && k == BOOL && gated.contains(&old.s(x.name)) {
                            continue;
                        }
                        assert_eq!((x.src, x.plug, x.flags, &x.val), (y.src, y.plug, y.flags, &y.val), "{} element {e} input {}", b.name, old.s(x.name));
                    }
                }
            }
        }
    }

    #[test]
    fn each_room_graph_is_used_by_one_map_group_only() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut seen: BM<String, Vec<String>> = BM::new();
        for f in crate::placement::banc_files(&rf).unwrap() {
            let y: Byml = Byml::parse(&rf.read_zs(&f).unwrap()).unwrap();
            let none: Vec<Node> = Vec::new();
            for g in y.root.get("AiGroups").and_then(|g| g.as_arr()).unwrap_or(&none) {
                let m: &str = g.get("Logic").and_then(|v| v.as_str()).unwrap_or("");
                if m.is_empty() {
                    continue;
                }
                if let Ok(l) = crate::difficulty::minibosses::logic_file(m) {
                    seen.entry(l).or_default().push(f.clone());
                }
            }
        }
        for b in &BOSSES {
            let at: &Vec<String> = seen.get(b.module).unwrap_or_else(|| panic!("{} is used by no map", b.module));
            assert_eq!(at.len(), 1, "{} {at:?}", b.module);
            assert!(!at[0].contains("DreamWorld"), "{}", b.module);
        }
    }

    fn steps(rf: &mut Romfs) -> BM<String, (Vec<String>, usize)> {
        let y: Byml = Byml::parse(&rf.read_zs("RSDB/Challenge.Product.111.rstbl.byml.zs").unwrap()).unwrap();
        let mut out: BM<String, (Vec<String>, usize)> = BM::new();
        for row in y.root.as_arr().unwrap() {
            let id: &str = row.get("__RowId").and_then(|v| v.as_str()).unwrap_or("");
            let none: Vec<Node> = Vec::new();
            let st: &[Node] = row.get("Steps").and_then(|v| v.as_arr()).unwrap_or(&none);
            let names: Vec<String> = st.iter().map(|s| s.get("Name").and_then(|v| v.as_str()).unwrap_or("").to_string()).collect();
            let boss: Option<usize> = st.iter().position(|s| s.get("IsBossBattle") == Some(&Node::Bool(true)));
            if let Some(k) = boss {
                out.insert(id.to_string(), (names, k));
            }
        }
        out
    }

    #[test]
    fn no_boss_room_sensor_moves_its_quest_past_the_boss_step() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let quests: BM<String, (Vec<String>, usize)> = steps(&mut rf);
        let mut seen: BM<&str, Vec<String>> = BM::new();
        for b in &BOSSES {
            let a: Ainb = Ainb::parse(&rf.read(b.module).unwrap()).unwrap();
            for e in 0..a.els.len() {
                if !a.el_name(e).starts_with("TriggerChallengeSetStep") {
                    continue;
                }
                let q: &str = a.in_str(e, "ChallengeName").unwrap();
                let step: &str = a.in_str(e, "StepName").unwrap();
                let (names, boss): &(Vec<String>, usize) = quests.get(q).unwrap_or_else(|| panic!("{} {q} has no boss step", b.name));
                let at: usize = names.iter().position(|n| n == step).unwrap();
                println!("{}: entering sets {q} step {step} ({at}), boss step {} ({boss})", b.name, names[*boss]);
                assert!(at <= *boss, "{} sets {step}, after the boss step", b.name);
                seen.entry(b.tag).or_default().push(step.to_string());
            }
            let m: Ainb = Ainb::parse(&rf.read(&format!("Logic/{}.ainb", b.call)).unwrap()).unwrap();
            assert!((0..m.els.len()).all(|e| !m.el_name(e).contains("Challenge")), "the boss module of {} reads its quest", b.name);
        }
        assert_eq!(seen.get("Volvagia"), Some(&vec!["DefeatBoss".to_string()]));
        assert_eq!(seen.get("Morpha"), Some(&vec!["Step07_1_Safety".to_string()]));
        let sensed = |a: &Ainb, e: usize| -> Option<String> {
            let x: Input = a.input(crate::ainb::build::PTR, a.find_in(e, crate::ainb::build::PTR, "SensorHitInfoMulti")?)?;
            a.prop_str(x.src as usize, "InstanceName").map(|n| n.to_string())
        };
        let fire: &Boss = crate::boss_souls::of_tag("Volvagia").unwrap();
        let a: Ainb = Ainb::parse(&rf.read(fire.module).unwrap()).unwrap();
        let set: usize = (0..a.els.len()).find(|&e| a.el_name(e).starts_with("TriggerChallengeSetStep")).unwrap();
        let drive: Input = a.input(BOOL, a.find_in(set, BOOL, "IsDrive").unwrap()).unwrap();
        assert_eq!(a.el_name(drive.src as usize), AND);
        let from: Vec<(usize, i16)> = srcs(&a, drive.src as usize);
        let step: &(usize, i16) = from.iter().find(|s| a.el_name(s.0) == "HoldChallengeCurrentStepCheckOrder").unwrap();
        assert_eq!((a.in_str(step.0, "ChallengeStepName"), step.1), (Some("MeetBoss"), 2), "Volvagia: only while the step is MeetBoss");
        let hit: &(usize, i16) = from.iter().find(|s| a.el_name(s.0) == "HoldActorObserverBySensorHitInfo").unwrap();
        assert_eq!(sensed(&a, hit.0).as_deref(), Some("Area_ad60"));
        let water: &Boss = crate::boss_souls::of_tag("Morpha").unwrap();
        let a: Ainb = Ainb::parse(&rf.read(water.module).unwrap()).unwrap();
        let i: usize = call_of(&a, water).unwrap();
        let set: usize = (0..a.els.len()).find(|&e| a.el_name(e).starts_with("TriggerChallengeSetStep")).unwrap();
        let drive: Input = a.input(BOOL, a.find_in(set, BOOL, "IsDrive").unwrap()).unwrap();
        let from: Vec<(usize, i16)> = srcs(&a, drive.src as usize);
        assert!(from.contains(&(i, 0)), "Morpha: the boss door's key lock opening drives the step");
        let step: &(usize, i16) = from.iter().find(|s| a.el_name(s.0) == "HoldChallengeCurrentStepCheckOrder").unwrap();
        assert_eq!((a.in_str(step.0, "ChallengeStepName"), step.1), (Some("Step07_2"), 1), "Morpha: only before Step07_2");
        assert!(from.iter().all(|s| a.el_name(s.0) != "HoldActorObserverBySensorHitInfo"), "Morpha: no area sensor drives the step");
        let env: Input = source(&a, i, "ChangeBossENV", water).unwrap().1;
        assert_eq!(a.el_name(env.src as usize), OR);
        let via: Vec<usize> = srcs(&a, env.src as usize).iter().flat_map(|s| srcs(&a, s.0)).map(|s| s.0).filter(|&e| a.el_name(e) == "HoldActorObserverBySensorHitInfo").collect();
        assert!(!via.is_empty() && via.iter().all(|&e| sensed(&a, e).as_deref() == Some("Area_c048")), "Morpha: Area_c048 only changes the boss lighting");
    }

    const DOORS: [(&str, &str, [f32; 3]); 8] = [
        ("Gohma", "InsideTheDekuTree", [2.04, 48.0, 67.63]),
        ("Dodongo", "DodongoCavern", [12.31, 92.4, -77.94]),
        ("Barinade", "InsideJabuJabuBelly", [41.93, 102.21, -94.74]),
        ("Phantom", "ForestTemple", [-0.04, 59.53, -42.86]),
        ("Volvagia", "FireTemple", [-41.0, 105.0, 0.0]),
        ("Morpha", "WaterTemple", [-4.5, 131.36, -73.18]),
        ("Bongo", "ShadowTemple", [-138.51, 41.99, 21.25]),
        ("Twinrova", "SpiritTemple", [0.0, 135.0, -121.32]),
    ];

    fn at(n: &Node) -> Option<[f32; 3]> {
        let v: Vec<f32> = n.get("Translate")?.as_arr()?.iter().filter_map(|x| match x {
            Node::F32(f) => Some(*f),
            Node::F64(f) => Some(*f as f32),
            _ => None,
        }).collect();
        (v.len() == 3).then(|| [v[0], v[1], v[2]])
    }

    fn near(a: [f32; 3], b: [f32; 3], r: f32) -> bool {
        (0..3).map(|k| (a[k] - b[k]) * (a[k] - b[k])).sum::<f32>() < r * r
    }

    #[test]
    fn no_boss_room_or_boss_door_turns_saving_off() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut entered: Vec<String> = Vec::new();
        for path in rf.list("Event/EventFlow").unwrap() {
            if !path.ends_with(".bfevfl.zs") {
                continue;
            }
            let b: crate::bfevfl::Bf = crate::bfevfl::Bf::parse(&rf.read_zs(&path).unwrap()).unwrap();
            for f in &b.flows {
                if f.actors.iter().any(|a| a.actions.iter().any(|x| x.contains("EnterGameSafetySection"))) {
                    entered.push(f.name.clone());
                }
            }
        }
        entered.sort();
        println!("flows that enter a game safety section: {entered:?}");
        assert_eq!(entered, vec!["Defeat_Ganon".to_string(), "SageOfSpirit_RescueCarpenter".to_string()]);
        for b in &BOSSES {
            for m in [b.module.to_string(), format!("Logic/{}.ainb", b.call)] {
                let a: Ainb = Ainb::parse(&rf.read(&m).unwrap()).unwrap();
                assert!((0..a.els.len()).all(|e| !a.el_name(e).contains("GameSafetySection")), "{m} enters or leaves a safety section");
            }
        }
        for (tag, map, door) in DOORS {
            let b: &Boss = crate::boss_souls::of_tag(tag).unwrap();
            let y: Byml = Byml::parse(&rf.read_zs(&format!("Banc/{map}/{map}_Static.bcett.byml.zs")).unwrap()).unwrap();
            let none: Vec<Node> = Vec::new();
            let acts: &[Node] = y.root.get("Actors").and_then(|v| v.as_arr()).unwrap_or(&none);
            let boss: [f32; 3] = acts.iter().find(|n| n.get("Gyaml").and_then(|g| g.as_str()).is_some_and(|g| g.starts_with("Enemy_DungeonBoss_") && !g.ends_with("Hand") && !g.contains("Koume") && !g.contains("Kotake"))).and_then(at).unwrap();
            let mut seen: usize = 0;
            for n in acts {
                let Some(p) = at(n) else { continue };
                if !near(p, door, 25.0) && !near(p, boss, 25.0) {
                    continue;
                }
                seen += 1;
                let off: bool = n.get("Dynamic").and_then(|d| d.get("IsDisableSaveAndWarp")) == Some(&Node::Bool(true));
                assert!(!off, "{}: {:?} near the boss door or the boss turns saving off", b.name, n.get("Gyaml"));
            }
            assert!(seen > 10, "{}: only {seen} actors near the room", b.name);
        }
    }

    #[test]
    fn the_flag_list_gains_a_saved_row_per_soul() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let raw: Vec<u8> = rf.read_zs(crate::chest_slot::LIST).unwrap();
        let count = |b: &[u8]| Byml::parse(b).unwrap().root.get("Data").unwrap().get("Bool").unwrap().as_arr().unwrap().len();
        for (m, n) in [(Mode::Dungeons, 8), (Mode::Ganon, 1), (Mode::All, 9)] {
            let out: Vec<u8> = add_flags(&raw, m).unwrap();
            assert_eq!(count(&out), count(&raw) + n);
            assert!(add_flags(&out, m).is_err(), "a second patch is refused");
        }
    }
}
