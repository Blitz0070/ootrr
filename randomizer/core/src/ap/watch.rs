use crate::ainb::build::Spec;
use crate::ainb::graft::{root, set_root, SIMULTANEOUS};
use crate::ainb::Ainb;
use crate::error::{Error, Res};

use super::mailbox::{DISPATCH, PENDING};

pub const MAIN: &str = "Sequence/MainUpdate.module.ainb";
pub const SELECTOR: u16 = 7;
const S32: usize = 0;
const BOOL: usize = 1;
const STR: usize = 3;
const PLAYING: &str = "SeqQueryIsPlayingMainEvent";
const RIDING: &str = "SeqQueryGetIsPlayerRiding";
const TIMER: &str = "SeqQueryIsNeedOpenTimer";
const EITHER: &str = "SeqQueryLogicalDisjunction";
const BOTH: &str = "SeqQueryLogicalConjunction";
const NOT: &str = "SeqQueryInvertBool";

fn s32(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn b(v: bool) -> Vec<u8> {
    (v as u32).to_le_bytes().to_vec()
}

fn text(a: &mut Ainb, s: &str) -> Vec<u8> {
    a.pool.add(s).to_le_bytes().to_vec()
}

fn simultaneous<'a>(seed: &'a str) -> Spec<'a> {
    Spec::composite(SIMULTANEOUS, seed).prop(S32, "EndPolicy", s32(0)).prop(S32, "ResultPolicy", s32(0))
}

/// True while an item get should wait: a main event is asked for or plays, Link rides, or a
/// minigame timer runs. The game asks the timer query itself after a load, to show the timer
/// again. An event asked for at such a time is dropped, or breaks what is going on.
fn blocked(a: &mut Ainb, key: &str) -> Res<usize> {
    let seed = |n: &str| format!("ootrr-ap#{key}#{n}");
    let (s1, s2, s3, s4, s5) = (seed("event"), seed("riding"), seed("timer"), seed("either"), seed("blocked"));
    let ev: usize = a.add_node(
        &Spec::query(PLAYING, &s1)
            .constant(BOOL, "IsIncludePrepare", b(true))
            .constant(BOOL, "IsIncludeRequest", b(true))
            .spare(S32, "EventType")
            .out(BOOL, "IsPlayingMainEvent"),
    )?;
    let ride: usize = a.add_node(&Spec::query(RIDING, &s2).out(BOOL, "Bool"))?;
    let timer: usize = a.add_node(&Spec::query(TIMER, &s3).spare(S32, "TimerChallengeType").out(BOOL, "IsNeedOpen"))?;
    let either: usize = a.add_node(&Spec::query(EITHER, &s4).linked(BOOL, "ValueA", ev, 0).linked(BOOL, "ValueB", ride, 0).out(BOOL, "Result"))?;
    a.add_node(&Spec::query(EITHER, &s5).linked(BOOL, "ValueA", either, 0).linked(BOOL, "ValueB", timer, 0).out(BOOL, "Result"))
}

fn watcher(a: &mut Ainb, recv: &str, event: &str, key: &str) -> Res<usize> {
    let seed = |n: &str| format!("ootrr-ap#{key}#{n}");
    let (s1, s2, s3, s4, s5, s6) = (seed("query"), seed("request"), seed("clear"), seed("idle"), seed("both"), seed("select"));
    let name: Vec<u8> = text(a, recv);
    let q: usize = a.add_node(
        &Spec::query("SeqQueryGetNonStructGameDataBool", &s1)
            .idle(S32, "GameDataIndex", s32(-1))
            .constant(BOOL, "IsDirect", b(true))
            .constant(STR, "GameDataFullName", name.clone())
            .out(BOOL, "Value"),
    )?;
    // The flag stays set until the game can take the event, so nothing is lost while it waits.
    let (s7, s8) = (seed("free"), seed("go"));
    let busy: usize = blocked(a, key)?;
    let free: usize = a.add_node(&Spec::query(NOT, &s7).linked(BOOL, "Bool", busy, 0).out(BOOL, "Bool"))?;
    let go: usize = a.add_node(&Spec::query(BOTH, &s8).linked(BOOL, "ValueA", q, 0).linked(BOOL, "ValueB", free, 0).out(BOOL, "Result"))?;
    let ev: Vec<u8> = text(a, event);
    let req: usize = a.add_node(
        &Spec::node("SeqOneShotRequestEvent", &s2)
            .prop(BOOL, "ExecuteEveryFrame", b(false))
            .idle(BOOL, "IsBancParamValue", b(false))
            .constant(STR, "EventName", ev),
    )?;
    let clear: usize = a.add_node(
        &Spec::node("SeqOneShotSetNonStructGameDataBool", &s3)
            .prop(BOOL, "ExecuteEveryFrame", b(false))
            .idle(S32, "GameDataIndex", s32(-1))
            .constant(BOOL, "Value", b(false))
            .constant(STR, "GameDataFullName", name),
    )?;
    let idle: usize = a.add_node(&Spec::node("SeqExecuteGenericDummyAction", &s4))?;
    let both: usize = a.add_node(&simultaneous(&s5).kid(req, "").kid(clear, ""))?;
    let mut sel: Spec = Spec::composite(SELECTOR, &s6)
        .prop(S32, "CalculateTiming", s32(0))
        .prop(BOOL, "ChildFrameSync", b(false))
        .prop(BOOL, "InputValue", b(false))
        .prop(BOOL, "IsNoSelectWhenChildBusy", b(false))
        .linked(BOOL, "Input", go, 0)
        .kid(both, "True")
        .kid(idle, "False");
    sel.link_extra = 8;
    a.add_node(&sel)
}

