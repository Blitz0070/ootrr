use std::collections::BTreeMap as BM;

use crate::bfevfl::{Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::error::{Error as E, Res};
use crate::npc_hints::Opts as NpcOpts;
use crate::romfs::Romfs;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::staging::Out;

use super::plan::{self, Edit};

pub type Bags = &'static [&'static str];

pub const SHORT: &str = "10 rupees";
pub const SHORT_SHOWN: &str = "5 rupees";
pub const SHOWN: [&str; 1] = [crate::flow_extra::frogs::BUG];
const MARK: &str = "_OOTRR_Short";
const EVENT: &str = "OOTRR_PrizeBag";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fork {
    pub file: &'static str,
    pub key: &'static str,
    pub asks: Vec<Bags>,
}

pub fn short(spot: &str) -> &'static str {
    if SHOWN.contains(&spot) { SHORT_SHOWN } else { SHORT }
}

pub fn bags(d: &Data, item: &str) -> Option<Bags> {
    d.item(item).and_then(|i| i.actor.as_deref()).and_then(crate::progressive::bags_of)
}

pub fn brings(d: &Data, item: &str, need: Bags) -> bool {
    let Some(i) = d.item(item) else {
        return false;
    };
    let given: Vec<&String> = if i.tiers.is_empty() { i.actor.iter().collect() } else { i.tiers.iter().collect() };
    !given.is_empty() && given.iter().all(|a| need.contains(&a.as_str()) || crate::starter_bags::bag_for(a).is_some_and(|b| b.tiers.iter().all(|t| need.contains(t))))
}

pub fn short_key(key: &str, mask: usize) -> String {
    format!("{key}{MARK}{mask}")
}

pub fn message(file: &str, key: &str) -> String {
    format!("{}:{key}", file.trim_end_matches(".msbt"))
}

fn said(was: &Kind, fork: &Fork, mask: usize) -> Kind {
    let mut k: Kind = was.clone();
    if mask == 0 {
        return k;
    }
    let from: Val = Val::Str(message(fork.file, fork.key));
    if let Some(c) = k.params_mut() {
        for (_, v) in c.items.iter_mut().filter(|(_, v)| *v == from) {
            *v = Val::Str(message(fork.file, &short_key(fork.key, mask)));
        }
    }
    k
}

fn push(f: &mut Flow, kind: Kind) -> Res<u16> {
    let i: u16 = u16::try_from(f.events.len()).map_err(|_| E::Format("prize ammo: the flow is full"))?;
    f.events.push(Event { name: format!("{EVENT}{i}"), kind });
    Ok(i)
}

fn tree(f: &mut Flow, was: &Kind, fork: &Fork, ask: (u16, u16), depth: usize, mask: usize, leaves: &mut Vec<u16>) -> Res<Kind> {
    let Some(bs) = fork.asks.get(depth).copied() else {
        return Ok(said(was, fork, mask));
    };
    let mut ways: [u16; 2] = [0; 2];
    for (n, way) in ways.iter_mut().enumerate() {
        let k: Kind = tree(f, was, fork, ask, depth + 1, mask | (n << depth), leaves)?;
        *way = push(f, k)?;
        if depth + 1 == fork.asks.len() {
            leaves.push(*way);
        }
    }
    let mut other: u16 = ways[1];
    for (i, bag) in bs.iter().enumerate().rev() {
        let c: Cont = Cont { items: vec![("ActorName".to_string(), Val::Str((*bag).to_string()))] };
        let cases: Vec<Case> = vec![Case { val: 0, ev: ways[0] }, Case { val: 1, ev: other }];
        let k: Kind = Kind::Switch { actor: ask.0, query: ask.1, cases, params: Some(c) };
        if i == 0 {
            return Ok(k);
        }
        other = push(f, k)?;
    }
    Err(E::Format("prize ammo: ammo with no bag to ask for"))
}

pub fn patch(b: &mut Bf, forks: &[&Fork]) -> Res<()> {
    let f: &mut Flow = b.flows.first_mut().ok_or(E::Format("prize ammo: the flow file has no flow"))?;
    if f.events.iter().any(|e| e.name.starts_with(EVENT)) {
        return Err(E::Format("prize ammo: the flow is already patched"));
    }
    for fork in forks {
        let from: Val = Val::Str(message(fork.file, fork.key));
        let at: Vec<usize> = (0..f.events.len()).filter(|&i| f.events[i].kind.params().is_some_and(|c| c.items.iter().any(|(_, v)| *v == from))).collect();
        if at.is_empty() {
            return Err(E::Msg(format!("prize ammo: {} never says {}, the game files differ", f.name, message(fork.file, fork.key))));
        }
        for i in at {
            let was: Kind = f.events[i].kind.clone();
            let ask: (u16, u16) = crate::progressive::ensure_query(f)?;
            let mut leaves: Vec<u16> = Vec::new();
            f.events[i].kind = tree(f, &was, fork, ask, 0, 0, &mut leaves)?;
            if matches!(was, Kind::Sub { .. }) {
                for e in f.entries.iter_mut() {
                    if let Some(p) = e.subs.iter().position(|x| usize::from(*x) == i) {
                        e.subs.remove(p);
                        e.subs.extend(&leaves);
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn by_flow(edits: &[Edit]) -> BM<&'static str, Vec<Fork>> {
    let mut out: BM<&'static str, Vec<Fork>> = BM::new();
    for e in edits {
        if e.asks.is_empty() || e.flows.is_empty() {
            continue;
        }
        let fork: Fork = Fork { file: e.file, key: e.key, asks: e.asks.clone() };
        for &flow in e.flows {
            out.entry(flow).or_default().push(fork.clone());
        }
    }
    out
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, d: &Data, seed: &SeedFile, any_fish: bool, npc: &NpcOpts, reveal: bool) -> Res<()> {
    let edits: Vec<Edit> = plan::edits(d, seed, any_fish, npc, reveal);
    for (flow, forks) in by_flow(&edits) {
        let refs: Vec<&Fork> = forks.iter().collect();
        crate::story_skip::stage_late(rf, late, work, flow, |b| patch(b, &refs))?;
    }
    Ok(())
}
