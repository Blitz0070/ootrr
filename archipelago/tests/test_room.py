"""The client's rooms, checks, goal, items and commands, against a game held in memory.

Runs with Archipelago's modules on the path, like test_client.py."""

import asyncio
import os
import sys
import tempfile
import unittest
from collections import namedtuple
from unittest import mock

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))

from ootrr import client
from ootrr.client import BUSY, CRASHES, CUT_OFF, GONE, NOT_READY, PENDING, Room, goal_flag, got, open_flag, record_key, recv, seed_flag

Net = namedtuple("Net", "item location player flags")
GOAL = int(client.ClientStatus.CLIENT_GOAL)
A, B = "a" * 12, "b" * 12


class Game:
    """The running game as the bridge shows it, with the mod's dispatch."""

    version = "1.0"
    bad = None

    def __init__(self, seed, keys=(), flags=(), linked=True):
        self.on = {}
        self.add_mod(seed, keys, flags)
        self.on[seed_flag(seed)] = linked
        self.error = None
        self.given = []
        self.taken = set()
        self.blocked = False
        self.during_read = None

    def add_mod(self, seed, keys, flags):
        for n in [seed_flag(seed), goal_flag(seed), PENDING, BUSY, *flags]:
            self.on.setdefault(n, False)
        for k in keys:
            for n in (recv(k), got(k), open_flag(k)):
                self.on.setdefault(n, False)
        self.keys = list(keys)

    def save(self):
        return dict(self.on), list(self.given)

    def load(self, saved):
        self.on, self.given = dict(saved[0]), list(saved[1])

    def tick(self):
        if not self.on[PENDING] or self.blocked:
            return
        self.on[PENDING] = False
        for k in self.keys:
            if self.on[recv(k)]:
                self.on[recv(k)] = False
                if not self.on[got(k)]:
                    self.on[got(k)] = True
                    self.given.append(k)
                    return

    def call(self, req):
        if self.error:
            return {"ok": False, "error": self.error}
        if req["op"] == "write":
            if req["name"] not in self.on:
                return {"ok": False, "error": "no such flag"}
            self.on[req["name"]] = req["value"]
            self.tick()
            return {"ok": True, "was": False}
        self.tick()
        r = {"ok": True, "bools": {n: self.on.get(n) for n in req["bools"]}, "keys": {k: k in self.taken for k in req["keys"]}}
        if self.during_read:
            self.during_read()
        return r


def slot_data(seed, detect=None, **more):
    return {"seed_key": seed, "detect": detect or {}, **more}


