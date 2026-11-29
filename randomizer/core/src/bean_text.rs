use crate::error::{Error as E, Res};
use crate::msbt::{self, Msbt};
use crate::open_world::skips::BEAN_SALESMAN;
use crate::romfs::Romfs;
use crate::sarc;
use crate::scrub_prices::PRICE_TAG;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::staging::Out;

pub const MSG_FILE: &str = "EventFlowMsg/Npc_Hylia_047_Child.msbt";
pub const BEAN_ACTOR: &str = "Item_MagicBean";
const PRICE: &str = "$price";
const KEPT: [&str; 4] = ["{0.2:", "{0.3:0100}", "{3.0:", "{4.0:"];

pub const LINES: [(&str, &str); 23] = [
    ("Balloon_00", "Psst! Wanna deal?"),
    ("0000", "What is it?"),
    ("0001", "I'll buy it!"),
    ("Talk_09", "Hey...{5.1} I got somethin' good..."),
    ("Talk_09_01", "Curious, ain't ya?{5.0} It can be yours for...{5.1}\n{0.3:0000}$price rupees{0.3:ffff}.{5.0} Kyahaha!"),
    ("Talk_09_02", "Still got that one secret item...{5.1}\nIt'll set ya back...{5.1} {0.3:0000}$price rupees{0.3:ffff}.{5.0} Kyahaha!"),
    ("Talk_11", "Not enough rupees, boss.{5.0}\nNo deal."),
    ("Talk_28", "Much obliged!{5.1} Here ya go."),
    ("Talk_12", "Go on, give it a try!"),
    ("Talk_105", "That was the last thing I had to sell.{5.1}\nMake good use of it...{5.0} Kyahaha!"),
    ("Talk_21", "Real nice spot out here, ain't it?"),
    ("Talk_22", "Come see me by the river anytime...{5.0}\nKyahaha!"),
    ("Talk_23", "That'd be tellin'!{5.1} Ya only find out\nonce ya pay."),
    ("Talk_20", "No peekin', boss.{5.1} Hand over the rupees\nand see for yerself."),
    ("Talk_24", "That'd be tellin'...{5.1} Could be somethin'\nreal good.{5.0} Kyahaha!"),
    ("Talk_25", "Why don't ya buy it and find out?"),
    ("Talk_13", "Oh, sorry, boss...{5.0}\nI got nothin' left to sell."),
    ("Talk_14", "I got nothin' left to sell."),
    ("Talk_17", "Nothin' left."),
    ("Talk_26", "...{5.1}Huh?{5.1} My snack?{5.1}\nThat ain't for sale!"),
    ("Mask_05", "This stuff costs me next to nothin',\nand nobody else sells it...{5.1} Easy money..."),
    ("TerrorSword_02", "Hands off my goods!"),
    ("TerrorFire_02", "My goods, my goods!"),
];

pub fn hidden(d: &Data, seed: &SeedFile) -> bool {
    seed.placements.get(BEAN_SALESMAN).is_some_and(|n| d.item(n).and_then(|i| i.actor.as_deref()) != Some(BEAN_ACTOR))
}

fn voice(markup: &str) -> String {
    let mut out: String = String::new();
    let mut rest: &str = markup;
    while rest.starts_with('{') {
        let Some(j) = rest.find('}') else {
            break;
        };
        let code: &str = &rest[..=j];
        if KEPT.iter().any(|k| code.starts_with(k)) {
            out.push_str(code);
        }
        rest = &rest[j + 1..];
    }
    out
}

