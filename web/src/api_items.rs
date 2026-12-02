use std::path::PathBuf as PB;

use ootrr_core::error::Error;
use ootrr_core::json::Json;
use crate::tracker::grid;
use crate::tracker::icon_map;

use crate::api_tracker;
use crate::api_validate;
use crate::error::{Fail, Hr};
use crate::game_source::{self, Prepared};
use crate::icon_store;
use crate::req::Req;
use crate::resp::Resp;
use crate::state::Shared;

pub const PNG: &str = "image/png";
const MAX_ID: usize = 64;

pub fn items(sh: &Shared) -> Json {
    api_tracker::ensure(sh);
    let g = sh.tracker.lock();
    let live: bool = g.src.reads > 0 && g.items.is_some();
    let state: Json = match (&g.items, live) {
        (Some(st), true) => grid::state_json(st),
        _ => Json::Null,
    };
    let key: String = format!("{}:{}", g.index.game, icon_map::VERSION);
    Json::obj()
        .with("format", Json::Int(1))
        .with("layout", grid::layout_json())
        .with("live", live.into())
        .with("game", g.src.live.is_some().into())
        .with("slot", g.src.slot.as_deref().filter(|_| live).map(Json::from).unwrap_or(Json::Null))
        .with("state", state)
        .with("art", Json::obj().with("ready", g.game_dir.is_some().into()).with("cache", sh.tracker.icons.mode().into()).with("key", key.as_str().into()))
}

pub fn icon(sh: &Shared, r: &Req) -> Hr<Resp> {
    api_tracker::ensure(sh);
    let id: &str = r.param("id").unwrap_or("");
    if id.is_empty() || id.len() > MAX_ID || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(Fail::bad("id must be an icon name"));
    }
    if icon_map::find(id).is_none() {
        return Err(Fail::new(404, "no such icon"));
    }
    let (game, romfs, fp): (PB, Option<PB>, String) = {
        let g = sh.tracker.lock();
        (g.game_dir.clone().ok_or_else(|| Fail::new(404, "no game folder is set"))?, g.romfs.clone(), g.index.game.clone())
    };
    let root: PB = romfs.unwrap_or_else(|| api_validate::inspect(&game).romfs.unwrap_or(game));
    let cache: Option<PB> = sh.tracker.data.as_ref().filter(|_| !fp.is_empty()).map(|d| icon_store::cache_dir(d, &fp));
    match sh.tracker.icons.get(&root, cache.as_deref(), id) {
        Ok(b) => Ok(Resp::new(200, PNG, b.to_vec())),
        Err(e) => Err(Fail::new(404, &e.to_string())),
    }
}

