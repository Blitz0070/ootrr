use std::fs;
use std::path::Path as P;
use std::sync::atomic::{AtomicBool, Ordering};

use ootrr_core::error::{Error, Res};
use ootrr_core::json::{self, Json};

static ON: AtomicBool = AtomicBool::new(false);

pub const PROFILE: &str = "profile.json";

pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

fn seed_entry(e: &Json, mods: &P) -> bool {
    let path: &str = e.get("path").and_then(|v| v.as_str()).unwrap_or("");
    let id: &str = e.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let ootrr: bool = path.to_ascii_lowercase().contains("ootrr") || id.to_ascii_lowercase().contains("ootrr");
    let folder: &str = path.rsplit(['/', '\\']).next().unwrap_or("");
    let seed: bool = mods.join(folder).join(crate::api_build::SEED_FILE).is_file() || mods.join(folder).join(crate::api_build::SPOILER_FILE).is_file();
    ootrr && (folder.is_empty() || !mods.join(folder).is_dir() || seed)
}

pub fn register(root: &P) -> Res<Option<String>> {
    let Some(mods) = root.parent() else { return Ok(None) };
    let Some(profile) = mods.parent().map(|p| p.join(PROFILE)).filter(|p| p.is_file()) else { return Ok(None) };
    let folder: String = root.file_name().map(|n| n.to_string_lossy().to_string()).ok_or(Error::Format("developer mode: the mod folder has no name"))?;
    let meta: Json = json::parse(&fs::read_to_string(root.join("mod.json"))?)?;
    let id: String = meta.get("id").and_then(|v| v.as_str()).ok_or(Error::Format("developer mode: the mod's mod.json has no id"))?.to_string();
    let mut prof: Json = json::parse(&fs::read_to_string(&profile)?)?;
    let old: Vec<Json> = prof.get("mods").and_then(|m| m.as_arr()).map(|a| a.to_vec()).unwrap_or_default();
    let mut list: Vec<Json> = old.into_iter().filter(|e| !seed_entry(e, mods)).collect();
    let gone: usize = prof.get("mods").and_then(|m| m.as_arr()).map(|a| a.len()).unwrap_or(0) - list.len();
    list.push(Json::obj().with("id", Json::Str(id)).with("on", Json::Bool(true)).with("path", Json::Str(format!("mods/{folder}"))));
    prof.put("mods", Json::Arr(list));
    fs::write(&profile, prof.pretty())?;
    Ok(Some(format!("Developer mode: {} lists the seed last and dropped {gone} old seed entries.\n", profile.display())))
}

pub fn clear_zips(root: &P) -> usize {
    let Some(dir) = root.parent() else { return 0 };
    let Ok(rd) = fs::read_dir(dir) else { return 0 };
    let mut n: usize = 0;
    for e in rd.flatten() {
        let name: String = e.file_name().to_string_lossy().to_string();
        if e.path().is_file() && name.to_ascii_lowercase().contains("ootrr") && name.to_ascii_lowercase().ends_with(".zip") && fs::remove_file(e.path()).is_ok() {
            n += 1;
        }
    }
    n
}