class Case(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        p = mock.patch.object(client, "room_file", lambda key: os.path.join(self.dir.name, key + ".json"))
        p.start()
        self.addCleanup(p.stop)
        self.now = 1000.0
        p = mock.patch.object(client.time, "monotonic", lambda: self.now)
        p.start()
        self.addCleanup(p.stop)
        self.ctx = self.client()

    def client(self):
        async def make():
            return client.OOTRRContext(None, None, "none")

        return asyncio.run(make())

    def connect(self, seed, game=None, detect=None, missing=(), checked=(), items=(), ctx=None, **more):
        """What CommonClient does for a new connection, in its order. Returns what it sends by itself."""
        ctx = ctx or self.ctx
        ctx.auth = "Link"

        async def auth():
            with mock.patch.object(ctx, "send_connect", mock.AsyncMock()):
                await ctx.server_auth(False)

        asyncio.run(auth())
        ctx.team, ctx.slot = 0, 1
        sent = {"locations": sorted(ctx.locations_checked), "goal": ctx.finished_game}
        ctx.missing_locations, ctx.checked_locations = set(missing), set(checked)
        ctx.items_received = []
        if game is not None:
            ctx.bridge = game
        ctx.on_package("Connected", {"slot_data": slot_data(seed, detect, **more)})
        ctx.items_received = list(items)
        return sent

    def drop(self, ctx=None):
        ctx = ctx or self.ctx
        ctx.online = False
        ctx.reset_server_state()

    def steps(self, n=2, t=1.0, ctx=None):
        out = []
        for _ in range(n):
            out += (ctx or self.ctx).step()
            self.now += t
        return out

    def confirm(self, ids):
        self.ctx.checked_locations |= set(ids)
        self.ctx.missing_locations -= set(ids)

    def logs(self):
        return self.assertLogs(client.logger, "WARNING")


CHECKS = {"Chest": [["FlagA"], []], "Other": [["FlagB"], []]}
IDS = {"Chest": 101, "Other": 102}


class Rooms(Case):
    def game(self, seed=A, **more):
        return Game(seed, flags=("FlagA", "FlagB"), **more)

    def test_a_second_room_gets_nothing_of_the_first(self):
        g = self.game()
        self.connect(A, g, CHECKS, missing=[101, 102], ids=IDS)
        g.on["FlagA"] = g.on[goal_flag(A)] = True
        msgs = self.steps()
        self.assertIn({"cmd": "LocationChecks", "locations": [101]}, msgs)
        self.assertIn({"cmd": "StatusUpdate", "status": client.ClientStatus.CLIENT_GOAL}, msgs)
        self.drop()
        sent = self.connect(B, None, CHECKS, missing=[101, 102], ids=IDS)
        self.assertEqual(sent, {"locations": [], "goal": False})
        self.assertEqual(self.steps(5), [], "the game still runs the first room's save")

    def test_the_same_room_gets_what_it_never_confirmed(self):
        g = self.game()
        self.connect(A, g, CHECKS, missing=[101, 102], ids=IDS)
        g.on["FlagA"] = True
        self.assertEqual(self.steps(4), [{"cmd": "LocationChecks", "locations": [101]}], "sent once for each connection")
        g.on["FlagA"] = False
        self.drop()
        self.connect(A, None, CHECKS, missing=[101, 102], ids=IDS)
        self.assertEqual(self.steps(1), [{"cmd": "LocationChecks", "locations": [101]}], "an older save was loaded since")
        self.confirm([101])
        self.assertEqual(self.steps(3), [])
        self.assertEqual(Room(A, client.room_file(A)).unsent, frozenset())

    def test_a_new_room_of_the_same_seed_gets_no_confirmed_checks(self):
        g = self.game()
        self.connect(A, g, CHECKS, missing=[101, 102], ids=IDS)
        g.on["FlagA"] = g.on[goal_flag(A)] = True
        self.steps()
        self.confirm([101])
        self.ctx.on_package("Retrieved", {"keys": {self.ctx.status_key(): GOAL}})
        self.steps()
        self.drop()
        new = self.client()
        new.bridge = self.game()
        self.assertEqual(self.connect(A, None, CHECKS, missing=[101, 102], ids=IDS, ctx=new), {"locations": [], "goal": False})
        self.assertEqual(self.steps(5, ctx=new), [])

    def test_checks_and_the_goal_found_offline_are_sent_after_a_restart(self):
        g = self.game()
        self.connect(A, g, CHECKS, missing=[101, 102], ids=IDS)
        self.steps()
        self.drop()
        g.on["FlagB"] = g.on[goal_flag(A)] = True
        self.assertEqual(self.steps(3), [])
        self.assertTrue(self.ctx.status.startswith("Not connected to the room."))
        new = self.client()
        new.bridge = Game(B)
        self.connect(A, None, CHECKS, missing=[101, 102], ids=IDS, ctx=new)
        msgs = self.steps(1, ctx=new)
        self.assertEqual([m["cmd"] for m in msgs], ["LocationChecks", "StatusUpdate", "Get"])
        self.assertEqual(msgs[0]["locations"], [102])

    def test_the_goal_is_sent_again_until_the_server_has_it(self):
        g = self.game()
        self.connect(A, g)
        g.on[goal_flag(A)] = True
        count = lambda msgs: sum(m["cmd"] == "StatusUpdate" for m in msgs)
        self.assertEqual(count(self.steps(5)), 1)
        self.assertEqual(count(self.steps(10)), 1)
        self.ctx.on_package("Retrieved", {"keys": {self.ctx.status_key(): 20}})
        self.assertTrue(self.ctx.room.goal_due)
        self.ctx.on_package("Retrieved", {"keys": {self.ctx.status_key(): GOAL}})
        self.assertEqual(count(self.steps(40)), 0)

    def test_one_read_is_not_enough_to_send_a_check_or_the_goal(self):
        g = self.game()
        self.connect(A, g, CHECKS, missing=[101, 102], ids=IDS)
        for _ in range(4):
            g.on["FlagA"] = g.on[goal_flag(A)] = True
            self.assertEqual(self.steps(1), [])
            g.on["FlagA"] = g.on[goal_flag(A)] = False
            self.assertEqual(self.steps(1), [])
        g.on["FlagA"] = True
        self.steps(1)
        g.on[seed_flag(A)] = False
        self.steps(1)
        g.on[seed_flag(A)] = True
        self.assertEqual(self.steps(1), [], "reads of two saves do not add up")
        self.assertEqual(self.steps(1), [{"cmd": "LocationChecks", "locations": [101]}])

    def test_a_location_this_apworld_renamed_is_still_sent(self):
        g = self.game()
        self.connect(A, g, {"Old Name": [["FlagA"], []]}, missing=[777], ids={"Old Name": 777})
        g.on["FlagA"] = True
        self.assertEqual(self.steps(), [{"cmd": "LocationChecks", "locations": [777]}])

    def test_a_skulltula_counts_when_its_item_is_picked_up_not_when_it_is_killed(self):
        dead = "IsGoldSkullDead.IsGoldSkullDead_123"
        g = Game(A, flags=(dead,))
        self.connect(A, g, {"KF GS": [[dead], ["123", "121"]]}, missing=[777], ids={"KF GS": 777})
        g.on[dead] = True
        self.assertEqual(self.steps(5), [])
        g.taken.add("123")
        self.assertEqual(self.steps(), [{"cmd": "LocationChecks", "locations": [777]}])

    def test_checks_that_a_new_game_gives_are_sent_at_once(self):
        # Skip Zelda Meeting: a Bow at Zelda's Letter could never be found, as the scene never plays.
        sent = "HavePlayedEvent.HyruleField_DoorOfTime_SendOff"
        flags = ("OOTRR.Check.letter", "OOTRR.Check.song", "OOTRR.Check.egg", sent)
        g = Game(A, flags=flags)
        detect = {"HC Zeldas Letter": [[flags[0]], []], "Song from Impa": [[flags[1]], []], "HC Malon Egg": [[flags[2]], []]}
        self.connect(A, g, detect, missing=[1, 2, 3], ids={"HC Zeldas Letter": 1, "Song from Impa": 2, "HC Malon Egg": 3})
        self.assertEqual(self.steps(5), [], "without the skip, the scene has to give them first")
        g.on[sent] = True
        msgs = self.steps()
        self.assertEqual([m["cmd"] for m in msgs], ["LocationChecks"])
        self.assertEqual(sorted(msgs[0]["locations"]), [1, 2])

    def test_checks_that_a_new_game_gives_wait_for_this_room_s_save(self):
        sent = "HavePlayedEvent.HyruleField_DoorOfTime_SendOff"
        g = Game(B, flags=("OOTRR.Check.letter", sent))
        g.on[sent] = True
        self.connect(A, g, {"HC Zeldas Letter": [["OOTRR.Check.letter"], []]}, missing=[1], ids={"HC Zeldas Letter": 1})
        self.assertEqual(self.steps(5), [])

    def test_an_older_room_with_no_ids_says_which_locations_are_lost(self):
        with self.logs() as log:
            self.connect(A, self.game(), {"Old Name": [["FlagA"], []]}, missing=[777])
        self.assertIn("'Old Name'", "".join(log.output))

    def test_a_poll_that_ends_after_a_room_change_stays_with_its_own_room(self):
        g = self.game()
        self.connect(A, g, CHECKS, missing=[101, 102], ids=IDS)
        g.on["FlagA"] = True
        self.steps(1)
        v = self.ctx.view()
        p = self.ctx.poll(v)
        self.drop()
        self.connect(B, None, CHECKS, missing=[101, 102], ids=IDS)
        self.assertEqual(self.ctx.apply(v, p), [])
        self.assertEqual(self.ctx.room.unsent, frozenset())
        self.assertEqual(Room(A, client.room_file(A)).unsent, {101})

    def test_a_damaged_room_file_starts_fresh(self):
        for text in ("{", "[]", '{"unsent": ["x"]}', '{"crashes": 3}'):
            with open(client.room_file(A), "w", encoding="utf-8") as f:
                f.write(text)
            with self.logs():
                r = Room(A, client.room_file(A))
            self.assertEqual((r.unsent, r.skipped, r.paused, r.goal_due), (frozenset(), frozenset(), False, False), text)

    def test_another_app_version_is_named_once(self):
        with self.logs() as log:
            self.connect(A, self.game(), app="0.9")
            self.steps(4)
        self.assertEqual(len(log.output), 1)
        self.assertIn("0.9", log.output[0])


class Items(Case):
    def setUp(self):
        super().setUp()
        self.items = [Net(50 + i, 900 + i, 2, 0) for i in range(3)]
        self.keys = [record_key(2, 900 + i) for i in range(3)]
        self.g = Game(A, self.keys)

    def start(self, items=None, **more):
        self.connect(A, self.g, items=self.items if items is None else items, **more)

    def test_an_older_save_gets_back_only_what_it_lacks(self):
        self.start()
        self.steps(1)
        old = self.g.save()
        self.steps(10)
        self.assertEqual(self.g.given, self.keys)
        self.g.load(old)
        self.steps(30)
        self.assertEqual(self.g.given, self.keys)

    def test_loading_the_same_save_many_times_never_slows_an_item_down(self):
        self.start(self.items[:1])
        new = self.g.save()
        for _ in range(12):
            self.steps(9)
            self.assertEqual(self.g.given, self.keys[:1])
            self.g.load(new)

    def test_an_item_that_arrives_during_a_read_is_not_called_lost(self):
        self.start([])
        self.g.during_read = lambda: self.ctx.items_received.append(self.items[0]) if not self.ctx.items_received else None
        with self.assertNoLogs(client.logger, "WARNING"):
            self.steps(3)
        self.assertEqual(self.g.given, self.keys[:1])

    def test_an_item_the_mod_has_no_record_for_is_named_once(self):
        self.start(self.items + [Net(99, 1234, 2, 0)])
        with self.logs() as log:
            self.steps(30)
        self.assertEqual(len(log.output), 1)
        self.assertEqual(self.g.given, self.keys)

    def test_items_the_server_sends_use_the_spare_records_in_order(self):
        spare = {"50": ["c" * 12, "d" * 12]}
        self.g.add_mod(A, ["c" * 12, "d" * 12], ())
        cheat = Net(50, -1, 1, 0)
        self.start([cheat], spare=spare)
        self.steps(5)
        self.ctx.items_received.append(cheat)
        self.steps(5)
        self.assertEqual(self.g.given, ["c" * 12, "d" * 12])
        self.drop()
        self.start([cheat, cheat], spare=spare)
        self.steps(20)
        self.assertEqual(len(self.g.given), 2, "a reconnect gives nothing twice")
        self.ctx.items_received.append(cheat)
        with self.logs() as log:
            self.steps(5)
        self.assertEqual(len(log.output), 1)
        self.assertIn("/send_location", log.output[0])

    def test_a_room_without_spare_records_says_so(self):
        self.start([Net(50, -1, 1, 0)])
        with self.logs() as log:
            self.steps(3)
        self.assertIn("/send_location", "".join(log.output))

    def test_quiet_items_are_asked_for_together(self):
        self.g.blocked = True
        self.start(quiet=[self.keys[0], self.keys[2]])
        self.steps(1)
        self.assertEqual([self.g.on[recv(k)] for k in self.keys], [True, False, True])

    def test_pause_and_resume(self):
        self.start()
        self.ctx.command("pause", "")
        self.steps(20)
        self.assertEqual(self.g.given, [])
        self.assertIn("paused", self.ctx.status)
        self.assertTrue(Room(A, client.room_file(A)).paused, "a restart keeps it")
        self.ctx.command("resume", "")
        self.steps(20)
        self.assertEqual(self.g.given, self.keys)

    def test_pausing_takes_back_an_item_the_game_has_not_started(self):
        self.g.blocked = True
        self.start()
        self.steps(1)
        self.g.on[PENDING] = False
        self.assertTrue(self.g.on[recv(self.keys[0])])
        self.ctx.command("pause", "")
        self.steps(1)
        self.assertFalse(self.g.on[recv(self.keys[0])])

    def test_skip_by_number_and_unskip(self):
        self.ctx.bridge = self.g
        self.start()
        self.ctx.command("pause", "")
        self.steps(1)
        self.assertEqual(len(self.ctx.command("queue", "")), 4)
        self.ctx.command("skip", "2")
        self.ctx.command("resume", "")
        self.steps(30)
        self.assertEqual(self.g.given, [self.keys[0], self.keys[2]])
        self.assertIn("(skipped)", "".join(self.ctx.command("queue", "")))
        for bad in ("0", "9", "x", "-1"):
            self.assertIn("nothing to skip", self.ctx.command("skip", bad)[0])
        self.ctx.command("unskip", "")
        self.steps(20)
        self.assertEqual(set(self.g.given), set(self.keys))

    def test_an_item_that_crashes_the_game_can_be_skipped_while_it_is_closed(self):
        self.g.blocked = True
        self.start()
        with self.logs() as log:
            for _ in range(CRASHES):
                self.steps(1)
                self.g.on[recv(self.keys[0])] = self.g.on[PENDING] = False
                self.g.error = GONE
                self.steps(3)
                self.g.error = None
                self.now += 60
            self.g.error = GONE
        self.assertEqual(len(log.output), 1, "closing the game once is normal")
        self.assertIn("/ootrr skip", log.output[0])
        self.assertIn("is skipped", self.ctx.command("skip", "")[0])
        self.assertEqual(self.ctx.room.skipped, {self.keys[0]})
        self.g.error, self.g.blocked = None, False
        self.steps(30)
        self.assertEqual(self.g.given, self.keys[1:])

    def test_resend_hands_an_item_over_again(self):
        self.start()
        self.steps(12)
        self.assertEqual(len(self.ctx.command("resend", "")), 5)
        self.ctx.command("resend", "2")
        self.steps(12)
        self.assertEqual(self.g.given, self.keys + [self.keys[1]])

    def test_nothing_is_asked_for_during_a_give(self):
        self.start()
        self.g.on[BUSY] = True
        self.steps(60)
        self.assertEqual(self.g.given, [])
        self.assertFalse(any(self.g.on[recv(k)] for k in self.keys))
        self.g.on[BUSY] = False
        self.steps(12)
        self.assertEqual(self.g.given, self.keys)

    def test_a_give_that_was_cut_off_is_offered_again(self):
        k = self.keys[1]
        for n in (BUSY, got(k), open_flag(k), got(self.keys[0])):
            self.g.on[n] = True
        self.start()
        self.steps(int(CUT_OFF) - 2)
        self.assertEqual(self.g.given, [], "a player can read a text box for long")
        self.steps(40)
        self.assertEqual(self.g.given, self.keys[1:], "the item before it is kept")
        self.assertFalse(self.g.on[BUSY] or self.g.on[open_flag(k)])

    def test_a_mod_made_before_busy_still_works(self):
        for n in [BUSY] + [open_flag(k) for k in self.keys]:
            del self.g.on[n]
        self.start()
        self.steps(12)
        self.assertEqual(self.g.given, self.keys)


class Linking(Case):
    def setUp(self):
        super().setUp()
        self.key = record_key(2, 900)
        self.g = Game(A, [self.key], linked=False)
        self.connect(A, self.g, items=[Net(50, 900, 2, 0)])

    def test_another_mod_and_another_save_are_told_apart(self):
        self.steps(1)
        self.assertIn("/ootrr link", self.ctx.status)
        self.ctx.bridge = Game(B)
        self.steps(1)
        self.assertNotIn("/ootrr link", self.ctx.status)
        self.assertIn("does not have this slot's mod", self.ctx.status)
        self.assertIn("no save to link", self.ctx.command("link", "keep")[0])

    def test_nothing_is_linked_without_a_choice_or_before_the_room_is_loaded(self):
        self.steps(1, t=0.5)
        self.assertIn("wait a few seconds", self.ctx.command("link", "keep")[0])
        self.steps(10)
        self.assertEqual(len(self.ctx.command("link", "")), 3)
        self.steps(10)
        self.assertFalse(self.g.on[seed_flag(A)])
        self.assertEqual(self.g.given, [])

    def test_link_keep_gives_nothing_again(self):
        self.steps(10)
        self.ctx.command("link", "keep")
        self.steps(20)
        self.assertTrue(self.g.on[seed_flag(A)] and self.g.on[got(self.key)])
        self.assertEqual(self.g.given, [])

    def test_link_resend_gives_every_item_again(self):
        self.steps(10)
        self.ctx.command("link", "resend")
        self.steps(20)
        self.assertEqual(self.g.given, [self.key])

    def test_a_linked_save_cannot_be_linked_again(self):
        self.g.on[seed_flag(A)] = True
        self.steps(10)
        self.assertIn("no save to link", self.ctx.command("link", "resend")[0])


class Status(Case):
    def test_a_game_that_never_gets_ready_is_called_out(self):
        g = Game(A)
        self.connect(A, g)
        g.error = f"the game is starting, {NOT_READY}"
        self.steps(30)
        self.assertNotIn("1.1.1", self.ctx.status)
        self.steps(40)
        self.assertIn("1.1.1", self.ctx.status)
        g.error = None
        self.steps(1)
        self.assertEqual(self.ctx.status, "Linked to the game.")

    def test_the_commands_say_what_they_need(self):
        self.assertEqual(self.ctx.command("", ""), ["Not connected to a room yet."])
        self.assertEqual(self.ctx.command("queue", ""), ["Connect to a room first."])
        self.connect(A, Game(A))
        self.steps(1)
        self.assertEqual(self.ctx.command("queue", ""), ["No items are waiting."])
        self.assertIn("Unknown word", self.ctx.command("dance", "")[0])


if __name__ == "__main__":
    unittest.main()