/// `POST /api/hash-icon` with `{ game_dir, update_dir, id }`: a race seed's hash icon, read from
/// the game folder the builder was given (the tracker may have none set). Only the icons a hash
/// can show are served.
pub fn hash_icon(sh: &Shared, b: &Json) -> Hr<Resp> {
    let id: &str = crate::body::short(b, "id")?;
    if !ootrr_core::hash_art::ICONS.iter().any(|(i, _)| *i == id) {
        return Err(Fail::new(404, "no such hash icon"));
    }
    let game: PB = crate::pathsafe::abs(crate::body::short(b, "game_dir")?)?;
    let upd: Option<PB> = api_validate::opt_path(crate::body::opt_text(b, "update_dir")?)?;
    let rep = api_validate::inspect_with(&game, upd.as_deref());
    if !rep.ok {
        return Err(Fail::new(404, "the game folder could not be read"));
    }
    let root: PB = rep.romfs.unwrap_or(game);
    let icons = &sh.tracker.icons;
    let got = match rep.source.filter(|s| s.packed()) {
        Some(s) => icons.get_via(&root, None, id, &|f| {
            let job: Prepared = game_source::prepare(&s).map_err(Error::Msg)?;
            icon_map::render_file(&job.romfs, f)
        }),
        None => icons.get(&root, None, id),
    };
    match got {
        Ok(p) => Ok(Resp::new(200, PNG, p.to_vec())),
        Err(e) => Err(Fail::new(404, &e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::Guard;
    use crate::icon_store::tests::fake_game;
    use crate::tracker::Tracker;
    use crate::watch::tests::save_bytes;
    use ootrr_core::murmur::murmur3_32;
    use ootrr_core::tex::png;
    use crate::tracker::index::Index;
    use crate::tracker::peek::{Lim, Peek, peek_with};
    use std::sync::Arc;

    fn sh() -> Shared {
        Shared::with_tracker(Guard { port: 5000, token: "tok".into(), lan: false }, false, Arc::new(Tracker::new(None)))
    }

    fn rq(id: &str) -> Req {
        Req { method: "GET".into(), path: "/api/tracker/icon".into(), query: vec![("id".into(), id.into())], heads: Vec::new(), body: Vec::new() }
    }

    fn h(n: &str) -> u32 {
        murmur3_32(n.as_bytes(), 0)
    }

    #[test]
    fn without_a_save_the_layout_is_sent_and_nothing_is_live() {
        let s: Shared = sh();
        let j: Json = items(&s);
        assert_eq!(j.get("live").and_then(|x| x.as_bool()), Some(false));
        assert_eq!(j.get("state"), Some(&Json::Null));
        assert_eq!(j.get("layout").and_then(|l| l.get("cells")).and_then(|x| x.as_arr()).map(|a| a.len()), Some(grid::CELLS.len()));
        let art: &Json = j.get("art").unwrap();
        assert_eq!(art.get("ready").and_then(|x| x.as_bool()), Some(false));
        assert_eq!(icon(&s, &rq("Item_Bomb")).unwrap_err().status, 404);
    }

    #[test]
    fn a_published_save_fills_the_state() {
        let s: Shared = sh();
        let b: Vec<u8> = save_bytes(&[(h("IsGet.Item_Hookshot"), 1), (h("PouchData.Item_DekuStick.StockNum"), 10), (h("PlayerStatus.MaxLife"), 12)], &[]);
        let p: Peek = peek_with(&b, &Lim::ANY).unwrap();
        s.tracker.publish("slot_00", &p, None, vec!["slot_00".into()]);
        let t: String = items(&s).to_string();
        assert!(t.contains("\"live\":true") && t.contains("\"slot\":\"slot_00\""));
        assert!(t.contains("\"hookshot\":{\"lv\":1,\"n\":null,\"part\":null}"));
        assert!(t.contains("\"sticks\":{\"lv\":1,\"n\":10,\"part\":null}"));
        assert!(t.contains("\"hearts\":{\"lv\":1,\"n\":3,\"part\":0}"));
        assert!(!t.contains("\"longshot\""));
    }

    #[test]
    fn icons_come_from_the_game_folder_and_bad_ids_are_refused() {
        let d: PB = fake_game("api", &["Item_Bomb"]);
        let s: Shared = sh();
        s.tracker.set_index(d.clone(), None, d.clone(), Index { game: "oot-remake:test".into(), table: 0, maps: Vec::new(), locs: Vec::new(), shapes: Vec::new() });
        let r: Resp = icon(&s, &rq("Item_Bomb")).unwrap();
        assert_eq!((r.status, r.ctype), (200, PNG));
        assert!(png::looks_ok(&r.body));
        assert_eq!(icon(&s, &rq("Item_Hookshot")).unwrap_err().status, 404);
        assert_eq!(icon(&s, &rq("Item_Nope")).unwrap_err().status, 404);
        for bad in ["", "../x", "a/b", "Item Bomb", "Item_Bomb.png"] {
            assert_eq!(icon(&s, &rq(bad)).unwrap_err().status, 400, "{bad}");
        }
        assert!(items(&s).to_string().contains("\"ready\":true"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn hash_icons_come_from_the_builders_game_folder_and_only_hash_ids_are_served() {
        let s: Shared = sh();
        let body = |id: &str, game: &str| Json::obj().with("id", id.into()).with("game_dir", game.into());
        let d: PB = fake_game("hash", &["Item_Bomb"]);
        let fake: String = d.to_string_lossy().into_owned();
        // Not a hash icon (the tracker shows it, the title screen never does), and no game folder.
        assert_eq!(hash_icon(&s, &body("Item_Longshot", &fake)).unwrap_err().status, 404);
        assert_eq!(hash_icon(&s, &body("../Item_Bomb", &fake)).unwrap_err().status, 404);
        assert_eq!(hash_icon(&s, &body("Item_Bomb", &fake)).unwrap_err().status, 404);
        assert!(hash_icon(&s, &Json::obj().with("id", "Item_Bomb".into())).is_err());
        let _ = std::fs::remove_dir_all(&d);
        let Ok(game) = std::env::var("OOTRR_TEST_ROMFS") else {
            return;
        };
        for (id, _) in ootrr_core::hash_art::ICONS {
            let r: Resp = hash_icon(&s, &body(id, &game)).unwrap_or_else(|e| panic!("{id}: {}", e.status));
            assert_eq!((r.status, r.ctype), (200, PNG), "{id}");
            assert!(png::looks_ok(&r.body), "{id}");
        }
    }
}
