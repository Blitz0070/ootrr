
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path as P, PathBuf as PB};

use crate::error::{Error as E, Res};
use crate::json::Json;
use crate::mod_merge::Merged;
use crate::rsizetable::crc32;
use crate::settings::seed::SeedFile;

pub const SEED_TOKEN: &str = "<seed>";
pub const DEFAULT_NAME: &str = "zz_OOTRR-<seed>";
pub const MOD_JSON: &str = "mod.json";
pub const SEED_DETAILS: &str = "OOTRR randomizer seed";
const NAME_MAX: usize = 64;

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-' | '!' | '.')
}

pub fn fill_name(name: &str, seed: &str) -> String {
    if !name.contains(SEED_TOKEN) {
        return name.to_string();
    }
    let s: String = seed.chars().map(|c| if name_char(c) { c } else { '-' }).collect();
    let s: String = if s.is_empty() { "seed".to_string() } else { s };
    let mut out: String = name.replace(SEED_TOKEN, &s);
    while out.contains("..") {
        out = out.replace("..", ".");
    }
    let out: String = out.chars().take(NAME_MAX).collect();
    out.trim().to_string()
}

fn slug(name: &str) -> String {
    let mut s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    s.trim_matches('-').to_string()
}

pub fn write_mod_json(root: &P, name: &str, seed: &SeedFile, merged: &Merged) -> Res<PB> {
    let version: &str = env!("CARGO_PKG_VERSION");
    let mut details: String = format!("{SEED_DETAILS} {}, built with OOTRR {version}.", seed.seed);
    if !merged.mods.is_empty() {
        details.push_str(&format!(
            " Merged with {}: keep them on, and build the seed again if you add, remove, update or turn off any of them.",
            merged.mods.iter().map(|m| m.leaf()).collect::<Vec<_>>().join(", ")
        ));
    }
    let j: Json = Json::obj()
        .with("id", format!("local/{}", slug(name)).into())
        .with("name", name.into())
        .with("version", version.into())
        .with("details", details.into());
    let at: PB = root.join(MOD_JSON);
    fs::write(&at, j.pretty())?;
    Ok(at)
}

fn walk(dir: &P, rel: &str, out: &mut Vec<(String, PB)>) -> Res<()> {
    let mut items: Vec<(String, PB)> = Vec::new();
    for e in fs::read_dir(dir)? {
        let e = e?;
        items.push((e.file_name().to_string_lossy().into_owned(), e.path()));
    }
    items.sort();
    for (n, p) in items {
        let r: String = if rel.is_empty() { n } else { format!("{rel}/{n}") };
        if p.is_dir() {
            walk(&p, &r, out)?;
        } else if p.is_file() {
            out.push((r, p));
        }
    }
    Ok(())
}

pub fn zip_dir(root: &P, top: &str, out: &P) -> Res<u64> {
    let mut files: Vec<(String, PB)> = Vec::new();
    walk(root, "", &mut files)?;
    let part: PB = out.with_extension("zip.part");
    let mut w: BufWriter<fs::File> = BufWriter::new(fs::File::create(&part)?);
    let mut central: Vec<u8> = Vec::new();
    let mut at: u64 = 0;
    let big = || E::Msg("zip: the mod is over 4 GB, too large for a zip without Zip64".to_string());
    for (rel, path) in &files {
        let name: String = format!("{top}/{rel}");
        let nb: &[u8] = name.as_bytes();
        let data: Vec<u8> = fs::read(path)?;
        let crc: u32 = crc32(&data);
        let size: u32 = u32::try_from(data.len()).map_err(|_| big())?;
        let off: u32 = u32::try_from(at).map_err(|_| big())?;
        let nl: u16 = u16::try_from(nb.len()).map_err(|_| E::Msg(format!("zip: the path {name} is too long")))?;
        let mut l: Vec<u8> = Vec::with_capacity(30);
        l.extend(0x0403_4b50u32.to_le_bytes());
        l.extend(20u16.to_le_bytes());
        l.extend(0x0800u16.to_le_bytes());
        l.extend(0u16.to_le_bytes());
        l.extend([0, 0]);
        l.extend(0x21u16.to_le_bytes());
        l.extend(crc.to_le_bytes());
        l.extend(size.to_le_bytes());
        l.extend(size.to_le_bytes());
        l.extend(nl.to_le_bytes());
        l.extend(0u16.to_le_bytes());
        w.write_all(&l)?;
        w.write_all(nb)?;
        w.write_all(&data)?;
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(0x0800u16.to_le_bytes());
        central.extend(0u16.to_le_bytes());
        central.extend([0, 0]);
        central.extend(0x21u16.to_le_bytes());
        central.extend(crc.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend(nl.to_le_bytes());
        central.extend([0u8; 12]);
        central.extend(off.to_le_bytes());
        central.extend(nb);
        at += 30 + nb.len() as u64 + data.len() as u64;
    }
    let n: u16 = u16::try_from(files.len()).map_err(|_| E::Msg("zip: more than 65535 files".to_string()))?;
    let cs: u32 = u32::try_from(central.len()).map_err(|_| big())?;
    let co: u32 = u32::try_from(at).map_err(|_| big())?;
    w.write_all(&central)?;
    let mut e: Vec<u8> = Vec::with_capacity(22);
    e.extend(0x0605_4b50u32.to_le_bytes());
    e.extend([0u8; 4]);
    e.extend(n.to_le_bytes());
    e.extend(n.to_le_bytes());
    e.extend(cs.to_le_bytes());
    e.extend(co.to_le_bytes());
    e.extend(0u16.to_le_bytes());
    w.write_all(&e)?;
    w.flush()?;
    drop(w);
    fs::rename(&part, out)?;
    Ok(at + central.len() as u64 + 22)
}
