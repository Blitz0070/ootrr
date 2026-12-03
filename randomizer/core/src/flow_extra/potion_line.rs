use std::path::{Path as P, PathBuf as PB};

use crate::bfevfl::{Bf, Val};
use crate::error::{Error as E, Res};
use crate::msbt::{self, Msbt};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const FLOW: &str = "Npc_Hylia_020_Shop_Child.bfevfl";
pub const FILE: &str = "EventFlowMsg/Npc_Hylia_020_Shop_Child";
pub const LABEL: &str = "OOTRR_NeedBottle";
pub const TEXT: &str = "{3.0:040000}Do come back with an {0.3:0000}empty bottle{0.3:ffff}, good sir!\n{5.1}I can't open my splendid shop without one.";

pub fn id() -> String {
    format!("{FILE}:{LABEL}")
}

pub fn speaks(b: &Bf) -> bool {
    let v: Val = Val::Str(id());
    b.flows.iter().flat_map(|f| f.events.iter()).any(|e| e.kind.params().and_then(|c| c.get("MessageId")) == Some(&v))
}

pub fn text_file(raw: &[u8]) -> Res<Vec<u8>> {
    let f: String = format!("{FILE}.msbt");
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let e: &Entry = sarc::get(&es, &f).ok_or_else(|| E::Msg(format!("the language archive has no {f}")))?;
    let mut m: Msbt = msbt::parse(&e.data)?;
    m.put_markup(LABEL, TEXT)?;
    sarc::set(&mut es, &f, m.write()?);
    sarc::write(&es)
}