pub fn text_file(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let e: &sarc::Entry = sarc::get(&es, MSG_FILE).ok_or_else(|| E::Msg(format!("the language archive has no {MSG_FILE}")))?;
    let mut m: Msbt = msbt::parse(&e.data)?;
    for (label, line) in LINES {
        let old: String = msbt::to_markup(&m.text(label).map_err(|_| E::Msg(format!("bean seller text: {MSG_FILE} has no line {label}")))?);
        m.set_markup(label, &format!("{}{}", voice(&old), line.replace(PRICE, PRICE_TAG)))?;
    }
    sarc::set(&mut es, MSG_FILE, m.write()?);
    sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, d: &Data, seed: &SeedFile, more: &mut Vec<Out>) -> Res<()> {
    if !hidden(d, seed) {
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
    use crate::flow_sim::db::Db;
    use crate::flow_sim::load::Disk;
    use crate::flow_sim::run::{Env, Fin, Mach, Opts, RK, Sim, lines};
    use crate::flow_sim::state::{State, V};
    use crate::open_world::skips::BEAN_FLOW;
    use crate::settings::{Settings, Value};
    use crate::slice::generate::{GenOpts, Generated, generate_data};
    use std::collections::BTreeSet as BS;
    use std::fs;
    use std::path::{Path as P, PathBuf as PB};

    const BEAN_WORDS: [(&str, &[&str]); 16] = [
        ("CNzh", &["豆"]),
        ("EUde", &["bohne", "erbse"]),
        ("EUen", &["bean"]),
        ("EUes", &["judía", "habichuela"]),
        ("EUfr", &["haricot"]),
        ("EUit", &["fagiol"]),
        ("EUnl", &["bonen", "boon"]),
        ("EUpl", &["fasol"]),
        ("EUru", &["боб", "фасол"]),
        ("JPja", &["豆", "マメ", "まめ"]),
        ("KRko", &["콩"]),
        ("TWzh", &["豆"]),
        ("USen", &["bean"]),
        ("USes", &["judía", "habichuela", "frijol"]),
        ("USfr", &["haricot"]),
        ("USpt", &["feij"]),
    ];

    const NOT_IN_ONE_TALK: [&str; 26] = [
        "0000", "0001", "0002", "Talk_00_00", "Talk_14", "Talk_17", "GlassTruth", "Mask_01", "Mask_02", "Mask_03", "Mask_04", "Mask_05", "Mask_06", "Mask_07", "Mask_08", "Mask_09", "Mask_10", "Mask_101", "Mask_102",
        "Mask_103", "TerrorSword_00", "TerrorSword_01", "TerrorSword_02", "TerrorFire_00", "TerrorFire_01", "TerrorFire_02",
    ];

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn book(raw: &[u8]) -> Msbt {
        let es: Vec<sarc::Entry> = sarc::parse(raw).unwrap();
        msbt::parse(&sarc::get(&es, MSG_FILE).unwrap().data).unwrap()
    }

    fn markup(m: &Msbt, label: &str) -> String {
        msbt::to_markup(&m.text(label).unwrap())
    }

    fn shown(markup: &str) -> String {
        let mut out: String = String::new();
        let mut code: bool = false;
        for c in markup.chars() {
            match c {
                '{' => code = true,
                '}' => code = false,
                x if !code => out.push(x),
                _ => {}
            }
        }
        out
    }

    fn names_beans(lang: &str, markup: &str) -> bool {
        let words: &[&str] = BEAN_WORDS.iter().find(|(l, _)| lang.contains(l)).map(|(_, w)| *w).unwrap_or_else(|| panic!("no bean words for {lang}"));
        let t: String = shown(markup).replace('\n', " ").to_lowercase();
        words.iter().any(|w| t.contains(&w.to_lowercase()))
    }

    fn said(root: &P, over: PB) -> BS<String> {
        let mut rf: Romfs = Romfs::open(root).unwrap();
        let db: Db = Db::load(&mut rf).unwrap();
        let mut sim: Sim = Sim::new(db, Box::new(Disk::new(rf, Some(over), Vec::new())), Opts::default());
        let head: &str = "message EventFlowMsg/Npc_Hylia_047_Child:";
        let mut out: BS<String> = BS::new();
        for entry in ["Talk", "Near"] {
            for n in 0..16 {
                let set: [(&str, &str); 4] = [
                    ("Get_MagicBeans", if n & 1 == 0 { "9" } else { "10" }),
                    ("Gimmick_MagicBeanSoil_ZoraRiver", if n & 2 == 0 { "false" } else { "true" }),
                    ("Get_MagicBean_After", if n & 4 == 0 { "false" } else { "true" }),
                    ("PlayerStatus.CurrentRupee", if n & 8 == 0 { "0" } else { "99" }),
                ];
                let mut st: State = State::new();
                for (k, v) in set {
                    let h: u32 = sim.db.reg(k);
                    let x: V = sim.db.parse(h, v).unwrap();
                    st.v.insert(h, x);
                }
                sim.settle(&mut st);
                let m: Mach = sim.start(BEAN_FLOW, entry, st, Env::new()).unwrap();
                let fins: Vec<Fin> = sim.explore(m);
                for f in &fins {
                    for (k, t) in lines(&f.m.log) {
                        if k == RK::Msg
                            && let Some(rest) = t.strip_prefix(head)
                        {
                            out.insert(rest.split(' ').next().unwrap().to_string());
                        }
                    }
                }
            }
        }
        out
    }

    #[test]
    fn only_a_sale_of_something_other_than_a_bean_hides_what_he_sells() {
        let d: Data = Data::load().unwrap();
        let mut seed: SeedFile = generate_data(&d, &Settings::default(), "bean text", &GenOpts::default()).unwrap().seed_file;
        assert!(!seed.placements.contains_key(BEAN_SALESMAN) && !hidden(&d, &seed));
        for bean in crate::open_world::skips::BEAN_ITEMS {
            seed.placements.insert(BEAN_SALESMAN.to_string(), bean.to_string());
            assert!(!hidden(&d, &seed), "{bean}");
        }
        for other in ["Progressive Hookshot", "Rupees (20)", "Ice Trap", "Magic Bean Pack", "AP: Bow (Ami)"] {
            seed.placements.insert(BEAN_SALESMAN.to_string(), other.to_string());
            assert!(hidden(&d, &seed), "{other}");
        }
    }

    #[test]
    fn a_new_line_keeps_the_voice_codes_it_opens_with_and_drops_the_word_codes() {
        assert_eq!(voice("{3.0:000100}{0.3:0000}{4.0:0600}{0.0:0200}Text{5.0} more"), "{3.0:000100}{4.0:0600}");
        assert_eq!(voice("{0.3:0100}{0.2:5000}{3.0:000000}Text"), "{0.3:0100}{0.2:5000}{3.0:000000}");
        assert_eq!(voice("{201.0:00000001}Text{3.0:00}"), "");
        assert_eq!(voice("Text"), "");
    }

    #[test]
    fn every_language_gets_the_new_lines_in_the_same_voice_and_no_other_line_changes() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert_eq!(langs.len(), BEAN_WORDS.len());
        for l in &langs {
            let raw: Vec<u8> = rf.read_zs(l).unwrap();
            let out: Vec<u8> = text_file(&raw).unwrap();
            let (a, b): (Vec<sarc::Entry>, Vec<sarc::Entry>) = (sarc::parse(&raw).unwrap(), sarc::parse(&out).unwrap());
            assert_eq!(a.len(), b.len(), "{l}");
            for e in a.iter().filter(|e| e.name != MSG_FILE) {
                assert_eq!(sarc::get(&b, &e.name).map(|x| &x.data), Some(&e.data), "{l} {}", e.name);
            }
            let (old, new): (Msbt, Msbt) = (book(&raw), book(&out));
            assert_eq!(old.names(), new.names(), "{l}");
            for (label, _) in old.names() {
                let (x, y): (String, String) = (markup(&old, label), markup(&new, label));
                if !LINES.iter().any(|(k, _)| *k == label) {
                    assert_eq!(x, y, "{l} {label}");
                    continue;
                }
                assert_ne!(x, y, "{l} {label}");
                assert!(y.starts_with(&voice(&x)), "{l} {label}: {y}");
                assert_eq!(x.matches(PRICE_TAG).count(), y.matches(PRICE_TAG).count(), "{l} {label}: {y}");
                assert!(!names_beans(l, &y) && !shown(&y).to_lowercase().contains("bean"), "{l} {label}: {y}");
                for row in shown(&y.replace(PRICE_TAG, "99")).split('\n') {
                    assert!(row.chars().count() <= 45, "{label}: {row}");
                }
            }
        }
    }

    #[test]
    fn the_stage_writes_nothing_while_he_sells_a_bean() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: Data = Data::load().unwrap();
        let mut seed: SeedFile = generate_data(&d, &Settings::default(), "bean text", &GenOpts::default()).unwrap().seed_file;
        let mut more: Vec<Out> = Vec::new();
        stage(&mut rf, &d, &seed, &mut more).unwrap();
        for bean in crate::open_world::skips::BEAN_ITEMS {
            seed.placements.insert(BEAN_SALESMAN.to_string(), bean.to_string());
            stage(&mut rf, &d, &seed, &mut more).unwrap();
        }
        assert!(more.is_empty(), "{}", more.len());
        seed.placements.insert(BEAN_SALESMAN.to_string(), "Progressive Hookshot".to_string());
        stage(&mut rf, &d, &seed, &mut more).unwrap();
        assert_eq!(more.len(), BEAN_WORDS.len());
    }

    #[test]
    fn a_built_seed_with_a_shuffled_sale_never_names_beans_in_any_language() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let mut s: Settings = Settings::default();
        s.set(crate::open_world::BEANS, Value::Bool(true)).unwrap();
        s.set(crate::flow_extra::MERCHANTS_SETTING, Value::s("beans")).unwrap();
        let g: Generated = generate_data(&d, &s, "bean text built", &GenOpts::default()).unwrap();
        let sold: &str = &g.seed_file.placements[BEAN_SALESMAN];
        assert!(hidden(&d, &g.seed_file), "{sold}");
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/bean_text_mods");
        let b: crate::slice::edit::Built = crate::slice::edit::build(&g.seed_file, &root, &load, "bean text built").unwrap();
        let out: PB = b.root.join("romfs");
        let mut checked: BS<String> = said(&root, out.clone());
        for must in ["Balloon_00", "Talk_09", "Talk_09_01", "Talk_09_02", "Talk_11", "Talk_28", "Talk_12", "Talk_105", "Talk_21", "Talk_22", "Talk_23", "Talk_20", "Talk_24", "Talk_25", "Talk_13", "Talk_26"] {
            assert!(checked.contains(must), "the walk of his talk never reached {must}: {checked:?}");
        }
        checked.extend(NOT_IN_ONE_TALK.iter().map(|x| x.to_string()));
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut game: usize = 0;
        let mut built: Vec<String> = Vec::new();
        for l in crate::hints::languages(&rf).unwrap() {
            let before: Msbt = book(&rf.read_zs(&l).unwrap());
            let disk: Vec<u8> = fs::read(l.split('/').fold(out.clone(), |a, x| a.join(x))).unwrap();
            let after: Msbt = book(&rf.zs.decompress(&disk).unwrap());
            for label in &checked {
                game += usize::from(names_beans(&l, &markup(&before, label)));
                if names_beans(&l, &markup(&after, label)) {
                    built.push(format!("{l} {label}"));
                }
            }
        }
        println!("he sells {sold}: {} lines checked in {} languages, {game} name beans in the game's text, {} in the build", checked.len(), BEAN_WORDS.len(), built.len());
        assert!(game > 0);
        assert!(built.is_empty(), "{} of {game} lines still name beans: {built:?}", built.len());
    }
}
