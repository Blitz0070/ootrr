import asyncio
import hashlib
import json
import os
import re
import subprocess
import sys
import threading
import time
from typing import Any, Dict, FrozenSet, List, NamedTuple, Optional, Sequence, Set, Tuple

from CommonClient import ClientCommandProcessor, CommonContext, get_base_parser, gui_enabled, handle_url_arg, logger, server_loop
from NetUtils import ClientStatus

from .tables import GAME, LOCATION_NAME_TO_ID, bundle

# Skip Zelda Meeting gives these checks' items at new game, so the scene that would set their own
# flags never plays. The send off after that scene is marked as played at new game then, and
# otherwise it plays only once the scene has given both items. Older rooms need it too.
SKIPPED_CHECKS = ("HC Zeldas Letter", "Song from Impa")
SKIPPED_FLAG = "HavePlayedEvent.HyruleField_DoorOfTime_SendOff"
# Flags that do not show that a check is done: ones an item sets wherever it comes from, and the
# one a Gold Skulltula sets when it is killed. Older rooms still list them.
OTHER_FLAGS = ("HavePlayedGetEvent.", "IsGet_SmallKey_GerudoFortress.", "IsGoldSkullDead.")

ITEMS_HANDLING = 0b101
PROTOCOL = 1
HELLO_WAIT = 15.0
SET_EXE = "Set ootrr_options.ootrr_exe in host.yaml to ootrr.exe from the OOTRR desktop app, not the emulator, then restart this client. The web version of OOTRR cannot link to the game."
PENDING = "OOTRR.AP.Pending"
BUSY = "OOTRR.AP.Busy"
POLL = 1.0
RETRY = 8.0
NUDGE = 2.0
TRIES = 5
ASIDE = 60.0
READ_WAIT = 30.0
CUT_OFF = 120.0
SLOW_START = 60.0
SETTLE = 5.0
CONFIRM = 10.0
CRASHES = 2
LISTED = 30
GONE = "game not running"
NOT_READY = "its memory is not ready yet"
CHEAT = -1
START = -2
KEY = re.compile(r"[0-9a-f]{12}")


def record_key(*parts: Any) -> str:
    return hashlib.sha256("\0".join(str(p) for p in parts).encode("utf-8")).hexdigest()[:12]


def recv(key: str) -> str:
    return f"OOTRR.AP.Recv.{key}"


def got(key: str) -> str:
    return f"OOTRR.AP.Got.{key}"


def open_flag(key: str) -> str:
    return f"OOTRR.AP.Open.{key}"


def seed_flag(key: str) -> str:
    return f"OOTRR.Seed.{key}"


def goal_flag(key: str) -> str:
    return f"OOTRR.Goal.{key}"


class Entry(NamedTuple):
    key: str
    item: int
    what: str


def received_entries(items: Sequence[Any], spare: Dict[int, List[str]]) -> Tuple[List[Entry], List[Tuple[int, int]]]:
    """The record of each received item, then the items the server sent itself that this slot has
    no record for, as (item, how many of it came before).

    An item the server sends itself (/send, !getitem) has no location. The n-th one of an item uses
    the n-th spare record of that item: the server always lists them in the order it sent them."""
    out: List[Entry] = []
    lost: List[Tuple[int, int]] = []
    start = 0
    sent: Dict[int, int] = {}
    for n in items:
        if n.location >= 0:
            out.append(Entry(record_key(n.player, n.location), n.item, f"from player {n.player}"))
        elif n.location == START:
            out.append(Entry(record_key("start", start), n.item, "starting item"))
            start += 1
        elif n.location == CHEAT:
            k = sent.get(n.item, 0)
            sent[n.item] = k + 1
            keys = spare.get(n.item, [])
            if k < len(keys):
                out.append(Entry(keys[k], n.item, "from the server"))
            else:
                lost.append((n.item, k))
    return out, lost


