pub mod graph;
pub mod red_ice;
pub mod sun_switch;

use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const BLUE: &str = "blue_fire_arrows";
pub const SUN: &str = "sunlight_arrows";
pub const BLUE_NUM: u16 = 611;
pub const SUN_NUM: u16 = 612;
pub const LIFE: &str = "Component/LifeParam/Obj_Invincible.game__component__LifeParam.bgyml";
pub const LIFE_FROM: &str = "Pack/Actor/Obj_Tree_A_01.pack.zs";
pub const LIFE_KEY: &str = "LifeRef";
pub const COMPONENTS: &str = "Components";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opts {
    pub blue: bool,
    pub sun: bool,
}

impl Opts {
    pub fn logic(&self) -> Vec<(&'static str, &'static str)> {
        let mut out: Vec<(&'static str, &'static str)> = Vec::new();
        if self.blue {
            out.push((BLUE, "true"));
        }
        if self.sun {
            out.push((SUN, "true"));
        }
        out
    }
}

pub fn pack_of(name: &str) -> String {
    format!("Pack/Actor/{name}.pack.zs")
}

pub fn life(rf: &mut Romfs) -> Res<Vec<u8>> {
    let es: Vec<Entry> = sarc::parse(&rf.read_zs(LIFE_FROM)?)?;
    es.into_iter().find(|e| e.name == LIFE).map(|e| e.data).ok_or_else(|| Error::Msg(format!("arrows: {LIFE_FROM} has no {LIFE}, the game files differ")))
}

pub fn give_life(es: &mut Vec<Entry>, param: &str, life: &[u8]) -> Res<()> {
    let e: &mut Entry = es.iter_mut().find(|e| e.name == param).ok_or_else(|| Error::Msg(format!("arrows: the pack has no {param}")))?;
    let mut y: Byml = Byml::parse(&e.data)?;
    let c: &mut Node = y.root.get_mut(COMPONENTS).ok_or_else(|| Error::Msg(format!("arrows: {param} has no components")))?;
    if c.get(LIFE_KEY).is_some() {
        return Err(Error::Msg(format!("arrows: {param} already has a life component, the game files differ")));
    }
    c.set(LIFE_KEY, Node::Str(format!("?{LIFE}")));
    e.data = y.write()?;
    sarc::set(es, LIFE, life.to_vec());
    Ok(())
}

pub fn stage(rf: &mut Romfs, o: Opts) -> Res<Vec<Out>> {
    if !o.blue && !o.sun {
        return Ok(Vec::new());
    }
    let l: Vec<u8> = life(rf)?;
    let mut out: Vec<Out> = Vec::new();
    if o.blue {
        out.extend(red_ice::stage(rf, &l)?);
    }
    if o.sun {
        out.extend(sun_switch::stage(rf, &l)?);
    }
    Ok(out)
}
