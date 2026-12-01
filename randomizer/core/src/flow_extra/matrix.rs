
#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};
    use std::path::{Path as P, PathBuf as PB};
    use std::time::Instant;

    use crate::bfevfl::{Bf, Flow};
    use crate::flow_extra::matrix_known::{cells as known_cells, known, Known, KNOWN};
    use crate::flow_extra::matrix_result::{absent, class, path as file_of, same_file, say, Out, RUN};
    use crate::flow_extra::sim::{granted, sim, state, Scene};
    use crate::flow_sim::run::{End, Env, Fin, Mach, Sim};
    use crate::flow_sim::state::State;
    use crate::romfs::Romfs;
    use crate::settings::{Settings, Value};

    fn result() -> Option<PB> {
        file_of("OOTRR_MATRIX_RESULT")
    }

    fn nightly() -> Option<PB> {
        file_of("OOTRR_MATRIX_NIGHTLY")
    }

    fn end_run(part: &str, rows: &[Row]) -> Vec<String> {
        let (res, old): (Option<PB>, Option<PB>) = (result(), nightly());
        if let Some(e) = same_file(res.as_deref(), old.as_deref()) {
            return vec![e];
        }
        let rs: Vec<Out> = rows.iter().map(|x| (x.loc.clone(), x.kind.clone(), x.entry.clone(), x.res.text(), x.faults.iter().map(|c| class(c)).collect())).collect();
        let mut run: std::sync::MutexGuard<crate::flow_extra::matrix_result::Run> = RUN.lock().unwrap_or_else(|e| e.into_inner());
        let whole: bool = only().is_none() && kinds_only().is_none();
        if run.parts.is_empty() {
            if let Some(e) = absent(old.as_deref()) {
                return vec![e];
            }
            say(&format!("the result and the comparison come when all {} parts have run", PARTS + END_PARTS));
        }
        let out: Vec<String> = match run.add(part, &rs, PARTS + END_PARTS, res.as_deref()) {
            Ok(true) => run.finish(&known_cells(), whole, res.as_deref(), old.as_deref()).unwrap_or_else(|e| vec![e]),
            Ok(false) => Vec::new(),
            Err(e) => vec![e],
        };
        for n in run.notes.drain(..) {
            say(&n);
        }
        out
    }

    fn root() -> Option<PB> {
        root_of(ootrr_game::test_romfs::path(), result().is_some() || nightly().is_some())
    }

    fn root_of(p: PB, set: bool) -> Option<PB> {
        if p.join("Event/EventFlow").is_dir() {
            Some(p)
        } else {
            assert!(!set, "no game files at {}, set OOTRR_ROMFS: the matrix can't run", p.display());
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    pub fn settings_for(keys: bool) -> Settings {
        let mut s: Settings = Settings::default();
        if keys {
            for t in ["shuffle_smallkeys", "shuffle_bosskeys", "shuffle_mapcompass"] {
                s.set(t, Value::s("keysanity")).unwrap();
            }
        }
        s.set("shuffle_rewards", Value::s("supported")).unwrap();
        for t in ["shuffle_rewards_extra", crate::open_world::trade_shuffle::SETTING, "shuffle_cows", "shuffle_cows_other", "shuffle_scrubs_a", "shuffle_scrubs_b", crate::flow_extra::frogs::SONGS_SETTING, crate::flow_extra::frogs::BUG_SETTING, crate::flow_extra::potion::SETTING] {
            s.set(t, Value::Bool(true)).unwrap();
        }
        s.set("shuffle_dungeon_rewards", Value::s("anywhere")).unwrap();
        s.set("shuffle_songs", Value::s("anywhere")).unwrap();
        s.set("shuffle_merchants", Value::s("all")).unwrap();
        s
    }

    #[derive(Clone, Debug)]
    pub struct Kind {
        pub label: &'static str,
        pub item: &'static str,
        pub own: Vec<(String, i64)>,
        pub want: Vec<String>,
        pub fam: Vec<String>,
    }

    fn owned(fam: &str, n: usize) -> Vec<(String, i64)> {
        crate::progressive::owners(fam).unwrap().iter().enumerate().map(|(i, a)| (a.to_string(), i64::from(i < n))).collect()
    }

    fn tiers(fam: &str) -> Vec<String> {
        let mut v: Vec<String> = crate::progressive::tiers(fam).unwrap().iter().map(|s| s.to_string()).collect();
        for o in crate::progressive::owners(fam).unwrap() {
            if !v.iter().any(|x| x == o) {
                v.push(o.to_string());
            }
        }
        v
    }

    fn one(a: &str) -> Vec<String> {
        vec![a.to_string()]
    }

    const RUPEES: [&str; 2] = ["TBox_Rupee_Gold", "Obj_Rupee_Gold"];
    const BOMB_BAGS: [&str; 3] = ["Item_BombBag_Small", "Item_BombBag_Medium", "Item_BombBag_Large"];
    pub const UNCOVERED: &str = "Hookshot";
    pub const FILLER: &str = "Rupees (5)";

    pub fn cover_of(label: &str) -> Option<&'static str> {
        match label {
            "prog_strength_t1" | "prog_strength_t2" => Some("Strength"),
            "prog_hookshot_t1" => Some("Hookshot"),
            "prog_wallet_t1" | "prog_wallet_t2" => Some("Wallet"),
            _ => None,
        }
    }

    pub fn placements(locs: &[&str], k: &Kind) -> BM<String, String> {
        let mut map: BM<String, String> = BM::new();
        if let Some(f) = cover_of(k.label) {
            let sd: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
            for h in sd.holders(f) {
                if !locs.contains(&h) && !sd.wrappable(h) {
                    map.insert(h.to_string(), FILLER.to_string());
                }
            }
        }
        for l in locs {
            map.insert(l.to_string(), k.item.to_string());
        }
        map
    }

    pub fn kinds() -> Vec<Kind> {
        let bags = |n: i64| -> Vec<(String, i64)> { BOMB_BAGS.iter().map(|b| (b.to_string(), if *b == BOMB_BAGS[0] { n } else { 0 })).collect() };
        vec![
            Kind { label: "ordinary", item: "Hover Boots", own: vec![("Item_HoverBoot".to_string(), 0)], want: one("Item_HoverBoot"), fam: one("Item_HoverBoot") },
            Kind { label: "prog_wallet_t1", item: "Progressive Wallet", own: owned("Wallet", 0), want: one("Item_Wallet_Medium"), fam: tiers("Wallet") },
            Kind { label: "prog_wallet_t2", item: "Progressive Wallet", own: owned("Wallet", 1), want: one("Item_Wallet_Large"), fam: tiers("Wallet") },
            Kind { label: "prog_unwrapped", item: "Progressive Hookshot", own: owned(UNCOVERED, 0), want: tiers(UNCOVERED), fam: tiers(UNCOVERED) },
            Kind { label: "prog_hookshot_t1", item: "Progressive Hookshot", own: owned("Hookshot", 0), want: one("Item_Hookshot"), fam: tiers("Hookshot") },
            Kind { label: "prog_ocarina_t1", item: "Ocarina", own: owned("Ocarina", 0), want: one("Item_Ocarina_Fairy"), fam: tiers("Ocarina") },
            Kind { label: "prog_strength_t1", item: "Progressive Strength Upgrade", own: owned("Strength", 0), want: one("Item_Gauntlet_Goron"), fam: tiers("Strength") },
            Kind { label: "prog_strength_t2", item: "Progressive Strength Upgrade", own: owned("Strength", 1), want: one("Item_Gauntlet_Silver"), fam: tiers("Strength") },
            Kind { label: "ammo_bag", item: "Bombs (10)", own: bags(1), want: one("Item_BombBundle_Small"), fam: vec!["Item_BombBundle_Small".to_string(), crate::progressive::NO_BAG.to_string()] },
            Kind { label: "ammo_no_bag", item: "Bombs (10)", own: bags(0), want: one(crate::progressive::NO_BAG), fam: vec!["Item_BombBundle_Small".to_string(), crate::progressive::NO_BAG.to_string()] },
            Kind { label: "bottle", item: "Bottle", own: vec![("Item_Bottle".to_string(), 0)], want: one("Item_Bottle"), fam: one("Item_Bottle") },
            Kind { label: "bottle_red_potion", item: "Bottle with Red Potion", own: Vec::new(), want: one("Item_Bottle_RedPotion"), fam: one("Item_Bottle_RedPotion") },
            Kind { label: "bottle_milk", item: "Bottle with Milk", own: Vec::new(), want: one("Item_Bottle_Milk"), fam: one("Item_Bottle_Milk") },
            Kind { label: "small_key", item: "Small Key (Forest Temple)", own: Vec::new(), want: one("Item_Dungeon_SmallKey"), fam: one("Item_Dungeon_SmallKey") },
            Kind { label: "boss_key", item: "Boss Key (Forest Temple)", own: Vec::new(), want: one("Item_Dungeon_BossKey"), fam: one("Item_Dungeon_BossKey") },
            Kind { label: "map", item: "Map (Deku Tree)", own: Vec::new(), want: one("Item_Dungeon_Map"), fam: one("Item_Dungeon_Map") },
            Kind { label: "compass", item: "Compass (Deku Tree)", own: Vec::new(), want: one("Item_Dungeon_Compass"), fam: one("Item_Dungeon_Compass") },
            Kind { label: "song", item: "Minuet of Forest", own: vec![("Item_Melody_ForestMinuet".to_string(), 0)], want: one("Item_Melody_ForestMinuet"), fam: one("Item_Melody_ForestMinuet") },
            Kind { label: "rupees", item: "Rupees (200)", own: Vec::new(), want: RUPEES.iter().map(|s| s.to_string()).collect(), fam: RUPEES.iter().map(|s| s.to_string()).collect() },
            Kind { label: "heart_piece", item: "Piece of Heart", own: Vec::new(), want: one("Obj_Heart_Piece"), fam: one("Obj_Heart_Piece") },
            Kind { label: "ice_trap", item: "Ice Trap", own: Vec::new(), want: Vec::new(), fam: Vec::new() },
            Kind { label: "gs_token", item: "Gold Skulltula Token", own: Vec::new(), want: one("Item_Token_Gold"), fam: one("Item_Token_Gold") },
            Kind { label: "magic_meter", item: "Magic Meter", own: owned("Magic", 0), want: one("Item_FairyBless_MP"), fam: tiers("Magic") },
            Kind { label: "biggoron_sword", item: "Biggoron Sword", own: vec![("Item_Sword_Biggoron".to_string(), 0)], want: one("Item_Sword_Biggoron"), fam: one("Item_Sword_Biggoron") },
        ]
    }

    pub struct Built {
        pub flows: HM<String, Flow>,
        pub pouch: Option<crate::byml::Byml>,
        pub fixed: BM<String, (&'static str, String)>,
    }

    pub fn fixed_tiers(sd: &crate::slice::data::Data, seed: &crate::settings::seed::SeedFile) -> Result<BM<String, (&'static str, String)>, String> {
        let v: crate::slice::tier_order::Verdict = crate::slice::tier_order::fixed_actors(sd, seed).map_err(|e| format!("tier order: {e}"))?;
        let mut out: BM<String, (&'static str, String)> = BM::new();
        for (loc, actor) in v.assign {
            let Some(f) = seed.placements.get(&loc).and_then(|i| sd.family(i)) else { continue };
            if !crate::pickup_tiers::runtime(sd, &loc, f) {
                out.insert(loc, (f, actor));
            }
        }
        Ok(out)
    }

    pub fn fixed_kind(k: &Kind, family: &str, actor: &str) -> Option<Kind> {
        let n: usize = crate::slice::tier_order::rank(family, actor)?;
        let t: String = crate::progressive::tiers(family).ok()?.get(n)?.to_string();
        Some(Kind { own: owned(family, n), want: vec![t], ..k.clone() })
    }

    pub fn build_with(r: &P, map: BM<String, String>, tag: &str, keys: bool) -> Result<Built, String> {
        let sd: crate::slice::data::Data = crate::slice::data::Data::load().map_err(|e| e.to_string())?;
        let mut copies: BM<String, i64> = BM::new();
        for (loc, item) in &map {
            if sd.vanilla_of(loc) != Some(item.as_str()) {
                *copies.entry(item.clone()).or_insert(0) += 1;
            }
        }
        let mut seed: crate::settings::seed::SeedFile = crate::settings::seed::SeedFile::new("matrix", &settings_for(keys), &sd.scan.game, map).map_err(|e| format!("seed: {e}"))?;
        seed.copies = copies;
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/matrix_mods").join(tag);
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&seed, r, &load, "matrix", crate::modpack::Host::Eden).map_err(|e| format!("build: {e}"))?;
        let mut rf: Romfs = Romfs::open(r).map_err(|e| e.to_string())?;
        let dir: PB = b.root.join("romfs").join("Event").join("EventFlow");
        let mut flows: HM<String, Flow> = HM::new();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let n: String = e.file_name().to_string_lossy().to_string();
                let Some(stem) = n.strip_suffix(".bfevfl.zs") else { continue };
                let z: Vec<u8> = std::fs::read(e.path()).map_err(|e| e.to_string())?;
                let raw: Vec<u8> = rf.zs.decompress(&z).map_err(|e| format!("{n}: {e}"))?;
                let mut bf: Bf = Bf::parse(&raw).map_err(|e| format!("{n}: {e}"))?;
                if bf.flows.is_empty() {
                    continue;
                }
                flows.insert(stem.to_string(), bf.flows.remove(0));
            }
        }
        let pouch: Option<crate::byml::Byml> = match std::fs::read(b.root.join("romfs").join(crate::dungeon_credit::POUCH_TABLE)) {
            Ok(z) => Some(crate::byml::Byml::parse(&rf.zs.decompress(&z).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?),
            Err(_) => None,
        };
        let _ = std::fs::remove_dir_all(&load);
        let fixed: BM<String, (&'static str, String)> = fixed_tiers(&sd, &seed)?;
        Ok(Built { flows, pouch, fixed })
    }

    pub struct Ctx {
        pub sd: crate::slice::data::Data,
        pub p: crate::slice::support::Plan,
        pub w: crate::world::World,
        pub keys: bool,
    }

    pub fn ctx_for(keys: bool) -> Ctx {
        let sd: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let p: crate::slice::support::Plan = crate::slice::support::plan(&settings_for(keys)).unwrap();
        let w: crate::world::World = crate::slice::logic::world_with(&sd, &p.logic()).unwrap();
        Ctx { sd, p, w, keys }
    }

    pub fn refused(c: &Ctx, item: &str, loc: &str) -> Option<String> {
        let Some(it) = c.w.item(item) else { return Some(format!("{item} is not an item of the world")) };
        let Some(l) = c.w.loc(loc) else { return Some(format!("{loc} is not a location of the world")) };
        if crate::slice::generate::allowed(&c.sd, &c.w, &c.p, it, l) { None } else { Some(format!("placement rules refuse {item} at {loc}")) }
    }

    pub fn files(l: &crate::flow_locations::Loc) -> BS<String> {
        let mut out: BS<String> = BS::new();
        for e in &l.edits {
            out.insert(e.file.clone());
            out.extend(e.also.iter().cloned());
        }
        if let Ok(x) = crate::flow_extra::Extra::load()
            && let Some(s) = x.by_name(&l.name)
        {
            out.extend(s.ops.iter().map(|o| o.file.clone()));
        }
        out
    }

    pub fn groups<'a>(locs: &[&'a crate::flow_locations::Loc]) -> Vec<Vec<&'a crate::flow_locations::Loc>> {
        let mut out: Vec<(BS<String>, Vec<&'a crate::flow_locations::Loc>)> = Vec::new();
        for l in locs {
            let f: BS<String> = files(l);
            match out.iter_mut().find(|(g, v)| v.len() < GROUP_MAX && g.is_disjoint(&f)) {
                Some((g, v)) => {
                    g.extend(f);
                    v.push(*l);
                }
                None => out.push((f, vec![*l])),
            }
        }
        out.into_iter().map(|(_, v)| v).collect()
    }

    #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub enum Res {
        Pass,
        Fail,
        NotBuildable,
        NoScene,
        NotInFlow,
        IoError,
    }

    pub fn unbuilt(why: &str) -> Res {
        if why.contains("(os error ") { Res::IoError } else { Res::NotBuildable }
    }

    impl Res {
        pub fn text(&self) -> &'static str {
            match self {
                Res::Pass => "PASS",
                Res::Fail => "FAIL",
                Res::NotBuildable => "NOT BUILDABLE",
                Res::NoScene => "NO SCENE",
                Res::NotInFlow => "NOT IN FLOW",
                Res::IoError => "IO ERROR",
            }
        }
    }

    #[derive(Clone, Debug)]
    pub struct Row {
        pub loc: String,
        pub cat: String,
        pub kind: String,
        pub entry: String,
        pub res: Res,
        pub note: String,
        pub faults: Vec<String>,
    }

    pub fn have(f: &Fin, a: &str) -> i64 {
        crate::ocarina_hold::shown(a).map(|o| granted(f, &o)).unwrap_or(0).max(granted(f, a))
    }

    pub fn family(f: &Fin, fam: &[String]) -> i64 {
        fam.iter().map(|a| have(f, a).max(0)).sum()
    }

    fn gifts(f: &Fin) -> String {
        f.m.gr.iter().filter(|(_, n)| **n != 0).map(|(k, n)| format!("{k}={n}")).collect::<Vec<String>>().join(",")
    }

    pub fn broken(fins: &[Fin]) -> usize {
        fins.iter().filter(|f| matches!(f.end, End::Loop(_) | End::Fail(_) | End::Limit)).count()
    }

    pub fn stops(fins: &[Fin]) -> BS<String> {
        fins.iter()
            .filter_map(|f| match &f.end {
                End::Loop(w) => Some(format!("loop {w}")),
                End::Fail(w) => Some(format!("fail {w}")),
                End::Limit => Some("limit".to_string()),
                _ => None,
            })
            .collect()
    }

    pub fn free_sim(r: &P, flows: HM<String, Flow>, root: &str) -> Sim {
        let mut s: Sim = sim(r, flows).unwrap();
        s.opts.free = vec![root.to_string()];
        s.opts.bottles = true;
        s.opts.max_paths = MAX_PATHS;
        s.opts.max_steps = MAX_STEPS;
        s
    }

    #[derive(Clone, Debug)]
    pub struct Start {
        pub flow: String,
        pub entry: String,
        pub at: Option<String>,
        pub args: Vec<(String, String)>,
        pub vflow: Option<String>,
        pub ventry: Option<String>,
    }

    impl Start {
        pub fn vanilla(&self) -> Start {
            Start { flow: self.vflow.clone().unwrap_or_else(|| self.flow.clone()), entry: self.ventry.clone().unwrap_or_else(|| self.entry.clone()), at: self.at.clone(), args: self.args.clone(), vflow: None, ventry: None }
        }

        pub fn name(&self) -> String {
            match &self.at {
                Some(a) => format!("{}:{}@{a}", self.flow, self.entry),
                None => format!("{}:{}", self.flow, self.entry),
            }
        }
    }

    pub fn go(s: &mut Sim, st0: &Start, sc: &Scene, st: State) -> Result<Vec<Fin>, String> {
        let mut env: Env = Env::new();
        for (k, v) in &st0.args {
            env.insert(k.clone(), crate::bfevfl::Val::Str(v.clone()));
        }
        let mut m: Mach = s.start(&sc.flow, &sc.entry, st, env).map_err(|e| e.to_string())?;
        if let Some(at) = &st0.at {
            let fi: usize = m.flow;
            let pc: usize = s.flows[fi].events.iter().position(|e| e.name == *at).ok_or_else(|| format!("{} has no event {at}", sc.flow))?;
            m.pc = u16::try_from(pc).map_err(|e| e.to_string())?;
        }
        Ok(s.explore(m))
    }

    pub struct Want<'a> {
        pub kind: &'a Kind,
        pub vanilla: Vec<String>,
        pub own_flags: Vec<String>,
        pub bound: Vec<String>,
        pub revisit: bool,
        pub pins: Vec<(String, String)>,
        pub vcall: Option<&'static str>,
        pub loc: String,
        pub end: bool,
        pub cogrant: bool,
    }

    pub fn own_pins(loc: &str) -> Vec<(String, i64)> {
        match loc {
            "DMT Biggoron" => vec![("Weapon_Sword_Giant".to_string(), 1)],
            _ => Vec::new(),
        }
    }

    pub fn rupees_up(f: &Fin, vanilla: &[String], start: i64) -> bool {
        vanilla.iter().any(|v| v.contains("Rupee")) && f.m.writes.get("PlayerStatus.CurrentRupee").and_then(|x| x.parse::<i64>().ok()).is_some_and(|n| n > start)
    }

    const TRADE: [&str; 10] = ["Item_PocketCucco", "Item_CojiroCucco", "Item_OddMushroom", "Item_OddPowder", "Item_PoacherSaw", "Item_BrokenSword", "Item_Prescription", "Item_EyeballFrog", "Item_EyeDrop", "Item_ClaimCheck"];
    const FROGS: [&str; 5] = ["MiniGame_FrogTenors_ZeldaLullaby", "MiniGame_FrogTenors_EponaSong", "MiniGame_FrogTenors_SariaSong", "MiniGame_FrogTenors_SunSong", "MiniGame_FrogTenors_TimeSong"];

    pub fn pins_of(loc: &str) -> Vec<(String, String)> {
        let p = |v: &[(&str, &str)]| -> Vec<(String, String)> { v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() };
        if crate::flow_extra::frogs::SONGS.contains(&loc) {
            let mut v: Vec<(String, String)> = p(&[("MiniGame_FrogTenors_SongClear", "false"), ("MiniGame_FrogTenors_StormSong", "true"), ("MiniGame_FrogTenors_GetCount", "0"), ("PlayerStatus.CurrentRupee", "0")]);
            v.extend(FROGS.iter().map(|f| (f.to_string(), "false".to_string())));
            return v;
        }
        match loc {
            l if l == crate::flow_extra::frogs::BUG => p(&[("MiniGame_FrogTenors_SongClear", "true"), ("MiniGame_FrogTenors_InsectRepellent", "false"), ("MiniGame_FrogTenors_InsectRepellent_Explanation", "true"), ("MiniGame_FrogTenors_InsectRepellent_Clearnumber", "0")]),
            "ZR Frogs Ocarina Game" => {
                let mut v: Vec<(String, String)> = p(&[("MiniGame_FrogTenors_SongClear", "false"), ("MiniGame_FrogTenors_StormSong", "false"), ("MiniGame_FrogTenors_InsectRepellent", "true")]);
                v.extend(FROGS.iter().map(|f| (f.to_string(), "true".to_string())));
                v
            }
            "DMT Biggoron" => p(&[("Step_SubEvent_GetSwordBigGoron", "Step11")]),
            "Kak Anju as Adult" => TRADE.iter().map(|t| (format!("PouchData.{t}.StockNum"), "0".to_string())).collect(),
            _ => Vec::new(),
        }
    }

    pub fn vcall_of(loc: &str) -> Option<&'static str> {
        match loc {
            "DMT Biggoron" => Some("Dm_SY_GetInEvent:GetInEventItemSwordBiggoron"),
            _ => None,
        }
    }

    pub fn vgot(f: &Fin, vanilla: &[String], call: Option<&str>) -> bool {
        vanilla.iter().any(|v| granted(f, v) > 0 || granted(f, &crate::flow_sim::act::pushed(v)) > 0) || call.is_some_and(|c| crate::flow_extra::sim::called(f, c))
    }

    pub const ONCE_BY_MAP: &[(&str, &str)] = &[("Dm_FairyFountain_", "C15-01")];

    pub fn credit_of(label: &str) -> Option<&'static str> {
        match label {
            "small_key" => Some("SmallKeyNum"),
            "boss_key" => Some("IsGetBossKey"),
            "map" => Some("IsGetMap"),
            "compass" => Some("IsGetCompass"),
            _ => None,
        }
    }

    pub fn credits(f: &Fin, member: Option<&str>) -> i64 {
        let Some(m) = member else { return 0 };
        let n: usize = crate::flow_sim::run::lines(&f.m.log).iter().filter(|(_, t)| t.starts_with("write ") && t.split(" = ").next().is_some_and(|k| k.ends_with(m))).count();
        n as i64
    }

    pub fn got(f: &Fin, fam: &[String], member: Option<&str>, end: bool) -> i64 {
        if member.is_some() && !end { credits(f, member) } else { family(f, fam) }
    }

    pub fn is_trap(actor: &str) -> bool {
        let pre: String = crate::frost::fake_name("");
        let (head, tail): (&str, &str) = pre.split_once("__").map(|(h, t)| (h, t)).unwrap_or(("OOTRR", "Cold"));
        actor.starts_with(&format!("{head}_")) && actor.ends_with(&format!("_{tail}"))
    }

    pub fn trap_grants(f: &Fin) -> i64 {
        f.m.gr.iter().filter(|(k, n)| **n > 0 && is_trap(k)).map(|(_, n)| *n).sum()
    }

    pub fn check(r: &P, built: &HM<String, Flow>, st0: &Start, w: &Want) -> (Res, String, Vec<String>) {
        let mut pins: Vec<(String, String)> = vec![("PlayerStatus.CurrentRupee".to_string(), "500".to_string())];
        pins.extend(w.pins.iter().cloned());
        let sc: Scene = Scene { flow: st0.flow.clone(), entry: st0.entry.clone(), set: pins, own: w.kind.own.iter().cloned().chain(own_pins(&w.loc)).collect() };
        let v0: Start = st0.vanilla();
        let sca: Scene = Scene { flow: v0.flow.clone(), entry: v0.entry.clone(), set: sc.set.clone(), own: sc.own.clone() };
        let mut a: Sim = free_sim(r, HM::new(), &v0.flow);
        let mut b: Sim = free_sim(r, built.clone(), &st0.flow);
        let sa: State = match state(&mut a, &sca) {
            Ok(s) => s,
            Err(e) => return (Res::NoScene, format!("state: {e}"), Vec::new()),
        };
        let sb: State = state(&mut b, &sc).unwrap();
        let va: Vec<Fin> = match go(&mut a, &v0, &sca, sa) {
            Ok(v) => v,
            Err(e) => return (Res::NoScene, format!("vanilla start: {e}"), Vec::new()),
        };
        if std::env::var("OOTRR_MATRIX_TRACE").is_ok_and(|t| !t.is_empty()) {
            for (i, f) in va.iter().enumerate().take(6) {
                eprintln!("trace vanilla {} path {i} {:?}:\n{}", st0.name(), f.end, crate::flow_sim::run::lines(&f.m.log).into_iter().map(|(_, t)| t).collect::<Vec<String>>().join("\n"));
            }
        }
        let start: i64 = sc.set.iter().rev().find(|(k, _)| k == "PlayerStatus.CurrentRupee").and_then(|(_, v)| v.parse::<i64>().ok()).unwrap_or(0);
        let handed: String = st0.args.first().map(|(_, a)| a.clone()).unwrap_or_default();
        let vpay: Vec<&Fin> = va.iter().filter(|f| f.end == End::Done && if w.end { granted(f, &handed) > 0 } else { vgot(f, &w.vanilla, w.vcall) || rupees_up(f, &w.vanilla, start) }).collect();
        if vpay.is_empty() {
            let any: String = va.iter().filter(|f| f.end == End::Done).map(gifts).filter(|g| !g.is_empty()).collect::<BS<String>>().into_iter().take(4).collect::<Vec<String>>().join(" | ");
            return (Res::NoScene, format!("no vanilla Done path grants {:?} ({} paths, {} done, {} broken; done gifts: {any})", if w.end { vec![handed] } else { w.vanilla.clone() }, va.len(), va.iter().filter(|f| f.end == End::Done).count(), broken(&va)), Vec::new());
        }
        let vb: Vec<Fin> = match go(&mut b, st0, &sc, sb) {
            Ok(v) => v,
            Err(e) => return (Res::Fail, format!("built start: {e}"), vec![format!("built start: {e}")]),
        };
        if std::env::var("OOTRR_MATRIX_TRACE").is_ok_and(|t| !t.is_empty()) {
            for (i, f) in vb.iter().enumerate().take(6) {
                eprintln!("trace built {} path {i} {:?}:\n{}", st0.name(), f.end, crate::flow_sim::run::lines(&f.m.log).into_iter().map(|(_, t)| t).collect::<Vec<String>>().join("\n"));
            }
        }
        let mut fails: Vec<String> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        let trap: bool = w.kind.want.is_empty();
        let home: bool = w.kind.want.iter().any(|x| w.vanilla.contains(x));
        let fam: Vec<String> = w.kind.fam.iter().filter(|x| home || !w.vanilla.contains(x)).cloned().collect();
        let cm: Option<&str> = credit_of(w.kind.label);
        let count = |f: &Fin| -> i64 { if trap { trap_grants(f) } else { got(f, &fam, cm, w.end) } };
        let pay: Vec<&Fin> = vb
            .iter()
            .filter(|f| f.end == End::Done && if trap { trap_grants(f) == 1 } else if cm.is_some() { count(f) == 1 } else { w.kind.want.iter().any(|x| have(f, x) == 1) && family(f, &fam) == 1 })
            .collect();
        notes.push(format!("paths {} vanilla {} pay {} vpay {}", vb.len(), va.len(), pay.len(), vpay.len()));
        if pay.is_empty() {
            let seen: String = vb.iter().filter(|f| f.end == End::Done).map(gifts).collect::<BS<String>>().into_iter().take(5).collect::<Vec<String>>().join(" | ");
            fails.push(format!("no Done path grants {:?} once; done gifts: [{seen}]", if trap { vec!["trap".to_string()] } else { w.kind.want.clone() }));
        }
        let many: Vec<&Fin> = vb.iter().filter(|f| count(f) > 1).collect();
        if !many.is_empty() && std::env::var("OOTRR_MATRIX_TRACE").is_ok_and(|t| !t.is_empty()) {
            eprintln!("trace double {} {:?}:\n{}", st0.name(), many[0].end, crate::flow_sim::run::lines(&many[0].m.log).into_iter().map(|(_, t)| t).collect::<Vec<String>>().join("\n"));
        }
        if !many.is_empty() {
            fails.push(format!("{} paths grant it more than once (most {}: {})", many.len(), many.iter().map(|f| count(f)).max().unwrap_or(0), gifts(many[0])));
        }
        if !w.end {
            let both: Vec<&Fin> = vb.iter().filter(|f| count(f) > 0 && vgot(f, &w.vanilla, w.vcall) && !fam.iter().any(|x| w.vanilla.contains(x))).collect();
            if !both.is_empty() && w.cogrant {
                notes.push(format!("cow: {} paths fill a bottle with milk after the item on the same visit", both.len()));
            } else if !both.is_empty() {
                fails.push(format!("{} paths grant it and the vanilla item ({})", both.len(), gifts(both[0])));
            }
        }
        let every = |fl: &str, v: &[&Fin]| -> bool { v.iter().all(|f| f.m.writes.contains_key(fl)) };
        for fl in &w.own_flags {
            let miss: usize = pay.iter().filter(|f| !f.m.writes.contains_key(fl)).count();
            if miss > 0 {
                fails.push(format!("{miss} of {} paying paths do not write {fl}", pay.len()));
            }
        }
        for fl in &w.bound {
            if !every(fl, &vpay) {
                continue;
            }
            let miss: usize = pay.iter().filter(|f| !f.m.writes.contains_key(fl)).count();
            if miss == 0 {
                continue;
            }
            let read: bool = va.iter().any(|f| crate::flow_sim::run::lines(&f.m.log).iter().any(|(_, t)| t.contains(" switch ") && t.contains(fl.as_str())));
            if read {
                fails.push(format!("{miss} of {} paying paths do not write the bound flag {fl}, which the vanilla flow reads", pay.len()));
            } else {
                notes.push(format!("dropped: {fl} (bound flag the vanilla flow never reads)"));
            }
        }
        if !pay.is_empty() && !w.end {
            let vw: BS<&String> = vpay[0].m.writes.keys().filter(|k| vpay.iter().all(|f| f.m.writes.contains_key(*k))).collect();
            let skip = |k: &str| w.vanilla.iter().any(|v| k.contains(v.as_str())) || k.starts_with("PouchData.") || k.starts_with("IsGet.") || k.starts_with("CaptionData.") || k.starts_with("HavePlayedGetEvent.");
            let dropped: Vec<&String> = vw.into_iter().filter(|k| !skip(k) && !pay.iter().any(|f| f.m.writes.contains_key(*k))).collect();
            for d in dropped {
                notes.push(format!("dropped: {d}"));
            }
        }
        let by_map: bool = (st0.flow.starts_with("Dm_") && !(st0.flow.starts_with("Dm_FairyFountain_") && st0.entry == "EntryPoint0")) || ONCE_BY_MAP.iter().any(|(f, e)| st0.flow.starts_with(f) && st0.entry == *e);
        if by_map {
            notes.push("return visit not checked: the map plays this entry once".to_string());
        }
        if w.revisit && !by_map {
            let back = |s: &mut Sim, f: &Fin, flow: &str| -> State {
                let mut st: State = f.m.st.clone();
                st.npc.retain(|k, _| !k.ends_with(".recent") && !k.ends_with(".volatile"));
                let played: u32 = s.db.reg(&format!("HavePlayedEvent.{flow}"));
                if s.db.defs.contains_key(&played) {
                    st.v.insert(played, crate::flow_sim::state::V::B(true));
                }
                if flow.starts_with("Dm_FairyFountain_") {
                    let met: u32 = s.db.reg("GreatFairy_MeetFirst");
                    st.v.insert(met, crate::flow_sim::state::V::B(true));
                }
                st
            };
            a.opts.free.clear();
            let mut vrep: usize = 0;
            let mut vmax: BM<String, i64> = BM::new();
            for f in vpay.iter().take(3) {
                let st: State = back(&mut a, f, &v0.flow);
                if let Ok(again) = go(&mut a, &v0, &sca, st) {
                    for x in &fam {
                        let n: i64 = again.iter().map(|g| have(g, x)).max().unwrap_or(0);
                        let m: &mut i64 = vmax.entry(x.clone()).or_insert(0);
                        *m = n.max(*m);
                    }
                    if again.iter().any(|g| vgot(g, &w.vanilla, w.vcall)) {
                        vrep += 1;
                    }
                }
            }
            b.opts.free.clear();
            let over = |g: &Fin| -> bool { if trap || cm.is_some() { count(g) > 0 } else { fam.iter().any(|x| have(g, x) > vmax.get(x).copied().unwrap_or(0)) } };
            let mut hit: Option<String> = None;
            for f in pay.iter().take(3) {
                let st: State = back(&mut b, f, &st0.flow);
                match go(&mut b, st0, &sc, st) {
                    Ok(again) => {
                        let n: i64 = again.iter().filter(|g| over(g)).map(|g| count(g)).max().unwrap_or(0);
                        if n > 0 {
                            hit = Some(format!("{n}: {}", again.iter().find(|g| over(g)).map(gifts).unwrap_or_default()));
                            break;
                        }
                    }
                    Err(e) => notes.push(format!("return visit: {e}")),
                }
            }
            match hit {
                Some(h) if vrep == 0 => fails.push(format!("a return visit grants it again ({h}); vanilla's return visit gives nothing")),
                Some(h) if !w.own_flags.is_empty() => fails.push(format!("a return visit grants it again ({h}) although the edit adds the once flag {:?}", w.own_flags)),
                Some(h) => notes.push(format!("return visit repeats ({h}) as vanilla's does ({vrep} of {} vanilla paying paths): the once gate is outside the flow", vpay.len().min(3))),
                None => {}
            }
        }
        let new: Vec<String> = stops(&vb).difference(&stops(&va)).cloned().collect();
        if !new.is_empty() {
            fails.push(format!("broken paths where vanilla has none ({})", new.join(", ")));
        }
        if fails.is_empty() {
            (Res::Pass, notes.join("; "), fails)
        } else {
            (Res::Fail, format!("{}; {}", fails.join("; "), notes.join("; ")), fails)
        }
    }

    pub fn once_flag(name: &str) -> Option<String> {
        let x: crate::flow_extra::Extra = crate::flow_extra::Extra::load().ok()?;
        x.by_name(name)?.ops.iter().find_map(|o| match &o.how {
            crate::flow_extra::op::How::Insert { flag } => Some(flag.clone()),
            crate::flow_extra::op::How::Once(o) => Some(o.flag.clone()),
            _ => None,
        })
    }

    pub const MORE_ENTRIES: &[(&str, &str)] = &[("Dm_FairyFountain_", "EntryPoint0")];

    pub fn starts(l: &crate::flow_locations::Loc) -> Vec<Start> {
        let mut out: Vec<Start> = Vec::new();
        let grants: Vec<&crate::flow_locations::Edit> = l.edits.iter().filter(|e| e.role == "grant").collect();
        let edits: Vec<&crate::flow_locations::Edit> = if grants.is_empty() { l.edits.iter().filter(|e| e.role == "offer").collect() } else { grants };
        for e in edits {
            let flow: String = e.file.trim_end_matches(".bfevfl").to_string();
            let more: Vec<String> = MORE_ENTRIES.iter().filter(|(p, _)| flow.starts_with(p)).map(|(_, x)| x.to_string()).collect();
            let clone: bool = flow.starts_with("Animal_Cow_");
            for en in e.entries.iter().chain(more.iter()) {
                if !out.iter().any(|s| s.flow == flow && s.entry == *en) {
                    let (vflow, ventry): (Option<String>, Option<String>) = if clone { (Some("Animal_Cow".to_string()), Some(crate::cow_clone::flow::PUSH.to_string())) } else { (None, None) };
                    out.push(Start { flow: flow.clone(), entry: en.clone(), at: None, args: Vec::new(), vflow, ventry });
                }
            }
        }
        out
    }

    pub fn vanilla_items(l: &crate::flow_locations::Loc) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for e in l.edits.iter().filter(|e| e.role == "grant") {
            if !e.item.is_empty() && !v.contains(&e.item) {
                v.push(e.item.clone());
            }
        }
        if let Some(i) = &l.item
            && !v.contains(i)
        {
            v.push(i.clone());
        }
        v
    }

    fn row(l: &crate::flow_locations::Loc, k: &Kind, entry: &str, res: Res, note: String) -> Row {
        Row { loc: l.name.clone(), cat: l.cat.clone(), kind: k.label.to_string(), entry: entry.to_string(), res, note, faults: Vec::new() }
    }

    pub fn group_cells(r: &P, c: &Ctx, ls: &[&crate::flow_locations::Loc], k: &Kind, tag: &str) -> Vec<Row> {
        let mut out: Vec<Row> = Vec::new();
        let mut ok: Vec<&crate::flow_locations::Loc> = Vec::new();
        for l in ls {
            match refused(c, k.item, &l.name) {
                Some(why) => out.push(row(l, k, "-", Res::NotBuildable, why)),
                None => ok.push(*l),
            }
        }
        if ok.is_empty() {
            return out;
        }
        let names: Vec<&str> = ok.iter().map(|l| l.name.as_str()).collect();
        match build_with(r, placements(&names, k), tag, c.keys) {
            Ok(b) => {
                for l in &ok {
                    out.extend(cell(r, l, k, &b));
                }
            }
            Err(e) if ok.len() == 1 => out.push(row(ok[0], k, "-", unbuilt(&e), e)),
            Err(_) => {
                for l in &ok {
                    match build_with(r, placements(&[l.name.as_str()], k), tag, c.keys) {
                        Ok(b) => out.extend(cell(r, l, k, &b)),
                        Err(e) => out.push(row(l, k, "-", unbuilt(&e), e)),
                    }
                }
            }
        }
        out
    }

    pub fn cell(r: &P, l: &crate::flow_locations::Loc, k: &Kind, built: &Built) -> Vec<Row> {
        let row = |entry: &str, res: Res, note: String| row(l, k, entry, res, note);
        let ss: Vec<Start> = starts(l);
        if ss.is_empty() {
            if crate::flow_extra::scripted(&l.name) {
                return vec![row("-", Res::NotInFlow, "the give is a story_skip scene give (SceneGive), not a flow_locations edit".to_string())];
            }
            return vec![row("-", Res::NoScene, "the location lists no grant or offer entry".to_string())];
        }
        let tier: Option<Kind> = built.fixed.get(&l.name).and_then(|(f, a)| fixed_kind(k, f, a));
        let w: Want = Want {
            kind: tier.as_ref().unwrap_or(k),
            vanilla: vanilla_items(l),
            own_flags: once_flag(&l.name).into_iter().collect(),
            bound: l.bound_flags.clone(),
            revisit: true,
            pins: pins_of(&l.name),
            vcall: vcall_of(&l.name),
            loc: l.name.clone(),
            end: false,
            cogrant: l.cat == "cow",
        };
        let mut out: Vec<Row> = Vec::new();
        for s in &ss {
            let (res, mut note, faults): (Res, String, Vec<String>) = check(r, &built.flows, s, &w);
            if let Some(t) = &tier {
                note = format!("{note}; the spot gives one fixed tier, {}", t.want[0]);
            }
            out.push(Row { faults, ..row(&s.name(), res, note) });
        }
        out
    }

    pub fn verdict(rows: &[Row]) -> Res {
        if rows.iter().any(|x| x.res == Res::Fail) {
            Res::Fail
        } else if rows.iter().any(|x| x.res == Res::IoError) {
            Res::IoError
        } else if rows.iter().any(|x| x.res == Res::Pass) {
            Res::Pass
        } else if rows.iter().any(|x| x.res == Res::NotInFlow) {
            Res::NotInFlow
        } else if rows.iter().any(|x| x.res == Res::NotBuildable) {
            Res::NotBuildable
        } else {
            Res::NoScene
        }
    }

    pub fn report(part: &str, rows: &[Row]) {
        let mut cells: BM<(String, String), Vec<&Row>> = BM::new();
        for x in rows {
            cells.entry((x.loc.clone(), x.kind.clone())).or_default().push(x);
        }
        let mut n: BM<&'static str, usize> = BM::new();
        for v in cells.values() {
            let owned: Vec<Row> = v.iter().map(|x| (*x).clone()).collect();
            *n.entry(verdict(&owned).text()).or_insert(0) += 1;
        }
        let mut text: Vec<String> = vec!["location\tcat\titem kind\tentry\tresult\tnote".to_string()];
        for x in rows {
            text.push(format!("{}\t{}\t{}\t{}\t{}\t{}", x.loc, x.cat, x.kind, x.entry, x.res.text(), x.note.replace(['\t', '\n'], " ")));
        }
        eprintln!("{}", text.join("\n"));
        eprintln!("matrix {part}: cells {n:?}");
        if let Ok(p) = std::env::var("OOTRR_MATRIX_OUT")
            && !p.is_empty()
        {
            std::fs::write(format!("{p}.{part}.tsv"), text.join("\n")).unwrap();
        }
        let mut bad: Vec<String> = bad(rows);
        bad.extend(end_run(part, rows));
        assert!(bad.is_empty(), "{} rows are not as KNOWN or the stored nightly run says:\n{}", bad.len(), bad.join("\n"));
    }

    pub fn bad(rows: &[Row]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut cells: BM<(&str, &str), Vec<Row>> = BM::new();
        for x in rows {
            cells.entry((&x.loc, &x.kind)).or_default().push(x.clone());
            let k: Option<&Known> = known(&x.loc, &x.kind);
            let what: &str = match (&x.res, k) {
                (Res::IoError, _) => "IO ERROR",
                (Res::Fail, None) => "FAIL, not in KNOWN",
                (Res::Fail, Some(_)) if x.faults.is_empty() => "FAIL, with no fault KNOWN names",
                (Res::Fail, Some(k)) => {
                    let other: Vec<&str> = x.faults.iter().filter(|c| !k.words.iter().any(|w| c.contains(w))).map(|c| c.as_str()).collect();
                    if !other.is_empty() {
                        out.push(format!("FAIL, also with a fault KNOWN doesn't name: {} x {} @ {}: {}", x.loc, x.kind, x.entry, other.join(" | ")));
                    }
                    continue;
                }
                _ => continue,
            };
            out.push(format!("{what}: {} x {} @ {}: {}", x.loc, x.kind, x.entry, x.note));
        }
        for ((loc, kind), v) in &cells {
            if let Some(k) = known(loc, kind)
                && !matches!(verdict(v), Res::Fail | Res::IoError)
            {
                out.push(format!("{}, in KNOWN, so take it off if it is fixed: {loc} x {kind} ({})", verdict(v).text(), k.why));
            }
        }
        out
    }

    fn only() -> Option<Vec<String>> {
        std::env::var("OOTRR_MATRIX_ONLY").ok().filter(|s| !s.is_empty()).map(|s| s.split(';').map(|x| x.to_string()).collect())
    }

    fn kinds_only() -> Option<Vec<String>> {
        std::env::var("OOTRR_MATRIX_KINDS").ok().filter(|s| !s.is_empty()).map(|s| s.split(',').map(|x| x.to_string()).collect())
    }

    pub const PARTS: usize = 120;
    pub const MAX_PATHS: usize = 1000;
    pub const MAX_STEPS: usize = 4000;
    pub const GROUP_MAX: usize = 5;

    fn flow_part(part: usize) {
        let Some(r) = root() else { return };
        let t0: Instant = Instant::now();
        let d: crate::flow_locations::Data = crate::flow_locations::Data::load().unwrap();
        let ks: Vec<Kind> = kinds().into_iter().filter(|k| kinds_only().is_none_or(|o| o.iter().any(|x| x == k.label))).collect();
        let locs: Vec<&crate::flow_locations::Loc> = match only() {
            Some(o) => d.locs.iter().filter(|l| o.contains(&l.name)).collect(),
            None => d.locs.iter().collect(),
        };
        let gs: Vec<Vec<&crate::flow_locations::Loc>> = groups(&locs);
        let jobs: Vec<(usize, usize)> = (0..gs.len()).flat_map(|g| (0..ks.len()).map(move |k| (g, k))).collect();
        let cp: Ctx = ctx_for(false);
        let ck: Ctx = ctx_for(true);
        let mut rows: Vec<Row> = Vec::new();
        let mut n: usize = 0;
        for (g, k) in jobs.into_iter().skip(part).step_by(PARTS) {
            let t: Instant = Instant::now();
            let c: &Ctx = if credit_of(ks[k].label).is_some() { &ck } else { &cp };
            let got: Vec<Row> = group_cells(&r, c, &gs[g], &ks[k], &format!("p{part}"));
            eprintln!("group {g} ({} locations) x {}: {} rows in {:.1}s", gs[g].len(), ks[k].label, got.len(), t.elapsed().as_secs_f32());
            rows.extend(got);
            n += 1;
        }
        eprintln!("part {part}: {n} jobs of {} groups in {:.1}s", gs.len(), t0.elapsed().as_secs_f32());
        report(&format!("flow{part:02}"), &rows);
    }

    parts!(
        flow_part,
        giver_matrix_flow_part_001 = 0,
        giver_matrix_flow_part_002 = 1,
        giver_matrix_flow_part_003 = 2,
        giver_matrix_flow_part_004 = 3,
        giver_matrix_flow_part_005 = 4,
        giver_matrix_flow_part_006 = 5,
        giver_matrix_flow_part_007 = 6,
        giver_matrix_flow_part_008 = 7,
        giver_matrix_flow_part_009 = 8,
        giver_matrix_flow_part_010 = 9,
        giver_matrix_flow_part_011 = 10,
        giver_matrix_flow_part_012 = 11,
        giver_matrix_flow_part_013 = 12,
        giver_matrix_flow_part_014 = 13,
        giver_matrix_flow_part_015 = 14,
        giver_matrix_flow_part_016 = 15,
        giver_matrix_flow_part_017 = 16,
        giver_matrix_flow_part_018 = 17,
        giver_matrix_flow_part_019 = 18,
        giver_matrix_flow_part_020 = 19,
        giver_matrix_flow_part_021 = 20,
        giver_matrix_flow_part_022 = 21,
        giver_matrix_flow_part_023 = 22,
        giver_matrix_flow_part_024 = 23,
        giver_matrix_flow_part_025 = 24,
        giver_matrix_flow_part_026 = 25,
        giver_matrix_flow_part_027 = 26,
        giver_matrix_flow_part_028 = 27,
        giver_matrix_flow_part_029 = 28,
        giver_matrix_flow_part_030 = 29,
        giver_matrix_flow_part_031 = 30,
        giver_matrix_flow_part_032 = 31,
        giver_matrix_flow_part_033 = 32,
        giver_matrix_flow_part_034 = 33,
        giver_matrix_flow_part_035 = 34,
        giver_matrix_flow_part_036 = 35,
        giver_matrix_flow_part_037 = 36,
        giver_matrix_flow_part_038 = 37,
        giver_matrix_flow_part_039 = 38,
        giver_matrix_flow_part_040 = 39,
        giver_matrix_flow_part_041 = 40,
        giver_matrix_flow_part_042 = 41,
        giver_matrix_flow_part_043 = 42,
        giver_matrix_flow_part_044 = 43,
        giver_matrix_flow_part_045 = 44,
        giver_matrix_flow_part_046 = 45,
        giver_matrix_flow_part_047 = 46,
        giver_matrix_flow_part_048 = 47,
        giver_matrix_flow_part_049 = 48,
        giver_matrix_flow_part_050 = 49,
        giver_matrix_flow_part_051 = 50,
        giver_matrix_flow_part_052 = 51,
        giver_matrix_flow_part_053 = 52,
        giver_matrix_flow_part_054 = 53,
        giver_matrix_flow_part_055 = 54,
        giver_matrix_flow_part_056 = 55,
        giver_matrix_flow_part_057 = 56,
        giver_matrix_flow_part_058 = 57,
        giver_matrix_flow_part_059 = 58,
        giver_matrix_flow_part_060 = 59,
        giver_matrix_flow_part_061 = 60,
        giver_matrix_flow_part_062 = 61,
        giver_matrix_flow_part_063 = 62,
        giver_matrix_flow_part_064 = 63,
        giver_matrix_flow_part_065 = 64,
        giver_matrix_flow_part_066 = 65,
        giver_matrix_flow_part_067 = 66,
        giver_matrix_flow_part_068 = 67,
        giver_matrix_flow_part_069 = 68,
        giver_matrix_flow_part_070 = 69,
        giver_matrix_flow_part_071 = 70,
        giver_matrix_flow_part_072 = 71,
        giver_matrix_flow_part_073 = 72,
        giver_matrix_flow_part_074 = 73,
        giver_matrix_flow_part_075 = 74,
        giver_matrix_flow_part_076 = 75,
        giver_matrix_flow_part_077 = 76,
        giver_matrix_flow_part_078 = 77,
        giver_matrix_flow_part_079 = 78,
        giver_matrix_flow_part_080 = 79,
        giver_matrix_flow_part_081 = 80,
        giver_matrix_flow_part_082 = 81,
        giver_matrix_flow_part_083 = 82,
        giver_matrix_flow_part_084 = 83,
        giver_matrix_flow_part_085 = 84,
        giver_matrix_flow_part_086 = 85,
        giver_matrix_flow_part_087 = 86,
        giver_matrix_flow_part_088 = 87,
        giver_matrix_flow_part_089 = 88,
        giver_matrix_flow_part_090 = 89,
        giver_matrix_flow_part_091 = 90,
        giver_matrix_flow_part_092 = 91,
        giver_matrix_flow_part_093 = 92,
        giver_matrix_flow_part_094 = 93,
        giver_matrix_flow_part_095 = 94,
        giver_matrix_flow_part_096 = 95,
        giver_matrix_flow_part_097 = 96,
        giver_matrix_flow_part_098 = 97,
        giver_matrix_flow_part_099 = 98,
        giver_matrix_flow_part_100 = 99,
        giver_matrix_flow_part_101 = 100,
        giver_matrix_flow_part_102 = 101,
        giver_matrix_flow_part_103 = 102,
        giver_matrix_flow_part_104 = 103,
        giver_matrix_flow_part_105 = 104,
        giver_matrix_flow_part_106 = 105,
        giver_matrix_flow_part_107 = 106,
        giver_matrix_flow_part_108 = 107,
        giver_matrix_flow_part_109 = 108,
        giver_matrix_flow_part_110 = 109,
        giver_matrix_flow_part_111 = 110,
        giver_matrix_flow_part_112 = 111,
        giver_matrix_flow_part_113 = 112,
        giver_matrix_flow_part_114 = 113,
        giver_matrix_flow_part_115 = 114,
        giver_matrix_flow_part_116 = 115,
        giver_matrix_flow_part_117 = 116,
        giver_matrix_flow_part_118 = 117,
        giver_matrix_flow_part_119 = 118,
        giver_matrix_flow_part_120 = 119,
    );

    pub const END_SPOTS: [&str; 3] = ["Deku Tree Slingshot Chest", "KF Midos Top Left Chest", "Kak Impas House Freestanding PoH"];

    pub struct End0 {
        pub name: &'static str,
        pub flow: &'static str,
        pub entry: &'static str,
        pub at: Option<String>,
    }

    pub const LATE_KINDS: [&str; 3] = ["prog_wallet_t2", "prog_strength_t2", "ammo_no_bag"];

    pub fn ends(flows: &HM<String, Flow>, r: &P) -> Vec<End0> {
        let mut out: Vec<End0> = vec![
            End0 { name: "chest small", flow: "Dm_SY_TreasureboxSmall", entry: "Success_", at: None },
            End0 { name: "chest big", flow: "Dm_SY_Treasurebox", entry: "Success_", at: None },
            End0 { name: "ground pickup", flow: "Dm_SY_Get", entry: "Dm_SY_Get", at: None },
            End0 { name: "ground pickup without player", flow: "Dm_SY_Get_WithoutPlayer", entry: "Dm_SY_Get_WithoutPlayer", at: None },
            End0 { name: "scrub sale 430", flow: "Dm_SY_GetInEvent", entry: "", at: Some("Event430".to_string()) },
            End0 { name: "scrub sale 442", flow: "Dm_SY_GetInEvent", entry: "", at: Some("Event442".to_string()) },
            End0 { name: "story give 124", flow: "Dm_SY_GetInEvent", entry: "", at: Some("Event124".to_string()) },
            End0 { name: "ap mailbox", flow: "Dm_SY_GetInEvent", entry: crate::ap::mailbox::GIVE_ENTRY, at: None },
            End0 { name: "shop bottle goods 171", flow: "DisplayShop", entry: "", at: Some("Event171".to_string()) },
        ];
        let shop: Option<Flow> = flows.get("DisplayShop").cloned().or_else(|| {
            let mut s: Sim = sim(r, HM::new()).ok()?;
            let i: usize = s.flow_id("DisplayShop").ok()??;
            Some((*s.flows[i]).clone())
        });
        if let Some(f) = shop {
            for e in &f.events {
                if let crate::bfevfl::Kind::Action { actor, act, .. } = &e.kind
                    && f.actors.get(usize::from(*actor)).and_then(|a| a.actions.get(usize::from(*act))).is_some_and(|n| n == "EventTriggerGetItemAtShop")
                {
                    out.push(End0 { name: "shop get", flow: "DisplayShop", entry: "", at: Some(e.name.clone()) });
                }
            }
        }
        out
    }

    pub fn end_start(r: &P, flows: &HM<String, Flow>, e: &End0, k: &Kind, sd: &crate::slice::data::Data) -> Result<Start, String> {
        let flow: Flow = match flows.get(e.flow) {
            Some(f) => f.clone(),
            None => {
                let mut s: Sim = sim(r, HM::new()).map_err(|x| x.to_string())?;
                let i: usize = s.flow_id(e.flow).map_err(|x| x.to_string())?.ok_or_else(|| format!("no flow {}", e.flow))?;
                (*s.flows[i]).clone()
            }
        };
        if e.flow == "Dm_SY_GetInEvent" && LATE_KINDS.contains(&k.label) {
            return Err("the caller picks the tier or checks the bag before this event (story_skip::item_get, scrubs_b, ap::mailbox, flow_locations::merge)".to_string());
        }
        let has = |n: &str| flow.entries.iter().any(|x| x.name == n);
        let actor: String = match k.want.first() {
            Some(_) if k.label.starts_with("prog_") || k.label == "magic_meter" => k.fam[0].clone(),
            _ => sd.item(k.item).and_then(|i| i.actor.clone()).unwrap_or_default(),
        };
        if actor.is_empty() {
            return Err(if k.label == "ice_trap" { "frost hands a stand-in actor and springs the trap from a map trigger, so no generic get flow carries an Ice Trap actor".to_string() } else { format!("{} has no actor to hand a generic get", k.item) });
        }
        let mut entry: String = e.entry.to_string();
        if e.flow.starts_with("Dm_SY_Treasurebox") {
            if let Some(f) = crate::progressive::FAMILIES.iter().find(|f| f.1.contains(&actor.as_str())) {
                let n: String = crate::progressive::entry_name(f.0);
                if has(&n) {
                    entry = n;
                }
            }
            let g: String = crate::progressive::entry_name(&crate::progressive::guard_family(&actor));
            if has(&g) {
                entry = g;
            }
        }
        if entry.is_empty() {
            entry = flow.entries.first().map(|x| x.name.clone()).ok_or("flow has no entry")?;
        }
        if !has(&entry) {
            return Err(format!("{} has no entry {entry}; entries: {}", e.flow, flow.entries.iter().map(|x| x.name.as_str()).collect::<Vec<&str>>().join(", ")));
        }
        let args: Vec<(String, String)> = ["ActorName", "ContentName", "Item", "Actor"].iter().map(|n| (n.to_string(), actor.clone())).collect();
        let ventry: Option<String> = if e.flow.starts_with("Dm_SY_Treasurebox") && entry != e.entry { Some(e.entry.to_string()) } else { None };
        Ok(Start { flow: e.flow.to_string(), entry, at: e.at.clone(), args, vflow: None, ventry })
    }

    fn end_part(part: usize) {
        let Some(r) = root() else { return };
        let t0: Instant = Instant::now();
        let c: Ctx = ctx_for(false);
        let ck: Ctx = ctx_for(true);
        let ks: Vec<Kind> = kinds().into_iter().filter(|k| kinds_only().is_none_or(|o| o.iter().any(|x| x == k.label))).collect();
        let mut rows: Vec<Row> = Vec::new();
        for k in ks.iter().skip(part).step_by(END_PARTS) {
            let keys: bool = credit_of(k.label).is_some();
            let cc: &Ctx = if keys { &ck } else { &c };
            let spots: Vec<&str> = END_SPOTS.iter().copied().filter(|s| refused(cc, k.item, s).is_none()).collect();
            let built: Result<Built, String> = build_with(&r, placements(&spots, k), &format!("e{part}"), keys);
            let flows: HM<String, Flow> = match &built {
                Ok(b) => b.flows.clone(),
                Err(e) => {
                    rows.push(Row { loc: "generic ends".to_string(), cat: "get_end".to_string(), kind: k.label.to_string(), entry: "-".to_string(), res: unbuilt(&e), note: e.clone(), faults: Vec::new() });
                    continue;
                }
            };
            for e in ends(&flows, &r) {
                let row = |entry: String, res: Res, note: String, faults: Vec<String>| Row { loc: e.name.to_string(), cat: "get_end".to_string(), kind: k.label.to_string(), entry, res, note, faults };
                let st0: Start = match end_start(&r, &flows, &e, k, &c.sd) {
                    Ok(s) => s,
                    Err(x) => {
                        rows.push(row(format!("{}:{}", e.flow, e.entry), Res::NoScene, x, Vec::new()));
                        continue;
                    }
                };
                let w: Want = Want { kind: k, vanilla: Vec::new(), own_flags: Vec::new(), bound: Vec::new(), revisit: false, pins: Vec::new(), vcall: None, loc: e.name.to_string(), end: true, cogrant: false };
                let (res, note, faults): (Res, String, Vec<String>) = check(&r, &flows, &st0, &w);
                rows.push(row(format!("{} {}", st0.name(), st0.args[0].1), res, format!("placed at {spots:?}; {note}"), faults));
            }
        }
        eprintln!("end part {part}: {:.1}s", t0.elapsed().as_secs_f32());
        report(&format!("ends{part:02}"), &rows);
    }

    pub const END_PARTS: usize = 6;

    parts!(
        end_part,
        giver_matrix_ends_part_1 = 0,
        giver_matrix_ends_part_2 = 1,
        giver_matrix_ends_part_3 = 2,
        giver_matrix_ends_part_4 = 3,
        giver_matrix_ends_part_5 = 4,
        giver_matrix_ends_part_6 = 5,
    );

    fn kind_of(label: &str) -> Kind {
        kinds().into_iter().find(|k| k.label == label).unwrap()
    }

    fn one_cell(r: &P, loc: &str, label: &str, tag: &str) -> (Built, Vec<Row>) {
        let d: crate::flow_locations::Data = crate::flow_locations::Data::load().unwrap();
        let l: &crate::flow_locations::Loc = d.locs.iter().find(|l| l.name == loc).unwrap();
        let k: Kind = kind_of(label);
        let b: Built = build_with(r, placements(&[loc], &k), tag, credit_of(label).is_some()).unwrap();
        let rows: Vec<Row> = cell(r, l, &k, &b);
        (b, rows)
    }

    fn end_row(r: &P, name: &str, label: &str) -> (Res, String) {
        let flows: HM<String, Flow> = HM::new();
        let e: End0 = ends(&flows, r).into_iter().find(|e| e.name == name).unwrap();
        let k: Kind = kind_of(label);
        let sd: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let s: Start = match end_start(r, &flows, &e, &k, &sd) {
            Ok(s) => s,
            Err(x) => return (Res::NoScene, x),
        };
        let (res, note, _): (Res, String, Vec<String>) = check(r, &flows, &s, &Want { kind: &k, vanilla: Vec::new(), own_flags: Vec::new(), bound: Vec::new(), revisit: false, pins: Vec::new(), vcall: None, loc: name.to_string(), end: true, cogrant: false });
        (res, note)
    }

    #[test]
    fn giver_matrix_rule_trade_spot_replaces_its_gift() {
        let Some(r) = root() else { return };
        let (_, rows) = one_cell(&r, "DMT Trade Broken Sword", "prog_wallet_t1", "rule_trade");
        assert_eq!(verdict(&rows), Res::Pass, "{rows:?}");
    }

    #[test]
    fn giver_matrix_rule_dungeon_items_count_by_their_credit() {
        let Some(r) = root() else { return };
        let (b, rows) = one_cell(&r, "Market Potion Shop Free Bottle", "small_key", "rule_key");
        assert_eq!(verdict(&rows), Res::Pass, "{rows:?}");
        let y: crate::byml::Byml = b.pouch.unwrap();
        for k in ["small_key", "boss_key", "map", "compass"] {
            let x: crate::byml::Node = crate::pickup_pack::rows::find(&y, &kind_of(k).fam[0]).unwrap().clone();
            assert_eq!(x.get(crate::pickup_pack::rows::DEAL).and_then(|v| v.as_str()), Some(crate::pickup_pack::rows::QUIET_DEAL), "{k}");
            assert!(x.get(crate::pickup_pack::rows::STOCK).is_none(), "{k}");
        }
    }

    #[test]
    fn giver_matrix_rule_end_needs_a_vanilla_give() {
        let Some(r) = root() else { return };
        for e in ["ground pickup", "ground pickup without player", "shop bottle goods 171", "shop get"] {
            assert_eq!(end_row(&r, e, "ordinary").0, Res::NoScene, "{e}");
        }
        for e in ["chest small", "chest big", "scrub sale 430", "story give 124", "ap mailbox"] {
            assert_eq!(end_row(&r, e, "ordinary").0, Res::Pass, "{e}");
        }
    }

    #[test]
    fn giver_matrix_rule_ends_after_the_tier_choice_have_no_scene() {
        let Some(r) = root() else { return };
        for e in ["scrub sale 430", "story give 124", "ap mailbox"] {
            for k in LATE_KINDS {
                assert_eq!(end_row(&r, e, k).0, Res::NoScene, "{e} {k}");
            }
            assert_eq!(end_row(&r, e, "prog_wallet_t1").0, Res::Pass, "{e}");
        }
    }

    #[test]
    fn giver_matrix_rule_chest_ammo_starts_at_the_bag_check() {
        let Some(r) = root() else { return };
        let k: Kind = kind_of("ammo_no_bag");
        let b: Built = build_with(&r, placements(&END_SPOTS[..2], &k), "rule_chest", false).unwrap();
        let sd: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let es: Vec<End0> = ends(&b.flows, &r);
        for n in ["chest small", "chest big"] {
            let s: Start = end_start(&r, &b.flows, es.iter().find(|e| e.name == n).unwrap(), &k, &sd).unwrap();
            assert!(s.entry != "Success_", "{n}");
            let (res, note, _): (Res, String, Vec<String>) = check(&r, &b.flows, &s, &Want { kind: &k, vanilla: Vec::new(), own_flags: Vec::new(), bound: Vec::new(), revisit: false, pins: Vec::new(), vcall: None, loc: n.to_string(), end: true, cogrant: false });
            assert_eq!(res, Res::Pass, "{n}: {note}");
        }
    }

    #[test]
    fn giver_matrix_rule_no_end_is_a_bottle_push() {
        let Some(r) = root() else { return };
        let mut s: Sim = sim(&r, HM::new()).unwrap();
        for e in ends(&HM::new(), &r) {
            let Some(at) = &e.at else { continue };
            let i: usize = s.flow_id(e.flow).unwrap().unwrap();
            let f: Flow = (*s.flows[i]).clone();
            let ev: &crate::bfevfl::Event = f.events.iter().find(|x| x.name == *at).unwrap();
            if let crate::bfevfl::Kind::Action { actor, act, .. } = &ev.kind {
                assert!(f.actors[usize::from(*actor)].actions[usize::from(*act)] != "EventTriggerPushToEmptyBottle", "{} {at}", e.name);
            }
        }
    }

    #[test]
    fn giver_matrix_rule_bottle_push_counts_the_content() {
        let Some(r) = root() else { return };
        for (n, want) in [(10, "Item_Bottle_Milk"), (0, "Item_Bottle_RedPotion"), (2, "Item_Bottle_BluePotion")] {
            let mut s: Sim = free_sim(&r, HM::new(), "Dm_SY_GetInEvent");
            let sc: Scene = Scene { flow: "Dm_SY_GetInEvent".to_string(), entry: "GetInEventInBottle".to_string(), set: Vec::new(), own: Vec::new() };
            let st: State = state(&mut s, &sc).unwrap();
            let mut env: Env = Env::new();
            env.insert("ActorName".to_string(), crate::bfevfl::Val::Str("Item_HoverBoot".to_string()));
            env.insert("BottleItem".to_string(), crate::bfevfl::Val::Int(n));
            let m: Mach = s.start(&sc.flow, &sc.entry, st, env).unwrap();
            let done: Vec<Fin> = s.explore(m).into_iter().filter(|f| f.end == End::Done).collect();
            assert!(!done.is_empty() && done.iter().any(|f| granted(f, &crate::flow_sim::act::pushed(want)) == 1), "{want}: {:?}", done.iter().map(gifts).collect::<Vec<String>>());
            assert!(done.iter().all(|f| granted(f, "Item_HoverBoot") == 0 && granted(f, want) == 0), "{want}");
        }
    }

    #[test]
    fn giver_matrix_rule_held_up_song_counts_by_its_pickup_actor() {
        let Some(r) = root() else { return };
        let (_, rows) = one_cell(&r, "Market Lost Dog", "song", "rule_song");
        assert_eq!(verdict(&rows), Res::Pass, "{rows:?}");
    }

    #[test]
    fn giver_matrix_rule_item_at_home_counts() {
        let Some(r) = root() else { return };
        let (_, rows) = one_cell(&r, "Market Lost Dog", "heart_piece", "rule_home");
        assert_eq!(verdict(&rows), Res::Pass, "{rows:?}");
    }

    #[test]
    fn giver_matrix_rule_broken_paths_compare_by_place() {
        let Some(r) = root() else { return };
        let (_, rows) = one_cell(&r, "Graveyard Dampe Gravedigging Tour", "ordinary", "rule_stops");
        assert_eq!(verdict(&rows), Res::Pass, "{rows:?}");
    }

    #[test]
    fn giver_matrix_rule_frogs_storms_spot_is_not_the_bug_game() {
        let Some(r) = root() else { return };
        let (_, rows) = one_cell(&r, "ZR Frogs Ocarina Game", "ordinary", "rule_frogs");
        assert_eq!(verdict(&rows), Res::Pass, "{rows:?}");
    }

    #[test]
    fn giver_matrix_rule_consolation_prize_is_vanillas() {
        let Some(r) = root() else { return };
        for (loc, kind) in [("Kak Anju as Child", "rupees"), ("Market Bombchu Bowling First Prize", "heart_piece")] {
            let (_, rows): (Built, Vec<Row>) = one_cell(&r, loc, kind, "rule_consolation");
            assert!(rows.iter().any(|x| x.res == Res::Pass) && rows.iter().all(|x| x.res != Res::Fail), "{loc}: {:?}", rows.iter().map(|x| x.note.clone()).collect::<Vec<String>>());
        }
    }

    #[test]
    fn giver_matrix_rule_fountain_visit_sets_meet_first() {
        let Some(r) = root() else { return };
        let (_, rows): (Built, Vec<Row>) = one_cell(&r, "DMT Great Fairy Reward", "ordinary", "rule_fountain");
        assert!(rows.len() > 1 && rows.iter().all(|x| x.res == Res::Pass), "{:?}", rows.iter().map(|x| x.note.clone()).collect::<Vec<String>>());
    }

    #[test]
    fn giver_matrix_rule_frog_song_ocarina_repeat_is_seen() {
        let Some(r) = root() else { return };
        let (_, rows): (Built, Vec<Row>) = one_cell(&r, "ZR Frogs Eponas Song", "prog_ocarina_t1", "rule_frog_ocarina");
        assert!(rows.iter().any(|x| x.note.contains("a return visit grants it again")), "{:?}", rows.iter().map(|x| x.note.clone()).collect::<Vec<String>>());
    }

    #[test]
    fn giver_matrix_rule_rupees_are_told_from_the_neighbours() {
        let Some(r) = root() else { return };
        for loc in ["ZR Frogs Eponas Song", "ZR Frogs Ocarina Game", "Market Bombchu Bowling First Prize", "LH Child Fishing"] {
            let (_, rows): (Built, Vec<Row>) = one_cell(&r, loc, "rupees", "rule_rupees");
            assert_eq!(verdict(&rows), Res::Pass, "{loc}: {rows:?}");
        }
    }

    #[test]
    fn giver_matrix_rule_anju_holds_no_later_trade_item() {
        let Some(r) = root() else { return };
        let (_, rows): (Built, Vec<Row>) = one_cell(&r, "Kak Anju as Adult", "ordinary", "rule_anju");
        assert!(!rows.is_empty() && rows.iter().all(|x| x.res == Res::Pass), "{rows:?}");
    }

    #[test]
    fn giver_matrix_rule_fixed_spot_gives_its_own_tier() {
        let Some(r) = root() else { return };
        let d: crate::flow_locations::Data = crate::flow_locations::Data::load().unwrap();
        for (loc, kind, want) in [("Song from Windmill", "prog_strength_t1", "Item_Gauntlet_Silver"), ("Song from Impa", "prog_strength_t2", "Item_Gauntlet_Goron")] {
            let (mut b, rows): (Built, Vec<Row>) = one_cell(&r, loc, kind, "rule_fixed");
            assert_eq!(b.fixed.get(loc).map(|x| x.1.as_str()), Some(want), "{loc}");
            assert_eq!(verdict(&rows), Res::Pass, "{loc}: {rows:?}");
            let (f, _): (&'static str, String) = b.fixed[loc].clone();
            let other: String = crate::progressive::tiers(f).unwrap().iter().find(|t| **t != want).unwrap().to_string();
            b.fixed.insert(loc.to_string(), (f, other));
            let l: &crate::flow_locations::Loc = d.locs.iter().find(|l| l.name == loc).unwrap();
            assert_eq!(verdict(&cell(&r, l, &kind_of(kind), &b)), Res::Fail, "{loc}: a tier the flow does not give must fail");
        }
        let k: Kind = kind_of("prog_ocarina_t1");
        let e: String = build_with(&r, placements(&["Sheik in Kakariko"], &k), "rule_fixed_ocarina", false).err().unwrap();
        assert!(e.contains("out of upgrade tier order") && unbuilt(&e) == Res::NotBuildable, "{e}");
    }

    #[test]
    fn giver_matrix_rule_io_error_is_its_own_result() {
        assert_eq!(unbuilt("build: io: Access is denied. (os error 5)"), Res::IoError);
        assert_eq!(unbuilt("build: io: The process cannot access the file. (os error 32)"), Res::IoError);
        assert_eq!(unbuilt("placement rules refuse X at Y"), Res::NotBuildable);
        let x = |res: Res| -> Row { Row { loc: "l".to_string(), cat: "c".to_string(), kind: "k".to_string(), entry: "e".to_string(), res, note: String::new(), faults: Vec::new() } };
        assert_eq!(verdict(&[x(Res::NotBuildable), x(Res::IoError), x(Res::Pass)]), Res::IoError);
        assert_eq!(bad(&[x(Res::IoError), x(Res::NotBuildable), x(Res::Pass)]).len(), 1);
    }

    #[test]
    fn giver_matrix_rule_known_names_real_rows_once() {
        let d: crate::flow_locations::Data = crate::flow_locations::Data::load().unwrap();
        let cs: Vec<(&str, &str)> = known_cells();
        assert_eq!(cs.len(), cs.iter().collect::<BS<_>>().len(), "a row is in KNOWN twice");
        for (loc, kind) in &cs {
            assert!(d.locs.iter().any(|l| l.name == *loc), "no location {loc}");
            assert!(kinds().iter().any(|k| k.label == *kind), "no kind {kind}");
        }
        for k in KNOWN {
            assert!(!k.words.is_empty() && k.words.iter().all(|w| !w.is_empty()), "{}: no words", k.why);
            assert!(k.why.contains("report") && k.why.contains(" 2026-") && !k.why.to_lowercase().contains("unread"), "{}: no reason", k.why);
        }
    }

    #[test]
    fn giver_matrix_rule_run_must_match_known() {
        let x = |loc: &str, kind: &str, res: Res, faults: &[&str]| -> Row { Row { loc: loc.to_string(), cat: "c".to_string(), kind: kind.to_string(), entry: "e".to_string(), res, note: faults.join("; "), faults: faults.iter().map(|f| f.to_string()).collect() } };
        let again: &str = "2 paths grant it more than once (most 2: )";
        let more: &str = "3 paths grant it more than once (most 2: )";
        let bug: &str = "ZR Frogs Bug Game";
        assert!(bad(&[x(bug, "small_key", Res::Fail, &[again]), x(bug, "small_key", Res::Fail, &[more, again]), x(bug, "ordinary", Res::Pass, &[])]).is_empty());
        for (r, w) in [
            (x(bug, "ordinary", Res::Fail, &[again]), "FAIL, not in KNOWN"),
            (x("Nowhere", "small_key", Res::Fail, &[again]), "FAIL, not in KNOWN"),
            (x(bug, "small_key", Res::Fail, &["another fault"]), "FAIL, also with a fault KNOWN doesn't name"),
            (x(bug, "small_key", Res::Fail, &[again, "no Done path grants [\"Item_Dungeon_SmallKey\"] once; done gifts: []"]), "FAIL, also with a fault KNOWN doesn't name"),
            (x(bug, "small_key", Res::Fail, &[]), "FAIL, with no fault KNOWN names"),
            (x(bug, "small_key", Res::Pass, &[]), "PASS, in KNOWN"),
            (x(bug, "small_key", Res::NoScene, &[]), "NO SCENE, in KNOWN"),
            (x(bug, "small_key", Res::NotBuildable, &[]), "NOT BUILDABLE, in KNOWN"),
            (x(bug, "small_key", Res::IoError, &[]), "IO ERROR"),
        ] {
            let b: Vec<String> = bad(std::slice::from_ref(&r));
            assert!(b.len() == 1 && b[0].starts_with(w), "{w}: {b:?}");
        }
    }

    #[test]
    fn giver_matrix_rule_missing_game_files_fail_when_a_variable_is_set() {
        let none: PB = std::env::temp_dir().join(format!("ootrr_matrix_no_romfs_{}", std::process::id()));
        assert_eq!(root_of(none.clone(), false), None);
        let hit: Result<Option<PB>, Box<dyn std::any::Any + Send>> = std::panic::catch_unwind(|| root_of(std::env::temp_dir().join("ootrr_matrix_no_romfs"), true));
        assert!(hit.is_err(), "game files missing with OOTRR_MATRIX_RESULT or OOTRR_MATRIX_NIGHTLY set must fail");
        let d: PB = std::env::temp_dir().join(format!("ootrr_matrix_romfs_{}", std::process::id()));
        std::fs::create_dir_all(d.join("Event/EventFlow")).unwrap();
        assert_eq!(root_of(d.clone(), true), Some(d.clone()));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn giver_matrix_rule_frog_song_credit_is_once() {
        let Some(r) = root() else { return };
        let (_, rows): (Built, Vec<Row>) = one_cell(&r, "ZR Frogs Eponas Song", "small_key", "rule_frog_key");
        assert_eq!(verdict(&rows), Res::Pass, "{rows:?}");
    }

    #[test]
    fn giver_matrix_rule_potion_shop_home_bottle_is_seen() {
        let Some(r) = root() else { return };
        let (_, rows): (Built, Vec<Row>) = one_cell(&r, "Market Potion Shop Red Potion", "bottle_red_potion", "rule_potion_home");
        assert!(rows.iter().any(|x| x.res == Res::Fail && x.note.contains("push Item_Bottle_RedPotion=1")), "{rows:?}");
    }

    #[test]
    fn giver_matrix_rule_every_item_has_a_row_or_a_reason() {
        let items: Vec<crate::slice::data::Item> = crate::slice::data::parse_items(crate::slice::data::ITEMS_JSON).unwrap();
        let rows: BS<&str> = kinds().iter().map(|k| k.item).collect();
        let left: Vec<&str> = crate::flow_extra::matrix_left_out::LEFT_OUT.iter().flat_map(|(_, v)| v.iter().copied()).collect();
        let once: BS<&str> = left.iter().copied().collect();
        assert_eq!(once.len(), left.len(), "an item is left out twice");
        let names: BS<&str> = items.iter().map(|i| i.name.as_str()).collect();
        let none = |known: &BS<&str>| -> Vec<String> { names.iter().filter(|n| !rows.contains(**n) && !known.contains(**n)).map(|n| n.to_string()).collect() };
        assert!(none(&once).is_empty(), "no row and no reason: {:?}", none(&once));
        let less: BS<&str> = once.iter().copied().filter(|n| *n != "Boomerang").collect();
        assert_eq!(none(&less), vec!["Boomerang".to_string()], "an item with no reason must be found");
        let both: Vec<&&str> = once.iter().filter(|n| rows.contains(**n) || !names.contains(**n)).collect();
        assert!(both.is_empty(), "left out, but has a row or is no item: {both:?}");
        assert!(crate::flow_extra::matrix_left_out::LEFT_OUT.iter().all(|(w, v)| !w.is_empty() && !v.is_empty()));
    }

    #[test]
    fn giver_matrix_probe() {
        let Some(r) = root() else { return };
        let c: Ctx = ctx_for(false);
        let ck: Ctx = ctx_for(true);
        let d: crate::flow_locations::Data = crate::flow_locations::Data::load().unwrap();
        let want: Vec<String> = std::env::var("OOTRR_MATRIX_PROBE").unwrap_or_else(|_| "GV Cow|prog_wallet_t1".to_string()).split(';').map(|s| s.to_string()).collect();
        for w in want {
            let (loc, kind): (&str, &str) = w.split_once('|').unwrap();
            let l: &crate::flow_locations::Loc = d.locs.iter().find(|l| l.name == loc).unwrap();
            let k: Kind = kinds().into_iter().find(|k| k.label == kind).unwrap();
            let t: Instant = Instant::now();
            for x in group_cells(&r, if credit_of(k.label).is_some() { &ck } else { &c }, &[l], &k, "probe") {
                eprintln!("probe row {} x {} @ {}: {} {}", x.loc, x.kind, x.entry, x.res.text(), x.note);
            }
            eprintln!("probe cell {:.1}s", t.elapsed().as_secs_f32());
        }
    }
}