pub fn add_dispatch(a: &mut Ainb) -> Res<usize> {
    let old: usize = root(a).ok_or(Error::Format("watchers: MainUpdate has no root"))?;
    let w: usize = watcher(a, PENDING, DISPATCH, "dispatch")?;
    let top: Spec = simultaneous("ootrr-ap#root").kid(old, "").kid(w, "");
    let new: usize = a.add_node(&top)?;
    set_root(a, new)?;
    Ok(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::audit;
    use crate::romfs::Romfs;

    #[test]
    fn the_real_main_update_keeps_its_old_root_under_a_new_one_and_reads_back() {
        let p = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let rf: Romfs = Romfs::open(&p).unwrap();
        let raw: Vec<u8> = rf.read(MAIN).unwrap();
        let before: Ainb = Ainb::parse(&raw).unwrap();
        let mut a: Ainb = before.clone();
        assert_eq!(add_dispatch(&mut a).unwrap(), 1);
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        let out: Vec<u8> = a.write().unwrap();
        let back: Ainb = Ainb::parse(&out).unwrap();
        assert!(audit(&back).is_empty());
        assert_eq!(back.els.len(), before.els.len() + 6 + 7 + 1);
        let top: usize = root(&back).unwrap();
        assert_eq!(top, back.els.len() - 1);
        assert_eq!(back.parent_of(0).unwrap().0, top);
        let shown: String = crate::ainb::show::show(&back);
        assert!(shown.contains(&format!("in str GameDataFullName = \"{PENDING}\"")));
        assert!(shown.contains(&format!("in str EventName = \"{DISPATCH}\"")));
        assert_eq!(shown.matches("SeqOneShotRequestEvent").count(), before_requests(&before) + 1);
    }

    /// The element that bool input `name` of `i` reads.
    fn read(a: &Ainb, i: usize, name: &str) -> usize {
        a.input(BOOL, a.find_in(i, BOOL, name).unwrap()).unwrap().src as usize
    }

    /// Works the graph out for one moment: the flag, then the three things that block.
    fn value(a: &Ainb, i: usize, m: [bool; 4]) -> bool {
        let v = |n: &str| value(a, read(a, i, n), m);
        match a.el_name(i) {
            "SeqQueryGetNonStructGameDataBool" => m[0],
            PLAYING => m[1],
            RIDING => m[2],
            TIMER => m[3],
            NOT => !v("Bool"),
            EITHER => v("ValueA") || v("ValueB"),
            BOTH => v("ValueA") && v("ValueB"),
            x => panic!("unexpected {x}"),
        }
    }

    #[test]
    fn the_event_waits_for_every_unsafe_moment_and_the_flag_waits_with_it() {
        let p = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let mut a: Ainb = Ainb::parse(&Romfs::open(&p).unwrap().read(MAIN).unwrap()).unwrap();
        add_dispatch(&mut a).unwrap();
        let a: Ainb = Ainb::parse(&a.write().unwrap()).unwrap();
        let sel: usize = (0..a.els.len()).rev().find(|i| a.el_type(*i) == SELECTOR).unwrap();
        let go: usize = read(&a, sel, "Input");
        for n in 0..16u8 {
            let m: [bool; 4] = [n & 1 != 0, n & 2 != 0, n & 4 != 0, n & 8 != 0];
            assert_eq!(value(&a, go, m), m == [true, false, false, false], "{m:?}");
        }
        // The flag is cleared by the same branch that asks for the event, so it waits too.
        let yes: usize = a.params[sel].group(2).iter().find(|p| a.s(p.b) == "True").unwrap().a as usize;
        let kids: Vec<&str> = a.params[yes].group(2).iter().map(|p| a.el_name(p.a as usize)).collect();
        assert_eq!(kids, ["SeqOneShotRequestEvent", "SeqOneShotSetNonStructGameDataBool"]);
    }

    /// The property, input and output lines of every `name` in a shown graph, without links.
    fn shapes(shown: &str, name: &str) -> Vec<Vec<String>> {
        let lines: Vec<&str> = shown.lines().collect();
        let part = |l: &&&str| ["prop ", "in ", "out "].iter().any(|k| l.trim_start().starts_with(k));
        lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.starts_with("element") && l.trim_end().ends_with(&format!(" {name}")))
            .map(|(i, _)| lines[i + 1..].iter().take_while(part).map(|l| l.split(" from ").next().unwrap_or(l).split(" flags ").next().unwrap_or(l).trim().to_string()).collect())
            .collect()
    }

    /// Each added query has the properties, inputs and outputs of one of the game's own.
    #[test]
    fn the_added_queries_have_the_parts_of_the_games_own() {
        let p = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let rf: Romfs = Romfs::open(&p).unwrap();
        let mut a: Ainb = Ainb::parse(&rf.read(MAIN).unwrap()).unwrap();
        add_dispatch(&mut a).unwrap();
        let ours: String = crate::ainb::show::show(&Ainb::parse(&a.write().unwrap()).unwrap());
        for (name, file) in [(PLAYING, "Event"), (RIDING, "BeforeChangeBanc"), (TIMER, "AfterLoadSaveData"), (EITHER, "CloseHUD"), (BOTH, "OpenCloseUnuseUIForEvent"), (NOT, "CloseHUD")] {
            let theirs: String = crate::ainb::show::show(&Ainb::parse(&rf.read(&format!("Sequence/{file}.module.ainb")).unwrap()).unwrap());
            let (want, have) = (shapes(&theirs, name), shapes(&ours, name));
            assert!(!have.is_empty() && !want.is_empty(), "{name}");
            for h in have {
                assert!(h.len() >= 2 && want.contains(&h), "{name}: {h:?} is in none of {want:?}");
            }
        }
    }

    fn before_requests(a: &Ainb) -> usize {
        crate::ainb::show::show(a).matches("SeqOneShotRequestEvent").count()
    }
}
