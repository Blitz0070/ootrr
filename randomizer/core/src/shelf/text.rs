use crate::error::{Error as E, Res};
use crate::msbt::{self, Msbt};
use crate::sarc::{self, Entry};

pub const POUCH_MSG: &str = "ActorMsg/PouchContent.msbt";
pub const ARCHIVE_TAIL: &str = ".Product.110.sarc.zs";

pub fn caption(id: &str) -> String {
    format!("{id}_ShopCaption")
}

pub fn add(m: &mut Msbt, id: &str) -> Res<bool> {
    if m.find(&format!("{id}_Name")).is_none() {
        return Err(E::Msg(format!("{id} has no _Name text, it cannot be named on a shelf")));
    }
    let cap: String = caption(id);
    if m.find(&cap).is_some() {
        return Ok(false);
    }
    let src: Vec<u8> = ["_Caption", "_GetCaption"]
        .iter()
        .find_map(|sfx| m.raw(&format!("{id}{sfx}")).map(|b| b.to_vec()))
        .ok_or_else(|| E::Msg(format!("{id} has no caption to copy for the shelf")))?;
    m.add_raw(&cap, src)?;
    Ok(true)
}

pub fn archive(raw: &[u8], ids: &[String]) -> Res<(Vec<u8>, usize)> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let b: Vec<u8> = sarc::get(&es, POUCH_MSG).ok_or(E::Format("a message archive has no PouchContent.msbt"))?.data.clone();
    let mut m: Msbt = msbt::parse(&b)?;
    if m.write()? != b {
        return Err(E::Format("PouchContent.msbt does not round trip"));
    }
    let mut n: usize = 0;
    for id in ids {
        if add(&mut m, id)? {
            n += 1;
        }
    }
    if n == 0 {
        return Ok((raw.to_vec(), 0));
    }
    let w: Vec<u8> = m.write()?;
    msbt::parse(&w)?;
    sarc::set(&mut es, POUCH_MSG, w);
    Ok((sarc::write(&es)?, n))
}

/// The Potion Shop keepers' messages. The Kakariko keeper reads them too (its era lines are the
/// `_Adult` labels in this file).
pub const POTION: &str = "EventFlowMsg/Npc_Hylia_020_Shop_Child.msbt";
const KOKIRI: &str = "EventFlowMsg/Npc_Kokiri_001_Shop_Child.msbt";
const BAZAAR: &str = "EventFlowMsg/Npc_Hylia_018_Shop_Child.msbt";

/// The refusal lines the shop flow asks the keeper for and the Potion Shop keeper never had,
/// since it only sold bottle goods: (label, donor file, donor label). Without them a refused
/// shelf showed only "The price on that will be... hold on" and no reason. Shop_05: full health
/// (Hearts), Shop_08: no Slingshot (Deku Seeds), Shop_09: no Bow (Arrows, no shop has a line of
/// its own, the Bazaar's "won't do you much good" stands in), Shop_10: no bombs before Dodongo's
/// Cavern, Shop_15: the item cannot be carried.
pub const REFUSALS: [(&str, &str, &str); 5] = [("Shop_05", BAZAAR, "Shop_05"), ("Shop_08", KOKIRI, "Shop_08"), ("Shop_09", BAZAAR, "Shop_15"), ("Shop_10", BAZAAR, "Shop_10"), ("Shop_15", BAZAAR, "Shop_15")];

/// Gives the Potion Shop keeper the [`REFUSALS`] lines of the archive's own language. Idempotent:
/// returns how many lines it added.
pub fn refusals(es: &mut Vec<Entry>) -> Res<usize> {
    let b: Vec<u8> = sarc::get(es, POTION).ok_or_else(|| E::Msg(format!("a message archive has no {POTION}")))?.data.clone();
    let mut m: Msbt = msbt::parse(&b)?;
    if m.write()? != b {
        return Err(E::Msg(format!("{POTION} does not round trip")));
    }
    let mut n: usize = 0;
    for (label, file, from) in REFUSALS {
        if m.find(label).is_some() {
            continue;
        }
        let d: Msbt = msbt::parse(&sarc::get(es, file).ok_or_else(|| E::Msg(format!("a message archive has no {file}")))?.data)?;
        let line: Vec<u8> = d.raw(from).ok_or_else(|| E::Msg(format!("{file} has no {from}")))?.to_vec();
        m.add_raw(label, line)?;
        n += 1;
    }
    if n > 0 {
        let w: Vec<u8> = m.write()?;
        msbt::parse(&w)?;
        sarc::set(es, POTION, w);
    }
    Ok(n)
}

/// One message archive with the shelf captions of `ids` and the Potion Shop refusals.
pub fn archive_all(raw: &[u8], ids: &[String]) -> Res<Vec<u8>> {
    let (r, _) = archive(raw, ids)?;
    let mut es: Vec<Entry> = sarc::parse(&r)?;
    if refusals(&mut es)? == 0 {
        return Ok(r);
    }
    sarc::write(&es)
}

pub fn has(raw: &[u8], id: &str) -> Res<bool> {
    let es: Vec<Entry> = sarc::parse(raw)?;
    let m: Msbt = msbt::parse(&sarc::get(&es, POUCH_MSG).ok_or(E::Format("a message archive has no PouchContent.msbt"))?.data)?;
    Ok(m.raw(&caption(id)).is_some() && m.raw(&format!("{id}_Name")).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_are_named_after_the_pouch_identity() {
        assert_eq!(caption("Item_Hookshot"), "Item_Hookshot_ShopCaption");
        assert_eq!(caption("Weapon_Sword_Kokiri"), "Weapon_Sword_Kokiri_ShopCaption");
    }
    #[test]
    fn the_potion_keeper_gets_the_refusal_lines_of_its_own_language() {
        let p = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let mut rf = crate::romfs::Romfs::open(&p).unwrap();
        let mut langs: Vec<String> = rf.list("Mals").unwrap().into_iter().filter(|f| f.ends_with(ARCHIVE_TAIL)).collect();
        langs.sort();
        assert!(!langs.is_empty());
        for l in &langs {
            let raw: Vec<u8> = rf.read_zs(l).unwrap();
            let before: Msbt = msbt::parse(&sarc::get(&sarc::parse(&raw).unwrap(), POTION).unwrap().data).unwrap();
            assert!(REFUSALS.iter().all(|r| before.find(r.0).is_none()), "{l} already has a refusal line");
            let out: Vec<u8> = archive_all(&raw, &[]).unwrap();
            let es: Vec<Entry> = sarc::parse(&out).unwrap();
            let m: Msbt = msbt::parse(&sarc::get(&es, POTION).unwrap().data).unwrap();
            for (label, file, from) in REFUSALS {
                let d: Msbt = msbt::parse(&sarc::get(&es, file).unwrap().data).unwrap();
                assert_eq!(m.raw(label), d.raw(from), "{l} {label}");
            }
            for (n, _) in before.names() {
                assert_eq!(m.raw(n), before.raw(n), "{l} {n} kept");
            }
            assert_eq!(archive_all(&out, &[]).unwrap(), out, "{l}: a second pass changes nothing");
        }
    }
}