class Deliverer:
    def __init__(self) -> None:
        self.sent: Dict[str, Tuple[float, int]] = {}
        self.aside: Dict[str, float] = {}

    def next(self, keys: Sequence[str], state: Dict[str, Optional[bool]], now: float) -> Optional[str]:
        for k in keys:
            if state.get(got(k)):
                # An older save can ask for it again: its tries start over.
                self.sent.pop(k, None)
                self.aside.pop(k, None)
        if state.get(PENDING):
            return None
        stuck = [k for k in keys if state.get(recv(k))]
        if stuck:
            k = stuck[0]
            last = self.sent.get(k)
            if last is not None and now - last[0] < NUDGE:
                return None
            self.sent[k] = (now, 0 if last is None else last[1])
            return k
        for k in keys:
            if state.get(got(k)) is not False:
                continue
            if self.aside.get(k, 0.0) > now:
                continue
            last = self.sent.get(k)
            if last is not None and now - last[0] < RETRY:
                return None
            tries = 0 if last is None else last[1]
            if tries >= TRIES:
                self.aside[k] = now + ASIDE
                self.sent.pop(k, None)
                continue
            self.sent[k] = (now, tries + 1)
            return k
        return None


class Room:
    """What the client knows about one slot of one room. Nothing here is shared between rooms.

    Only what the server has not confirmed is kept on disk (`unsent`, `goal_due`), next to the
    player's own choices. A new room made from the same seed has the same key, so it must never
    get checks that were already delivered to the old one.

    Sets and dicts that the commands change are replaced, not edited: the poll reads them from
    another thread."""

    def __init__(self, seed_key: str, path: Optional[str] = None) -> None:
        self.seed_key = seed_key
        self.path = path
        self.lock = threading.Lock()
        self.detect: Dict[int, Tuple[List[str], List[str]]] = {}
        self.spare: Dict[int, List[str]] = {}
        self.quiet: FrozenSet[str] = frozenset()
        self.app = ""
        self.items: Tuple[Any, ...] = ()
        self.ids: FrozenSet[int] = frozenset()
        self.done: FrozenSet[int] = frozenset()
        # Only the poll uses these.
        self.deliver = Deliverer()
        self.seen: Set[int] = set()
        self.goal_seen = False
        self.warned: Set[Any] = set()
        self.busy_since: Optional[float] = None
        # Asked for by a command, done by the next poll.
        self.link: Optional[str] = None
        self.again: FrozenSet[str] = frozenset()
        self.asked: Optional[str] = None
        # Saved.
        self.unsent: FrozenSet[int] = frozenset()
        self.goal_due = False
        self.paused = False
        self.skipped: FrozenSet[str] = frozenset()
        self.crashes: Dict[str, int] = {}
        self.load()

    def load(self) -> None:
        if not self.path:
            return
        try:
            with open(self.path, encoding="utf-8") as f:
                j = json.load(f)
            unsent = frozenset(int(x) for x in j.get("unsent", []))
            skipped = frozenset(str(x) for x in j.get("skipped", []))
            crashes = {str(k): int(v) for k, v in j.get("crashes", {}).items()}
            goal_due, paused = j.get("goal_due") is True, j.get("paused") is True
        except FileNotFoundError:
            return
        except (OSError, ValueError, TypeError, AttributeError) as e:
            logger.warning(f"OOTRR: this room's saved state could not be read, so it starts fresh ({e})")
            return
        self.unsent, self.skipped, self.crashes, self.goal_due, self.paused = unsent, skipped, crashes, goal_due, paused

    def save(self) -> None:
        if not self.path:
            return
        with self.lock:
            j = {"unsent": sorted(self.unsent), "goal_due": self.goal_due, "paused": self.paused, "skipped": sorted(self.skipped), "crashes": dict(self.crashes)}
            tmp = self.path + ".part"
            try:
                os.makedirs(os.path.dirname(self.path), exist_ok=True)
                with open(tmp, "w", encoding="utf-8") as f:
                    json.dump(j, f)
                os.replace(tmp, self.path)
            except OSError as e:
                logger.warning(f"OOTRR: this room's state could not be saved ({e})")


def room_file(seed_key: str) -> Optional[str]:
    if not KEY.fullmatch(seed_key):
        return None
    try:
        from Utils import user_path
        return user_path("ootrr_rooms", f"{seed_key}.json")
    except Exception:
        return None


