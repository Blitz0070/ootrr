use crate::ainb::build::Spec;
use crate::ainb::{Ainb, Input};
use crate::error::{Error, Res};

pub const S32: usize = 0;
pub const BOOL: usize = 1;
pub const SELECTOR: u16 = 7;
pub const ELEMENT: &str = "QueryGetLastDamageIsOnDamageElementFromExternalDamageCalculator";
pub const OR: &str = "QueryLogicalDisjunction";

pub fn source(a: &Ainb, i: usize, input: &str) -> Option<(usize, i16)> {
    let x: Input = a.input(BOOL, a.find_in(i, BOOL, input)?)?;
    if x.src < 0 {
        return None;
    }
    Some((x.src as usize, x.plug))
}

pub fn kids(a: &Ainb, i: usize) -> Vec<usize> {
    a.params[i].group(2).iter().map(|p| p.a as usize).collect()
}

pub fn selectors_fed(a: &Ainb, from: usize, plug: i16) -> Vec<usize> {
    (0..a.els.len()).filter(|&i| a.el_type(i) == SELECTOR && source(a, i, "Input") == Some((from, plug))).collect()
}

pub fn element_hit(a: &mut Ainb, element: i32, seed: &str) -> Res<usize> {
    a.add_node(&Spec::query(ELEMENT, seed).constant(S32, "DamageElement", element.to_le_bytes().to_vec()).out(BOOL, "Bool"))
}

pub fn or_into(a: &mut Ainb, i: usize, input: &str, hit: usize, seed: &str) -> Res<usize> {
    let g: usize = a.find_in(i, BOOL, input).ok_or_else(|| Error::Msg(format!("arrows: node {i} has no {input} input")))?;
    let x: Input = a.input(BOOL, g).ok_or(Error::Format("arrows: a bool input is out of range"))?;
    if x.src < 0 {
        return Err(Error::Msg(format!("arrows: the {input} input of node {i} reads no other node")));
    }
    let or: usize = a.add_node(&Spec::query(OR, seed).linked(BOOL, "ValueA", x.src as usize, x.plug).linked(BOOL, "ValueB", hit, 0).out(BOOL, "Result"))?;
    crate::gerudo_card::rewire(a, i, g, x.src, x.name, or, 0)?;
    Ok(or)
}

pub fn write(a: &Ainb) -> Res<Vec<u8>> {
    let out: Vec<u8> = a.write()?;
    if Ainb::parse(&out)?.write()? != out {
        return Err(Error::Format("arrows: the edited AI graph does not write back the same"));
    }
    Ok(out)
}
