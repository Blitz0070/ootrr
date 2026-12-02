"""Fills a room with one OOTRR slot, as Archipelago does. Needs Archipelago's modules, and the
world's data folder. Set OOTRR_AP_FILL to a folder of bundles that `ootrr ap-export --settings`
or `--roll` wrote to fill those too."""
import argparse
import glob
import json
import os
import unittest
from unittest import mock

import ootrr
from BaseClasses import CollectionState, MultiWorld
from Fill import distribute_items_restrictive
from worlds.AutoWorld import call_all

from ootrr.logic import Bundle
from ootrr.tables import bundle, presets

EXTRA = os.environ.get("OOTRR_AP_FILL", "")
STEPS = ("generate_early", "create_regions", "create_items", "set_rules", "connect_entrances", "generate_basic", "pre_fill")


def read(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def prepare(b, seed):
    """A one slot room of the bundle b, up to the main fill."""
    mw = MultiWorld(1)
    mw.game = {1: ootrr.GAME}
    mw.player_name = {1: "Link"}
    mw.set_seed(seed)
    args = argparse.Namespace()
    for name, option in ootrr.OOTRRWorld.options_dataclass.type_hints.items():
        setattr(args, name, {1: option.from_any(option.default)})
    mw.set_options(args)
    mw.state = CollectionState(mw)
    with mock.patch.object(ootrr, "bundle", lambda pid: b):
        for step in STEPS:
            call_all(mw, step)
    return mw


class Fill(unittest.TestCase):
    def fill(self, b, seed):
        mw = prepare(b, seed)
        world = mw.worlds[1]
        row = world.b.row
        special = [l for l in mw.get_locations(1) if not row[l.name]["foreign"]]
        self.assertEqual([l.name for l in special if l.item is None], [])
        # With every item that has no spot yet, everything placed so far can be reached. Counting
        # the placed ones as already found let two of them wait behind each other.
        state = CollectionState(mw)
        for it in mw.itempool:
            state.collect(it, True)
        state.sweep_for_advancements()
        self.assertEqual([l.name for l in mw.get_filled_locations(1) if l.item.advancement and not l.can_reach(state)], [])
        self.assertTrue(mw.has_beaten_game(state, 1))
        distribute_items_restrictive(mw)
        self.assertTrue(mw.can_beat_game())

    def test_every_preset_fills(self):
        for p in presets():
            for seed in range(3):
                with self.subTest(p["id"], seed=seed):
                    self.fill(bundle(p["id"]), seed)

    @unittest.skipUnless(EXTRA, "set OOTRR_AP_FILL to a folder of bundles")
    def test_other_settings_fill(self):
        files = [f for f in sorted(glob.glob(os.path.join(EXTRA, "*.json"))) if not f.endswith(".probes.json")]
        raws = [(f, read(f)) for f in files]
        raws = [(f, r) for f, r in raws if isinstance(r, dict) and r.get("format") == "ootrr-ap-bundle"]
        self.assertTrue(raws)
        for f, raw in raws:
            for seed in range(4):
                with self.subTest(os.path.basename(f), seed=seed):
                    self.fill(Bundle(raw), seed)


if __name__ == "__main__":
    unittest.main()