pub fn stage_text(rf: &mut Romfs, work: &P, more: &mut Vec<Out>) -> Res<()> {
    let p: PB = work.join(crate::flow_locations::path_of(FLOW));
    if !p.is_file() {
        return Ok(());
    }
    let b: Bf = Bf::parse(&rf.zs.decompress(&std::fs::read(p)?)?)?;
    if !speaks(&b) {
        return Ok(());
    }
    for l in crate::hints::languages(rf)? {
        crate::dungeon_grant::merge(rf, more, &l, text_file)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::{Event, Flow, Kind};
    use crate::npc_hints::{LINES, WIDTH};
    use crate::slice::data::Data;
    use crate::slice::edit::{build_for, Built};
    use crate::slice::generate::{generate_data, GenOpts, Generated};

    const OLD: &str = "EventFlowMsg/RestrictedDoor:RestrictedDoor_Market_12";

    fn game() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Romfs::open(&p).ok()
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn file(raw: &[u8]) -> Msbt {
        msbt::parse(&sarc::get(&sarc::parse(raw).unwrap(), &format!("{FILE}.msbt")).unwrap().data).unwrap()
    }

    fn says(f: &Flow, id: &str) -> Vec<String> {
        let v: Val = Val::Str(id.to_string());
        f.events.iter().filter(|e| e.kind.params().and_then(|c| c.get("MessageId")) == Some(&v)).map(|e| e.name.clone()).collect()
    }

    fn cases(f: &Flow, name: &str) -> Vec<(u32, u16)> {
        let e: &Event = f.events.iter().find(|e| e.name == name).unwrap();
        let Kind::Switch { cases, .. } = &e.kind else { panic!("{name} is not a switch") };
        cases.iter().map(|c| (c.val, c.ev)).collect()
    }

    fn built(on: bool, item: &str) -> Option<(Flow, Vec<(String, Msbt)>)> {
        let mut rf: Romfs = game()?;
        let d: Data = Data::load().unwrap();
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        s.set("shuffle_rewards", crate::settings::Value::s("supported")).unwrap();
        s.set(crate::flow_extra::potion::SETTING, crate::settings::Value::Bool(on)).unwrap();
        let plando: Vec<crate::slice::plando::Entry> = if on { vec![crate::slice::plando::parse(&format!("{}={item}", crate::flow_extra::potion::BOTTLE)).unwrap()] } else { Vec::new() };
        let g: Generated = generate_data(&d, &s, "potion line", &GenOpts { plando, ..GenOpts::default() }).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/potion_line_{on}_{}", item.replace(' ', "_")));
        let _ = std::fs::remove_dir_all(&load);
        let b: Built = build_for(&g.seed_file, &ootrr_game::test_romfs::path(), &load, "ootrr-potion-line", crate::modpack::Host::Eden).unwrap();
        let root: PB = b.root.join("romfs");
        let path: String = crate::flow_locations::path_of(FLOW);
        let z: Vec<u8> = std::fs::read(root.join(&path)).or_else(|_| rf.read(&path)).unwrap();
        let flow: Flow = Bf::parse(&rf.zs.decompress(&z).unwrap()).unwrap().flows.remove(0);
        let mut langs: Vec<(String, Msbt)> = Vec::new();
        for l in crate::hints::languages(&rf).unwrap() {
            let z: Vec<u8> = std::fs::read(root.join(&l)).or_else(|_| rf.read(&l)).unwrap();
            langs.push((l, file(&rf.zs.decompress(&z).unwrap())));
        }
        let _ = std::fs::remove_dir_all(&load);
        Some((flow, langs))
    }

    #[test]
    fn the_line_fits_one_box() {
        let t: Vec<msbt::Tok> = msbt::from_markup(TEXT).unwrap();
        let s: String = t.iter().filter_map(|x| if let msbt::Tok::Text(x) = x { Some(x.as_str()) } else { None }).collect();
        assert!(s.lines().count() <= LINES, "{s}");
        assert!(s.lines().all(|l| l.chars().count() <= WIDTH), "{s}");
        assert!(s.contains("empty bottle"), "{s}");
    }

    #[test]
    fn every_language_archive_gets_the_line_and_keeps_every_other_text() {
        let Some(mut rf) = game() else { return };
        let ls: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert!(!ls.is_empty());
        for l in &ls {
            let raw: Vec<u8> = rf.read_zs(l).unwrap();
            let out: Vec<u8> = text_file(&raw).unwrap();
            let (a, b): (Msbt, Msbt) = (file(&raw), file(&out));
            assert!(a.find(LABEL).is_none(), "{l}");
            assert_eq!(msbt::to_markup(&b.text(LABEL).unwrap()), TEXT, "{l}");
            for (n, _) in a.names() {
                assert_eq!(a.raw(n), b.raw(n), "{l} {n}");
            }
            let (x, y): (Vec<Entry>, Vec<Entry>) = (sarc::parse(&raw).unwrap(), sarc::parse(&out).unwrap());
            assert_eq!(x.len(), y.len(), "{l}");
            for (p, q) in x.iter().zip(&y).filter(|(p, _)| p.name != format!("{FILE}.msbt")) {
                assert!(p.name == q.name && p.data == q.data, "{l} {}", p.name);
            }
            assert_eq!(text_file(&out).unwrap(), out, "{l}");
        }
    }

    #[test]
    fn a_built_mod_asks_for_the_bottle_and_leaves_the_opening_hours_line_to_the_door() {
        let Some(mut rf) = game() else { return };
        let van: Flow = Bf::parse(&rf.read_zs(&crate::flow_locations::path_of(FLOW)).unwrap()).unwrap().flows.remove(0);
        assert_eq!(says(&van, OLD), vec!["Event87"]);
        let (f, langs): (Flow, Vec<(String, Msbt)>) = built(true, "Hover Boots").unwrap();
        assert_eq!(says(&f, &id()), vec!["Event28"]);
        assert_eq!(says(&f, OLD), vec!["Event87"]);
        assert_eq!(cases(&f, "Event33"), vec![(0, 53), (1, 11)]);
        assert_eq!(cases(&f, "Event8"), cases(&van, "Event8"));
        let at = |f: &Flow, n: &str| f.events.iter().find(|e| e.name == n).cloned();
        assert_eq!(at(&f, "Event87"), at(&van, "Event87"));
        assert!(langs.len() > 1);
        for (l, m) in &langs {
            assert_eq!(msbt::to_markup(&m.text(LABEL).unwrap()), TEXT, "{l}");
        }
    }

    #[test]
    fn without_the_shuffle_or_with_the_bottle_at_home_nothing_is_added() {
        if game().is_none() {
            return;
        }
        for (on, item) in [(false, ""), (true, "Bottle")] {
            let (f, langs): (Flow, Vec<(String, Msbt)>) = built(on, item).unwrap();
            assert!(says(&f, &id()).is_empty(), "{on} {item}");
            assert!(langs.iter().all(|(_, m)| m.find(LABEL).is_none()), "{on} {item}");
            assert_eq!(cases(&f, "Event33"), vec![(0, 53), (1, 15)], "{on} {item}");
        }
    }
}
