pub struct Known {
    pub why: &'static str,
    pub words: &'static [&'static str],
    pub kinds: &'static [&'static str],
    pub locs: &'static [&'static str],
}

const DUNGEON: &[&str] = &["small_key", "boss_key", "map", "compass"];
const FROG_SONGS: &[&str] = &["ZR Frogs Zeldas Lullaby", "ZR Frogs Eponas Song", "ZR Frogs Sarias Song", "ZR Frogs Suns Song", "ZR Frogs Song of Time"];
const BUG_GAME: &[&str] = &["ZR Frogs Bug Game"];

pub const KNOWN: &[Known] = &[
    Known {
        why: "N-E, report 2026-11-30-matrix-bugs: a repeat in the flow that wasn't seen in the state a player reaches",
        words: &["a return visit grants it again"],
        kinds: &["prog_ocarina_t1"],
        locs: FROG_SONGS,
    },
    Known {
        why: "N-B, report 2026-11-30-matrix-bugs: the bug game credits a dungeon item on the win and on the retry. Read, not reached in the game",
        words: &["paths grant it more than once"],
        kinds: DUNGEON,
        locs: BUG_GAME,
    },
    Known {
        why: "N-B's class, read in the trace of the built win after one retry (the progressive ocarina's chain wraps the game call and the retry's call, and each adds the Fairy Ocarina after it returns, so it is added twice besides the held-up pickup); report 2026-11-30-matrix-bugs has the same hang for the keys. One add per attempt, no player effect expected (report 2026-11-30-matrix-two-faults). Not played",
        words: &["paths grant it more than once"],
        kinds: &["prog_ocarina_t1"],
        locs: BUG_GAME,
    },
    Known {
        why: "N-D, report 2026-11-30-matrix-bugs: a trap that looks like Farore's Wind at this fountain. The first clause is the report's cause (nothing writes the fountain's play flag); the second, the return visit repeating, has the same missing pair of edits: Event11 keeps asking IsGet.Item_FaroreWind and nothing sets it (report 2026-11-30-matrix-two-faults). Read, not reached in the game",
        words: &["paying paths do not write HavePlayedEvent.Dm_Title_0110", "a return visit grants it again"],
        kinds: &["ice_trap"],
        locs: &["ZF Great Fairy Reward"],
    },
    Known {
        why: "K, report 2026-11-30-giver-matrix-coder-4: an item equal to the spot's own is skipped and the spot only fills a bottle. Read",
        words: &["no Done path grants [\"Item_Bottle_RedPotion\"] once"],
        kinds: &["bottle_red_potion"],
        locs: &["Market Potion Shop Red Potion"],
    },
];

pub fn known(loc: &str, kind: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.locs.contains(&loc) && k.kinds.contains(&kind))
}

pub fn cells() -> Vec<(&'static str, &'static str)> {
    KNOWN.iter().flat_map(|k| k.locs.iter().flat_map(move |l| k.kinds.iter().map(move |x| (*l, *x)))).collect()
}
