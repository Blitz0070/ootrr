use crate::slice::data::{Data, Item};

pub const LOCS: [&str; 10] = [
    "Kak Anju as Adult",
    "Kak Anju Trade Pocket Cucco",
    "LW Trade Cojiro",
    "Kak Granny Trade Odd Mushroom",
    "LW Trade Odd Potion",
    "GV Trade Poachers Saw",
    "DMT Trade Broken Sword",
    "ZD Trade Prescription",
    "LH Trade Eyeball Frog",
    "DMT Trade Eyedrops",
];

pub const ACTORS: [&str; 14] = [
    "Item_ClaimCheck",
    "Item_EyeDrop",
    "Item_EyeballFrog",
    "Item_Prescription",
    "Item_BrokenSword",
    "Item_PoacherSaw",
    "Item_OddPowder",
    "Item_OddMushroom",
    "Item_CojiroCucco",
    "Item_PocketCucco",
    "Item_PocketEgg",
    "Item_ZeldaLetter",
    "Item_AlarmCucco",
    "Item_WeirdEgg",
];

pub fn is(name: &str) -> bool {
    LOCS.contains(&name)
}

pub fn chain(actor: &str) -> bool {
    ACTORS.contains(&actor)
}

pub fn keeps(d: &Data, name: &str, i: &Item) -> bool {
    !i.actor.as_deref().is_some_and(chain) || d.vanilla_of(name) == Some(i.name.as_str())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap as HM;
    use std::path::PathBuf as PB;

    use super::*;
    use crate::bfevfl::Flow;
    use crate::flow_extra::data::Extra;
    use crate::flow_extra::sim::{beyond_always, edited, edited_many, granted, run, run_from, sim, Scene};
    use crate::flow_locations::{plan, Change, Choice, Data as FlowData, Loc, Opts};
    use crate::open_world::trade_shuffle::SETTING;
    use crate::flow_sim::run::{Fin, Sim};
    use crate::flow_sim::state::{State, V};
    use crate::romfs::Romfs;
    use crate::settings::{Settings, Value};
    use crate::slice::generate::{generate_data, GenOpts, Generated};

    const NEW: &str = "Item_Longshot";
    const STEP: &str = "Step_SubEvent_GetSwordBigGoron";

    struct Hand {
        loc: &'static str,
        flow: &'static str,
        entry: &'static str,
        step: &'static str,
        shown: Option<&'static str>,
        gives: &'static str,
    }

    const HANDS: [Hand; 10] = [
        Hand { loc: "Kak Anju as Adult", flow: "Npc_Hylia_049_Adult", entry: "SubEvent_GetSwordBigGoron_Start", step: "Ready", shown: None, gives: "Item_PocketEgg" },
        Hand { loc: "Kak Anju Trade Pocket Cucco", flow: "Npc_Hylia_049_Adult", entry: "SubEvent_GetSwordBigGoron_UntilStep03_ShowItemTalk", step: "Step02", shown: Some("Item_PocketCucco"), gives: "Item_CojiroCucco" },
        Hand { loc: "LW Trade Cojiro", flow: "Npc_Hylia_017_Adult", entry: "SubEvent_GetSwordBigGoron_Step03", step: "Step03", shown: Some("Item_CojiroCucco"), gives: "Item_OddMushroom" },
        Hand { loc: "Kak Granny Trade Odd Mushroom", flow: "Npc_Hylia_053_Adult", entry: "SubEvent_GetSwordBigGoron_Step04", step: "Step04", shown: Some("Item_OddMushroom"), gives: "Item_OddPowder" },
        Hand { loc: "LW Trade Odd Potion", flow: "Npc_Kokiri_Fado_Adult", entry: "SubEvent_GetSwordBigGoron_Step05", step: "Step05", shown: Some("Item_OddPowder"), gives: "Item_PoacherSaw" },
        Hand { loc: "GV Trade Poachers Saw", flow: "Npc_Hylia_012_Adult", entry: "SubEvent_GetSwordBigGoron_Step06", step: "Step06", shown: Some("Item_PoacherSaw"), gives: "Item_BrokenSword" },
        Hand { loc: "DMT Trade Broken Sword", flow: "Npc_Goron_Biggoron_Adult", entry: "SubEvent_GetSwordBigGoron_Step07", step: "Step07", shown: Some("Item_BrokenSword"), gives: "Item_Prescription" },
        Hand { loc: "ZD Trade Prescription", flow: "Npc_Zora_KingZora_adult", entry: "SubEvent_GetSwordBigGoron_Step08", step: "Step08", shown: Some("Item_Prescription"), gives: "Item_EyeballFrog" },
        Hand { loc: "LH Trade Eyeball Frog", flow: "Npc_Hylia_045_Adult", entry: "SubEvent_GetSwordBigGoron_Step09", step: "Step09", shown: Some("Item_EyeballFrog"), gives: "Item_EyeDrop" },
        Hand { loc: "DMT Trade Eyedrops", flow: "Dm_DeathMtTrail_0050", entry: "C08", step: "Step10", shown: Some("Item_EyeDrop"), gives: "Item_ClaimCheck" },
    ];

    fn root() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Event/EventFlow").is_dir() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    fn scene(h: &Hand) -> Scene {
        Scene {
            flow: h.flow.to_string(),
            entry: h.entry.to_string(),
            set: vec![(STEP.to_string(), h.step.to_string())],
            own: h.shown.map(|s| vec![(s.to_string(), 1)]).unwrap_or_default(),
        }
    }

    fn all(rf: &mut Romfs, item: &str) -> HM<String, Flow> {
        let cs: Vec<Choice> = LOCS.iter().map(|l| Choice { location: l.to_string(), item: item.to_string() }).collect();
        edited_many(rf, &cs).unwrap()
    }

    fn set(s: &mut Sim, st: &mut State, k: &str, v: &str) {
        let h: u32 = s.db.reg(k);
        let x: V = s.db.parse(h, v).unwrap();
        st.v.insert(h, x);
        s.settle(st);
    }

    #[test]
    fn a_trade_spot_replaces_its_chain_gifts_like_any_other_gift() {
        let d: FlowData = FlowData::load().unwrap();
        for h in &HANDS {
            let l: &Loc = d.by_name(h.loc).unwrap();
            // Any item, another adult trade item included, takes the place of every gift.
            for item in [NEW, "Item_ClaimCheck", "Item_PocketEgg"].into_iter().filter(|i| *i != h.gives) {
                let (ch, same, _): (Vec<Change>, usize, Vec<String>) = plan(&d, &[Choice { location: h.loc.to_string(), item: item.to_string() }], &Opts::default()).unwrap();
                assert_eq!((ch.len(), same), (l.edits.iter().map(|e| 1 + e.also.len()).sum::<usize>(), 0), "{} {item}", h.loc);
                assert!(ch.iter().all(|c| c.role == "grant" && c.old == h.gives && c.new == item), "{} {item}", h.loc);
            }
            let (back, _, _): (Vec<Change>, usize, Vec<String>) = plan(&d, &[Choice { location: h.loc.to_string(), item: h.gives.to_string() }], &Opts::default()).unwrap();
            assert!(back.is_empty(), "{}", h.loc);
        }
        let malon = |item: &str| [Choice { location: "HC Malon Egg".to_string(), item: item.to_string() }];
        assert!(plan(&d, &malon("Item_ZeldaLetter"), &Opts::default()).is_err(), "the child's trade items stay at home");
        assert!(plan(&d, &malon("Item_ZeldaLetter"), &Opts { untested: true, ..Opts::default() }).is_ok());
        assert!(plan(&d, &malon("Item_WeirdEgg"), &Opts::default()).unwrap().0.is_empty());
    }

    #[test]
    fn every_trade_location_is_gated_with_a_filler_and_no_edit_of_its_own() {
        let fl: FlowData = FlowData::load().unwrap();
        let d: Data = Data::load().unwrap();
        let x: Extra = Extra::load().unwrap();
        for h in &HANDS {
            let l: &Loc = fl.by_name(h.loc).unwrap();
            assert!(l.gated && !l.supported, "{}", h.loc);
            assert_eq!(l.item.as_deref(), Some(h.gives), "{}", h.loc);
            assert!(x.by_name(h.loc).is_none(), "{}", h.loc);
            assert_eq!(d.vanilla_of(h.loc), Some("Rupees (5)"), "{}", h.loc);
            assert!(d.flow_ok(h.loc), "{}", h.loc);
            assert!(!crate::flow_extra::bound(&d, "Rupees (5)"));
        }
        for a in ACTORS {
            assert!(d.items.iter().any(|i| i.actor.as_deref() == Some(a)), "{a}");
        }
    }

    #[test]
    fn trade_items_stay_at_their_own_vanilla_spot_only() {
        let d: Data = Data::load().unwrap();
        let egg: &Item = d.item("Weird Egg").unwrap();
        let pres: &Item = d.item("Prescription").unwrap();
        assert!(keeps(&d, "HC Malon Egg", egg));
        assert!(!keeps(&d, "HC Malon Egg", pres));
        assert!(!keeps(&d, "HC Zeldas Letter", egg));
        assert!(!keeps(&d, "Kak Anju as Adult", d.item("Pocket Egg").unwrap()));
        assert!(!keeps(&d, "Deku Tree Map Chest", egg));
        assert!(keeps(&d, "Deku Tree Map Chest", d.item("Progressive Hookshot").unwrap()));
        assert!(keeps(&d, "LW Trade Cojiro", d.item("Rupees (5)").unwrap()));
    }

    fn with(trade: bool) -> Settings {
        let mut s: Settings = Settings::default();
        s.set("shuffle_rewards", Value::s("supported")).unwrap();
        s.set(SETTING, Value::Bool(trade)).unwrap();
        s
    }

    #[test]
    fn toggle_off_places_nothing_at_the_trade_locations_and_the_plando_refuses_them() {
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &with(false), "trade off", &GenOpts::default()).unwrap();
        for l in LOCS {
            assert!(!g.seed_file.placements.contains_key(l), "{l}");
        }
        let o: GenOpts = GenOpts { plando: vec![crate::slice::plando::parse("HC Malon Egg=Prescription").unwrap()], ..GenOpts::default() };
        assert!(generate_data(&d, &with(false), "trade plando", &o).is_err());
        let o: GenOpts = GenOpts { plando: vec![crate::slice::plando::parse("LW Trade Cojiro=Hover Boots").unwrap()], ..GenOpts::default() };
        assert!(generate_data(&d, &with(false), "trade plando", &o).is_err());
    }

    #[test]
    fn the_chain_actor_placed_back_leaves_the_flows_untouched() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        for h in &HANDS {
            assert!(beyond_always(&edited(&mut rf, h.loc, h.gives).unwrap()).is_empty(), "{}", h.loc);
        }
    }

    #[test]
    fn each_hand_in_gives_only_the_shuffled_item() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut a: Sim = sim(&r, HM::new()).unwrap();
        let mut b: Sim = sim(&r, all(&mut rf, NEW)).unwrap();
        for h in &HANDS {
            let va: Vec<Fin> = run(&mut a, &scene(h)).unwrap();
            let vb: Vec<Fin> = run(&mut b, &scene(h)).unwrap();
            assert!(va.iter().any(|f| granted(f, h.gives) == 1), "{} vanilla", h.loc);
            assert!(vb.iter().any(|f| granted(f, NEW) == 1), "{}", h.loc);
            assert!(vb.iter().all(|f| granted(f, NEW) <= 1 && granted(f, h.gives) <= 0), "{}", h.loc);
            if let Some(s) = h.shown {
                assert!(vb.iter().filter(|f| granted(f, NEW) == 1).all(|f| granted(f, s) == -1), "{} takes {s}", h.loc);
            }
        }
    }

    fn after(s: &mut Sim, st: State, flow: &str, entry: &str, want: &str) -> (State, Vec<Fin>) {
        let sc: Scene = Scene { flow: flow.to_string(), entry: entry.to_string(), set: Vec::new(), own: Vec::new() };
        let fins: Vec<Fin> = run_from(s, &sc, st).unwrap();
        let st: State = fins.iter().find(|f| granted(f, want) == 1).map(|f| f.m.st.clone()).unwrap_or_else(|| panic!("{flow} {entry} never gives {want}"));
        (st, fins)
    }

    #[test]
    fn the_child_egg_hatch_is_untouched() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let fl: HM<String, Flow> = all(&mut rf, NEW);
        assert!(!fl.contains_key("Goto_HyruleCastle"));
        let mut s: Sim = sim(&r, fl).unwrap();
        let mut st: State = State::new();
        set(&mut s, &mut st, "Step_Goto_HyruleCastle", "Step02_01");
        let (mut st, _): (State, Vec<Fin>) = after(&mut s, st, "Goto_HyruleCastle", "Goto_HyruleCastle_AfterMalonAppear", "Item_WeirdEgg");
        set(&mut s, &mut st, "Step_Goto_HyruleCastle", "Step03_01");
        let (_, f): (State, Vec<Fin>) = after(&mut s, st, "Goto_HyruleCastle", "Step03_01_Npc_Navi_StepStart", "Item_AlarmCucco");
        assert!(f.iter().filter(|x| granted(x, "Item_AlarmCucco") == 1).all(|x| granted(x, "Item_WeirdEgg") == -1 && granted(x, NEW) == 0));
    }
}
