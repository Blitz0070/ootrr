use crate::boss_souls::{Boss, Mode};
use crate::error::{Error as E, Res};
use crate::logic_json::Json;

pub const KEY: &str = "boss_souls";

pub fn wanted(over: &[(&str, &str)]) -> Mode {
    over.iter().find(|(k, _)| *k == KEY).and_then(|(_, v)| Mode::of(v)).unwrap_or(Mode::Off)
}

pub fn token(item: &str) -> String {
    item.replace(' ', "_")
}

fn wrap(files: &mut [Json], b: &Boss) -> usize {
    let mut n: usize = 0;
    for f in files.iter_mut() {
        let Json::Arr(regions) = f else {
            continue;
        };
        for reg in regions.iter_mut() {
            let Json::Obj(fields) = reg else {
                continue;
            };
            for (k, v) in fields.iter_mut() {
                if k != b.table {
                    continue;
                }
                let Json::Obj(evs) = v else {
                    continue;
                };
                for (name, rule) in evs.iter_mut() {
                    if name != b.event {
                        continue;
                    }
                    if let Json::Str(r) = rule {
                        *rule = Json::Str(format!("({}) and {}", r.trim(), token(b.item)));
                        n += 1;
                    }
                }
            }
        }
    }
    n
}

pub fn apply(files: &mut [Json], m: Mode) -> Res<usize> {
    for b in m.bosses() {
        match wrap(files, b) {
            1 => {}
            n => return Err(E::Msg(format!("boss souls: the logic {} {} was found {n} times instead of once", b.table, b.event))),
        }
    }
    Ok(m.bosses().len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boss_souls::BOSSES;
    use crate::logic_items::ItemId;
    use crate::search::explore;
    use crate::settings::Settings;
    use crate::slice::data::Data;
    use crate::slice::logic::world_with;
    use crate::slice::support::plan;
    use crate::world::{LocId, Placement, World};

    fn logic_of(m: Mode) -> Vec<(&'static str, &'static str)> {
        let mut s: Settings = Settings::default();
        crate::boss_souls::set(&mut s, m).unwrap();
        plan(&s).unwrap().logic()
    }

    #[test]
    fn the_rules_switch_on_with_the_setting_only() {
        assert_eq!(wanted(&logic_of(Mode::Off)), Mode::Off);
        assert_eq!(wanted(&logic_of(Mode::Dungeons)), Mode::Dungeons);
        assert_eq!(wanted(&logic_of(Mode::All)), Mode::All);
        assert_eq!(wanted(&logic_of(Mode::Ganon)), Mode::Ganon);
    }

    #[test]
    fn every_boss_rule_is_wrapped_once_and_nothing_else_changes() {
        for (m, n) in [(Mode::Dungeons, 8), (Mode::Ganon, 1), (Mode::All, 9)] {
            let mut files: Vec<Json> = crate::slice::world_files::all().iter().map(|t| crate::logic_json::parse(t).unwrap()).collect();
            let before: Vec<Json> = files.clone();
            assert_eq!(apply(&mut files, m).unwrap(), n);
            let changed: usize = files.iter().zip(&before).filter(|(a, b)| a != b).count();
            assert_eq!(changed, 1, "only Bosses.json changes");
        }
        let mut files: Vec<Json> = crate::slice::world_files::all().iter().map(|t| crate::logic_json::parse(t).unwrap()).collect();
        assert_eq!(apply(&mut files, Mode::Off).unwrap(), 0);
    }

    fn reach(w: &World, pl: &Placement, have: &[ItemId], loc: &str) -> bool {
        let l: LocId = w.loc(loc).unwrap();
        explore(w, pl, have).loc_access(l)
    }

    #[test]
    fn a_boss_and_its_heart_are_out_of_reach_without_its_soul_and_in_reach_with_it() {
        let d: Data = Data::load().unwrap();
        for m in [Mode::Dungeons, Mode::Ganon, Mode::All] {
            let w: World = world_with(&d, &logic_of(m)).unwrap();
            let mut none: Placement = Placement::new(w.locs.len());
            let tri: ItemId = w.item("Triforce").unwrap();
            none.put(w.loc("Ganon").unwrap(), tri);
            let every: Vec<ItemId> = d.items.iter().filter_map(|i| w.item(&i.name)).filter(|i| *i != tri).flat_map(|i| std::iter::repeat_n(i, 12)).collect();
            assert!(explore(&w, &none, &every).won());
            for b in m.bosses() {
                let soul: ItemId = w.item(b.item).unwrap();
                let less: Vec<ItemId> = every.iter().copied().filter(|i| *i != soul).collect();
                let hearts: Vec<&str> = w.locs.iter().map(|l| l.name.as_str()).filter(|x| x.ends_with(" Heart") && x.contains(b.name)).collect();
                let mut want: Vec<&str> = vec![if b.table == crate::boss_souls::LOCATIONS { b.event } else { b.name }];
                if b.table == crate::boss_souls::EVENTS {
                    assert_eq!(hearts.len(), 1, "{hearts:?}");
                    want.push(hearts[0]);
                }
                for loc in want {
                    assert!(!reach(&w, &none, &less, loc), "{loc} is reachable without the soul of {}", b.name);
                    assert!(reach(&w, &none, &every, loc), "{loc} is out of reach with every item");
                }
                if b.tag == "Ganon" {
                    assert!(!explore(&w, &none, &less).won(), "the seed is won without Ganondorf's soul");
                }
            }
            let ganon: ItemId = w.item(BOSSES[8].item).unwrap();
            let no_ganon: Vec<ItemId> = every.iter().copied().filter(|i| *i != ganon).collect();
            assert_eq!(explore(&w, &none, &no_ganon).won(), !m.ganon(), "{m:?}");
        }
        let off: World = world_with(&d, &logic_of(Mode::Off)).unwrap();
        let tri: ItemId = off.item("Triforce").unwrap();
        let mut at: Placement = Placement::new(off.locs.len());
        at.put(off.loc("Ganon").unwrap(), tri);
        let free: Vec<ItemId> = d.items.iter().filter(|i| !crate::boss_souls::is_item(&i.name)).filter_map(|i| off.item(&i.name)).filter(|i| *i != tri).flat_map(|i| std::iter::repeat_n(i, 12)).collect();
        assert!(explore(&off, &at, &free).won(), "with the setting off no soul is needed");
    }
}