class Bridge:
    def __init__(self, exe: str):
        self.exe = exe
        self.p: Optional[subprocess.Popen] = None
        self.n = 0
        self.bad: Optional[str] = None
        self.version = ""

    def _start(self) -> None:
        flags = subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0
        cmd = [sys.executable, self.exe, "ap-bridge"] if self.exe.endswith(".py") else [self.exe, "ap-bridge"]
        try:
            self.p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding="utf-8", errors="replace", bufsize=1, creationflags=flags)
        except OSError as e:
            self.p = None
            self.bad = f"Could not run {self.exe} ({e}). {SET_EXE}"
            logger.error(f"OOTRR: {self.bad}")
            return
        r = self._ask({"op": "hello"}, HELLO_WAIT)
        if r.get("protocol") != PROTOCOL:
            self._stop()
            self.bad = f"{self.exe} did not answer as the OOTRR app. {SET_EXE}"
            logger.error(f"OOTRR: {self.bad}")
            return
        self.version = str(r.get("version") or "")

    def _stop(self) -> None:
        p, self.p = self.p, None
        if p is None:
            return
        try:
            if p.poll() is None:
                p.kill()
            p.wait(timeout=2)
        except (OSError, subprocess.TimeoutExpired):
            pass
        for s in (p.stdin, p.stdout):
            try:
                if s is not None:
                    s.close()
            except (OSError, ValueError):
                pass

    def _ask(self, req: Dict[str, Any], wait: float) -> Dict[str, Any]:
        p = self.p
        assert p is not None and p.stdin is not None and p.stdout is not None
        self.n += 1
        got_line: List[str] = []

        # The write can block too: a bridge that stopped reading leaves the pipe full.
        def talk() -> None:
            try:
                p.stdin.write(json.dumps(dict(req, id=self.n)) + "\n")
                p.stdin.flush()
                got_line.append(p.stdout.readline())
            except (OSError, ValueError):
                got_line.append("")

        t = threading.Thread(target=talk, daemon=True)
        t.start()
        t.join(wait)
        late = t.is_alive()
        line = got_line[0] if got_line else ""
        if not line:
            self._stop()
            return {"ok": False, "error": "the OOTRR bridge did not answer in time, so it was started again" if late else "the OOTRR bridge stopped"}
        try:
            r = json.loads(line)
        except ValueError:
            r = None
        if not isinstance(r, dict):
            self._stop()
            return {"ok": False, "error": "the OOTRR bridge sent an answer that is not JSON"}
        return r

    def call(self, req: Dict[str, Any]) -> Dict[str, Any]:
        if self.bad:
            return {"ok": False, "error": self.bad}
        if self.p is None or self.p.poll() is not None:
            self._start()
            if self.p is None:
                return {"ok": False, "error": self.bad or "the OOTRR bridge stopped"}
        return self._ask(req, READ_WAIT)

    def close(self) -> None:
        if self.p is not None:
            try:
                self.p.stdin.close()
                self.p.wait(timeout=2)
            except Exception:
                pass
        self._stop()


class OOTRRCommands(ClientCommandProcessor):
    def _cmd_ootrr(self, action: str = "", choice: str = "") -> bool:
        """Show the link to the game. With a word after it: queue, pause, resume, skip [number], unskip, resend [number] or link."""
        ctx: OOTRRContext = self.ctx
        for line in ctx.command(action.lower(), choice.lower()):
            logger.info(line)
        return True


class View(NamedTuple):
    """A fixed copy of what one poll works from, so nothing that arrives during it can mix in."""
    room: Room
    entries: Tuple[Entry, ...]
    lost: Tuple[Tuple[int, int], ...]
    todo: FrozenSet[int]


class Poll(NamedTuple):
    status: str
    found: FrozenSet[int]
    goal: bool
    state: Dict[str, Optional[bool]]


NOTHING: FrozenSet[int] = frozenset()


