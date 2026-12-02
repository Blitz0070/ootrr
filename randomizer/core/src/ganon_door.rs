
use crate::bfevfl::{Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::error::{Error, Res};
use crate::msbt::{self, Msbt};
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::start_state::{query_slot, slot};

pub const SETTING: &str = "ganon_door_check";
pub const NUM: u16 = 215;
pub const FLOW: &str = "Common_Dungeon_OpenShutterMove";
pub const ENTRY: &str = "UnlockGanonBossRoomMoveTo0";
pub const MSG: &str = "EventFlowMsg/NaviHint.msbt";
pub const MSG_ID: &str = "EventFlowMsg/NaviHint";
const PREFIX: &str = "OOTRRGanonDoor";
const LABEL: &str = "OOTRR_GanonDoor_";
const NONE: u16 = 0xFFFF;
const VOICE: &str = "{3.0:0f0100}{4.0:0800526573706f6e736500}";
const INTRO: &str = "Link, I don't think you're equipped for this fight yet.";

pub const NOTE: &str = "Ganon's door check: the boss door to Ganondorf's room only opens once Link holds the Light Arrows, a Bow and Magic, the Longshot unless the tower escape is skipped, and the Master Sword when it is shuffled. Otherwise Navi stops him and names what is missing. Untested in game.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    pub name: &'static str,
    pub flags: &'static [&'static str],
}

pub const SWORD: Need = Need { name: "Master Sword", flags: &[crate::master_sword::GOT] };
pub const LONGSHOT: Need = Need { name: "Longshot", flags: &["IsGet.Item_Longshot"] };
pub const LIGHT: Need = Need { name: "Light Arrows", flags: &["IsGet.Item_Arrow_Light", "IsGet.Pouch_Range_BowAndArrow_Light"] };
pub const BOW: Need = Need { name: "Bow", flags: &["IsGet.Weapon_Range_Bow", "IsGet.Item_Quiver_Small"] };
pub const MAGIC: Need = Need { name: "Magic", flags: &["IsGet.Item_FairyBless_MP", "IsGet.Item_FairyBless_MPDouble"] };

pub fn needs(master_sword: bool, skip_escape: bool) -> Vec<Need> {
    let mut v: Vec<Need> = Vec::new();
    if master_sword {
        v.push(SWORD);
    }
    if !skip_escape {
        v.push(LONGSHOT);
    }
    v.extend([LIGHT, BOW, MAGIC]);
    v
}

fn label(missing: u32) -> String {
    if missing == 0 {
        format!("{LABEL}Intro")
    } else {
        format!("{LABEL}{missing}")
    }
}

pub fn list(needs: &[Need], missing: u32) -> String {
    let names: Vec<&str> = needs.iter().enumerate().filter(|(i, _)| missing & (1 << i) != 0).map(|(_, n)| n.name).collect();
    format!("You still need to locate:\n{}", names.join(", "))
}

fn idx(n: usize) -> Res<u16> {
    u16::try_from(n).ok().filter(|&i| i != NONE).ok_or(Error::Format("ganon door: too many events in the flow"))
}

fn push(f: &mut Flow, kind: Kind) -> Res<u16> {
    let i: u16 = idx(f.events.len())?;
    f.events.push(Event { name: format!("{PREFIX}{i}"), kind });
    Ok(i)
}

fn cont(items: Vec<(&str, Val)>) -> Cont {
    Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() }
}

fn talk(f: &mut Flow, missing: u32, next: u16) -> Res<u16> {
    let (a, x): (u16, u16) = slot(f, "Npc_Navi", "EventTalk")?;
    let no: Val = Val::Bool(0);
    let c: Cont = cont(vec![
        ("IsWaitEnd", Val::Bool(1)),
        ("IsCloseDialog", Val::Bool(1)),
        ("EndDialogOption", Val::Int(0)),
        ("IsAnimeDriven", no.clone()),
        ("IsPlayASAllSlot", no.clone()),
        ("ChoiceNumber", Val::Int(0)),
        ("ChoiceLabel1", Val::Int(0)),
        ("ChoiceLabel2", Val::Int(0)),
        ("ChoiceLabel3", Val::Int(0)),
        ("ChoiceLabel4", Val::Int(0)),
        ("ChoiceDefaultNo", Val::Int(0)),
        ("ChoiceCancelNo", Val::Int(0)),
        ("IsNotBecomeSpeaker", no.clone()),
        ("ChangeMstxtForActor", no.clone()),
        ("IsAnonymous", no.clone()),
        ("NotPlayLipSyncAnim", no.clone()),
        ("IsOverrideStyle", no.clone()),
        ("OverrideStyle", Val::Int(0)),
        ("IsNotOpenIfSkipedMostRecent", no),
        ("ASName", Val::Str(String::new())),
        ("MessageId", Val::Str(format!("{MSG_ID}:{}", label(missing)))),
        ("MaintainPerformanceState", Val::Int(0)),
    ]);
    push(f, Kind::Action { next, actor: a, act: x, params: Some(c) })
}

fn ask(f: &mut Flow, flag: &str, yes: u16, no: u16) -> Res<u16> {
    let (a, q): (u16, u16) = query_slot(f, "GameDataActor", "EventQueryIsGameDataBool")?;
    let c: Cont = cont(vec![("GameDataName", Val::Str(flag.to_string())), ("Index", Val::Int(-1))]);
    push(f, Kind::Switch { actor: a, query: q, cases: vec![Case { val: 0, ev: yes }, Case { val: 1, ev: no }], params: Some(c) })
}

fn check(f: &mut Flow, needs: &[Need], i: usize, missing: u32, open: u16) -> Res<u16> {
    if i == needs.len() {
        if missing == 0 {
            return Ok(open);
        }
        let named: u16 = talk(f, missing, NONE)?;
        return talk(f, 0, named);
    }
    let have: u16 = check(f, needs, i + 1, missing, open)?;
    let lack: u16 = check(f, needs, i + 1, missing | (1 << i), open)?;
    let mut at: u16 = lack;
    for flag in needs[i].flags.iter().rev() {
        at = ask(f, flag, have, at)?;
    }
    Ok(at)
}

pub fn patch(b: &mut Bf, needs: &[Need]) -> Res<()> {
    if needs.is_empty() || needs.len() > 8 {
        return Err(Error::Format("ganon door: the door needs between one and eight things"));
    }
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(Error::Format("ganon door: the shutter flow is missing"))?;
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(Error::Format("ganon door: the shutter flow was already patched"));
    }
    let e: usize = f.entries.iter().position(|e| e.name == ENTRY).ok_or(Error::Format("ganon door: the shutter flow has no Ganon boss room entry, the game files differ"))?;
    let open: u16 = f.entries[e].main;
    let first: u16 = check(f, needs, 0, 0, open)?;
    f.entries[e].main = first;
    Ok(())
}

pub fn apply_text(raw: &[u8], needs: &[Need]) -> Res<Vec<u8>> {
    let mut es: Vec<crate::sarc::Entry> = crate::sarc::parse(raw)?;
    let mut m: Msbt = msbt::parse(&crate::sarc::get(&es, MSG).ok_or(Error::Format("ganon door: the language archive has no NaviHint texts"))?.data)?;
    m.put_markup(&label(0), &format!("{VOICE}{INTRO}"))?;
    for missing in 1..(1u32 << needs.len()) {
        m.put_markup(&label(missing), &list(needs, missing))?;
    }
    crate::sarc::set(&mut es, MSG, m.write()?);
    crate::sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, needs: &[Need]) -> Res<()> {
    crate::story_skip::stage_late(rf, late, work, FLOW, |b| patch(b, needs))?;
    for l in crate::hints::languages(rf)? {
        crate::story_skip::stage_late_file(rf, late, work, &l, |raw| apply_text(raw, needs))?;
    }
    Ok(())
}