class OOTRRContext(CommonContext):
    game = GAME
    items_handling = ITEMS_HANDLING
    command_processor = OOTRRCommands
    tags = set()

    def __init__(self, server_address: Optional[str], password: Optional[str], exe: str):
        super().__init__(server_address, password)
        self.bridge = Bridge(exe)
        self.room: Optional[Room] = None
        self.online = False
        self.entered = 0.0
        self.goal_sent: Optional[float] = None
        self.last: Dict[str, Optional[bool]] = {}
        self.starting_since: Optional[float] = None
        self.status = "Not connected to a room yet."

    async def server_auth(self, password_requested: bool = False) -> None:
        # CommonClient sends locations_checked and finished_game again on every Connected, before
        # on_package runs, and never clears them. Location ids are the same in every OOTRR room, so
        # a second room would get the first one's checks and its goal. This runs before Connected.
        # Room keeps what this room still has to be sent.
        self.locations_checked = set()
        self.finished_game = False
        self.online = False
        if password_requested and not self.password:
            await super().server_auth(password_requested)
        await self.get_username()
        await self.send_connect(game=self.game)

    def status_key(self) -> str:
        return f"_read_client_status_{self.team}_{self.slot}"

    def on_package(self, cmd: str, args: Dict[str, Any]) -> None:
        if cmd == "Connected":
            self.enter(args.get("slot_data") or {})
        elif cmd == "Retrieved" and self.online and self.room is not None and self.room.goal_due:
            if (args.get("keys") or {}).get(self.status_key()) == int(ClientStatus.CLIENT_GOAL):
                self.room.goal_due = False
                self.room.save()

    def enter(self, sd: Dict[str, Any]) -> None:
        key = str(sd.get("seed_key") or "")
        if self.room is None or self.room.seed_key != key:
            self.room = Room(key, room_file(key))
            self.last = {}
        room = self.room
        if "detect" in sd:
            raw = {n: (list(v[0]), list(v[1])) for n, v in sd["detect"].items()}
        else:
            raw = bundle(sd.get("preset", "default")).detect
        uses: Dict[str, int] = {}
        for f, k in raw.values():
            for x in set(f) | set(k):
                uses[x] = uses.get(x, 0) + 1
        ids = sd.get("ids") or {}
        detect: Dict[int, Tuple[List[str], List[str]]] = {}
        unknown: List[str] = []
        for n, (f, k) in raw.items():
            lid = ids.get(n, LOCATION_NAME_TO_ID.get(n))
            f = [x for x in f if not x.startswith(OTHER_FLAGS) and uses[x] == 1]
            k = [x for x in k if uses[x] == 1]
            if n in SKIPPED_CHECKS:
                f.append(SKIPPED_FLAG)
            if lid is None:
                unknown.append(n)
            elif f or k:
                detect[int(lid)] = (f, k)
        if unknown:
            logger.warning(f"OOTRR: this apworld does not have {len(unknown)} of this room's locations, for example {unknown[0]!r}, so their checks cannot be sent. Use the apworld this room was made with.")
        room.detect = detect
        room.spare = {int(i): [str(k) for k in ks] for i, ks in (sd.get("spare") or {}).items()}
        room.quiet = frozenset(str(k) for k in sd.get("quiet") or [])
        room.app = str(sd.get("app") or "")
        self.online = True
        self.entered = time.monotonic()
        self.goal_sent = None
        self.status = "Connected. Waiting for the game."

    async def disconnect(self, *args: Any, **kwargs: Any) -> None:
        self.online = False
        await super().disconnect(*args, **kwargs)

    async def connection_closed(self) -> None:
        self.online = False
        await super().connection_closed()

    def make_gui(self):
        from kvui import GameManager

        class OOTRRManager(GameManager):
            base_title = "OOTRR Client"

        return OOTRRManager

    def item_text(self, item: int) -> str:
        try:
            return str(self.item_names.lookup_in_game(item, GAME))
        except Exception:
            return f"item {item}"

    def view(self) -> Optional[View]:
        """Runs where the server's messages are handled, so it never sees half of one."""
        room = self.room
        if room is None:
            return None
        if self.online and self.slot is not None:
            room.items = tuple(self.items_received)
            room.done = frozenset(self.checked_locations)
            room.ids = room.done | frozenset(self.missing_locations)
            if room.unsent & room.done:
                room.unsent -= room.done
                room.save()
        entries, lost = received_entries(room.items, room.spare)
        return View(room, tuple(entries), tuple(lost), room.ids - room.done)

    def write(self, name: str, value: bool) -> Dict[str, Any]:
        return self.bridge.call({"op": "write", "name": name, "value": value})

    def poll(self, v: View) -> Poll:
        """Reads the game and asks it for an item. Runs on a worker thread."""
        room = v.room
        watch = {lid: d for lid, d in room.detect.items() if lid in v.todo}
        bools: List[str] = [seed_flag(room.seed_key), goal_flag(room.seed_key), PENDING, BUSY]
        objs: List[str] = []
        for f, k in watch.values():
            bools.extend(f)
            objs.extend(k)
        for e in v.entries:
            bools.extend((recv(e.key), got(e.key), open_flag(e.key)))
        r = self.bridge.call({"op": "read", "bools": bools, "keys": objs})
        if not r.get("ok"):
            return self.no_game(room, str(r.get("error")))
        self.starting_since = None
        state: Dict[str, Optional[bool]] = r["bools"]
        objects: Dict[str, Optional[bool]] = r["keys"]
        now = {lid for lid, (f, k) in watch.items() if any(state.get(x) for x in f) or any(objects.get(x) for x in k)}
        seed = state.get(seed_flag(room.seed_key))
        if not seed:
            self.forget_reads(room)
            if seed is None:
                return Poll("The running game does not have this slot's mod on. Build it from this room's .apootrr file, turn other OOTRR mods off and restart the game.", NOTHING, False, state)
            return Poll(self.unlinked(v, state, len(now)), NOTHING, False, state)
        if room.app and self.bridge.version and room.app != self.bridge.version and "version" not in room.warned:
            room.warned.add("version")
            logger.warning(f"OOTRR: this room was made with OOTRR {room.app}, and your OOTRR app is {self.bridge.version}. To build this room's mod again, use {room.app}.")
        # A check cannot be taken back, and a read during a save load can hold parts of two saves:
        # only what two reads in a row agree on counts.
        found, room.seen = frozenset(now & room.seen), now
        goal_now = bool(state.get(goal_flag(room.seed_key)))
        goal, room.goal_seen = goal_now and room.goal_seen, goal_now
        return Poll(self.hand_over(v, state) or "Linked to the game.", found, goal, state)

    @staticmethod
    def forget_reads(room: Room) -> None:
        room.seen = set()
        room.goal_seen = False
        room.busy_since = None

    def no_game(self, room: Room, error: str) -> Poll:
        self.forget_reads(room)
        if error == GONE and room.asked is not None:
            k, room.asked = room.asked, None
            n = room.crashes.get(k, 0) + 1
            room.crashes = {**room.crashes, k: n}
            room.save()
            if n >= CRASHES:
                logger.warning(f"OOTRR: the game closed {n} times while it was handing over the same item. If it crashed, type /ootrr skip before you start it again.")
        if NOT_READY in error:
            t = time.monotonic()
            if self.starting_since is None:
                self.starting_since = t
            if t - self.starting_since >= SLOW_START:
                error = "Longshot is open, but the client cannot read the game in it. Start the game. If it is already running, it must be version 1.1.1."
        else:
            self.starting_since = None
        return Poll(f"Waiting for the game: {error}", NOTHING, False, {})

    def unlinked(self, v: View, state: Dict[str, Optional[bool]], shown: int) -> str:
        room = v.room
        if room.link is None:
            return f"This slot's mod is on, but this save was not started with it. Start a new game, or load this slot's save. If this is the right save and it was saved with the mod off, type /ootrr link. It shows {shown} checks that are not sent yet."
        mode, room.link = room.link, None
        if mode == "keep":
            for e in v.entries:
                if state.get(got(e.key)) is False:
                    a = self.write(got(e.key), True)
                    if not a.get("ok"):
                        return f"The save could not be linked: {a.get('error')}"
        a = self.write(seed_flag(room.seed_key), True)
        if not a.get("ok"):
            return f"The save could not be linked: {a.get('error')}. Update the OOTRR app and try again."
        return "The save is linked. Save the game now to keep it linked."

    def hand_over(self, v: View, state: Dict[str, Optional[bool]]) -> Optional[str]:
        room = v.room
        self.warn(v, state)
        t = time.monotonic()
        if self.in_give(v, state, t):
            return None
        if room.asked is not None and state.get(got(room.asked)):
            if room.asked in room.crashes:
                room.crashes = {k: n for k, n in room.crashes.items() if k != room.asked}
                room.save()
            room.asked = None
        again, room.again = room.again, frozenset()
        for e in v.entries:
            if e.key in again and state.get(got(e.key)):
                self.write(got(e.key), False)
            if (room.paused or e.key in room.skipped) and state.get(recv(e.key)):
                self.write(recv(e.key), False)
        if room.paused:
            return "Linked to the game. Items are paused: type /ootrr resume to get them."
        known = [e.key for e in v.entries if e.key not in room.skipped and state.get(got(e.key)) is not None]
        k = room.deliver.next(known, state, t)
        if k is None:
            return None
        room.asked = k
        ask = [k]
        if k in room.quiet:
            # The mod hands over every quiet item it is asked for at once, without a window.
            ask += [x for x in known if x != k and x in room.quiet and state.get(got(x)) is False and not state.get(recv(x))]
        for name in [recv(x) for x in ask] + [PENDING]:
            a = self.write(name, True)
            if not a.get("ok"):
                return f"The game refused an item: {a.get('error')}"
        return None

    def warn(self, v: View, state: Dict[str, Optional[bool]]) -> None:
        room = v.room
        for x in v.lost:
            if x not in room.warned:
                room.warned.add(x)
                logger.warning(f"OOTRR cannot hand over {self.item_text(x[0])}, which the server sent itself: this slot's mod has no spare record left for it. The host can use /send_location on the place that holds one instead.")
        for e in v.entries:
            if state.get(got(e.key)) is None and e.key not in room.warned:
                room.warned.add(e.key)
                logger.warning(f"OOTRR cannot hand over {self.item_text(e.item)} ({e.what}): this slot's mod has no record for it. Build the mod again from this room's .apootrr file.")

    def in_give(self, v: View, state: Dict[str, Optional[bool]], t: float) -> bool:
        """True while the game plays an item get. The mod sets Open and Got of the item and Busy
        when the get starts, and clears Busy when the item is added, so a save holds both or
        neither. Busy that stays on means the get was cut off: its item is offered again."""
        room = v.room
        opened = [e.key for e in v.entries if state.get(open_flag(e.key))]
        if not state.get(BUSY):
            room.busy_since = None
            return False
        if room.busy_since is None:
            room.busy_since = t
        if t - room.busy_since < CUT_OFF:
            return True
        room.busy_since = None
        for k in opened:
            # Got goes first: the item is offered twice at worst, never lost.
            if not self.write(got(k), False).get("ok") or not self.write(open_flag(k), False).get("ok"):
                return True
        self.write(BUSY, False)
        return True

    def apply(self, v: View, p: Poll) -> List[Dict[str, Any]]:
        """Keeps what a poll found in the poll's own room, and returns what to send. Runs where
        the server's messages are handled."""
        room = v.room
        new = p.found - room.done - room.unsent
        goal = p.goal and not room.goal_due and not (room is self.room and self.finished_game)
        if new:
            room.unsent |= new
        if goal:
            room.goal_due = True
        if new or goal:
            room.save()
        if room is not self.room:
            return []
        self.last = p.state
        self.status = p.status if self.online else f"Not connected to the room. {p.status}"
        return self.due()

    def due(self) -> List[Dict[str, Any]]:
        room = self.room
        msgs: List[Dict[str, Any]] = []
        if room is None or not self.online or self.slot is None:
            return msgs
        send = sorted((room.unsent & set(self.missing_locations)) - self.locations_checked)
        if send:
            self.locations_checked.update(send)
            msgs.append({"cmd": "LocationChecks", "locations": send})
        t = time.monotonic()
        if room.goal_due and (self.goal_sent is None or t - self.goal_sent >= CONFIRM):
            self.goal_sent = t
            self.finished_game = True
            msgs.append({"cmd": "StatusUpdate", "status": ClientStatus.CLIENT_GOAL})
            msgs.append({"cmd": "Get", "keys": [self.status_key()]})
        return msgs

    def step(self) -> List[Dict[str, Any]]:
        v = self.view()
        return [] if v is None else self.apply(v, self.poll(v))

    def command(self, action: str, choice: str) -> List[str]:
        room = self.room
        if action == "":
            return [self.status]
        if room is None:
            return ["Connect to a room first."]
        v = self.view()
        entries: Sequence[Entry] = () if v is None else v.entries
        waiting = [e for e in entries if self.last.get(got(e.key)) is False]
        if action == "queue":
            if not waiting:
                return ["No items are waiting."]
            out = [f"{len(waiting)} items are waiting. Items are paused." if room.paused else f"{len(waiting)} items are waiting:"]
            out += [f"  {i}. {self.item_text(e.item)}{' (skipped)' if e.key in room.skipped else ''}" for i, e in enumerate(waiting[:LISTED], 1)]
            return out + ([f"  and {len(waiting) - LISTED} more"] if len(waiting) > LISTED else [])
        if action in ("pause", "resume"):
            room.paused = action == "pause"
            room.save()
            return ["Items are paused. Checks are still sent." if room.paused else "Items are handed over again."]
        if action == "skip":
            return self.skip(room, entries, waiting, choice)
        if action == "unskip":
            n = len(room.skipped)
            room.skipped = frozenset()
            room.save()
            return [f"Skipped items that will be handed over again: {n}."]
        if action == "resend":
            have = [e for e in entries if self.last.get(got(e.key))][-LISTED:]
            return self.resend(room, have, choice)
        if action == "link":
            return self.relink(room, choice)
        return [f"Unknown word: {action}. Use queue, pause, resume, skip, unskip, resend or link."]

    @staticmethod
    def numbered(rows: Sequence[Entry], choice: str) -> Optional[Entry]:
        return rows[int(choice) - 1] if choice.isdigit() and 1 <= int(choice) <= len(rows) else None

    def skip(self, room: Room, entries: Sequence[Entry], waiting: Sequence[Entry], choice: str) -> List[str]:
        if choice:
            e = self.numbered(waiting, choice)
        else:
            # After a crash the game is closed and nothing is known to be waiting: the item it
            # closed on is the one to skip.
            crashed = [x for x in entries if x.key == room.asked or x.key in room.crashes]
            e = next((x for x in crashed + list(waiting) if x.key not in room.skipped), None)
        if e is None:
            return ["There is nothing to skip. Type /ootrr queue for the waiting items, then /ootrr skip and a number."]
        room.skipped |= {e.key}
        room.crashes = {k: n for k, n in room.crashes.items() if k != e.key}
        if room.asked == e.key:
            room.asked = None
        room.save()
        return [f"{self.item_text(e.item)} is skipped until you type /ootrr unskip."]

    def resend(self, room: Room, have: Sequence[Entry], choice: str) -> List[str]:
        if not self.last.get(seed_flag(room.seed_key)):
            return ["The game is not linked, so nothing can be handed over again."]
        e = self.numbered(have, choice)
        if e is not None:
            room.again |= {e.key}
            return [f"{self.item_text(e.item)} will be handed over again."]
        if not have:
            return ["This save has no received items."]
        return ["The last items this save received:"] + [f"  {i}. {self.item_text(x.item)}" for i, x in enumerate(have, 1)] + ["If your game does not have one of them, type /ootrr resend and its number."]

    def relink(self, room: Room, choice: str) -> List[str]:
        if self.last.get(seed_flag(room.seed_key)) is not False:
            return ["There is no save to link. Start the game with this slot's mod on and load the save first. A linked save needs nothing."]
        if not self.online or time.monotonic() - self.entered < SETTLE:
            return ["Connect to the room and wait a few seconds first, so the client knows every item you received."]
        if choice in ("keep", "resend"):
            room.link = choice
            return ["Linking the save."]
        return [
            "Only link a save you played in this slot. Every check it shows is sent, and that cannot be undone.",
            "  /ootrr link keep: the save still has the items you received. None of them are handed over again.",
            "  /ootrr link resend: every item you received is handed over again. The save gets a second copy of any it still has.",
        ]


async def game_loop(ctx: OOTRRContext) -> None:
    shown = None
    while not ctx.exit_event.is_set():
        try:
            v = ctx.view()
            if v is not None:
                p = await asyncio.to_thread(ctx.poll, v)
                msgs = ctx.apply(v, p)
                if msgs:
                    await ctx.send_msgs(msgs)
        except Exception as e:
            logger.exception(e)
            ctx.status = f"Error: {e}"
        if ctx.status != shown:
            shown = ctx.status
            logger.info(f"OOTRR: {shown}")
        await asyncio.sleep(POLL)


def find_exe(given: Optional[str]) -> str:
    if given:
        return given
    try:
        from settings import get_settings
        return str(get_settings().ootrr_options.ootrr_exe)
    except Exception:
        return "ootrr.exe"


async def main(args) -> None:
    ctx = OOTRRContext(args.connect, args.password, find_exe(args.ootrr))
    ctx.auth = args.name
    ctx.server_task = asyncio.create_task(server_loop(ctx), name="server loop")
    if gui_enabled:
        ctx.run_gui()
    ctx.run_cli()
    ctx.game_task = asyncio.create_task(game_loop(ctx), name="game loop")
    await ctx.exit_event.wait()
    ctx.bridge.close()
    await ctx.shutdown()


def launch(*args: str) -> None:
    import colorama
    parser = get_base_parser(description="OOTRR Archipelago client")
    parser.add_argument("--name", default=None, help="Slot name to connect as.")
    parser.add_argument("--ootrr", default=None, help="Path to ootrr.exe.")
    parser.add_argument("url", nargs="?", help="Archipelago connection url")
    a = handle_url_arg(parser.parse_args(args))
    colorama.just_fix_windows_console()
    asyncio.run(main(a))
    colorama.deinit()
