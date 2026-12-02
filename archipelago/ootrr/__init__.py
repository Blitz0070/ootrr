import typing
import hashlib
import json
import os
import subprocess
import sys
import zipfile
from typing import Any, Dict, List, Mapping, Optional, Set

from BaseClasses import CollectionState, Item, ItemClassification, Location, LocationProgressType, Region
from Fill import FillError, fill_restrictive
from worlds.AutoWorld import LogicMixin, WebWorld, World
from worlds.Files import APPlayerContainer

import settings

from . import components as _components
from .logic import Bundle, Sweep
from .options import OOTRROptions
from .tables import FILLER, GAME, GIVE, ITEM_GROUPS, ITEM_NAME_TO_ID, LOCATION_NAME_TO_ID, QUIET, bundle, presets

PATCH_FORMAT = "ootrr-ap-patch"
PATCH_VERSION = 1
PATCH_EXT = ".apootrr"
PATCH_FILE = "patch.json"
# Records for items the server sends itself (/send, !getitem), for each item of the slot.
SPARE_PROGRESSION = 3
SPARE_OTHER = 1
# How often a world tries to place the items it places itself.
FILL_TRIES = 20


def record_key(*parts: Any) -> str:
    return hashlib.sha256("\0".join(str(p) for p in parts).encode("utf-8")).hexdigest()[:12]


def foreign_label(item: str, player: str) -> str:
    return "AP: " + record_key("foreign", player, item)


class OOTRRPatchFile(APPlayerContainer):
    """A slot's .apootrr file. Stored, not compressed: the OOTRR app reads it without an inflater.
    A room on archipelago.gg lists it for download because it is a player container."""
    game = GAME
    patch_file_ending = PATCH_EXT
    compression_method = zipfile.ZIP_STORED
    text: str = ""

    def write_contents(self, opened_zipfile: zipfile.ZipFile) -> None:
        super().write_contents(opened_zipfile)
        opened_zipfile.writestr(PATCH_FILE, self.text)


class OOTRRSettings(settings.Group):
    class Exe(settings.UserFilePath):
        """The OOTRR app (ootrr.exe). The client runs it to read the game and hand over items."""
        is_exe = True
        description = "OOTRR app (ootrr.exe)"

    ootrr_exe: Exe = Exe("ootrr.exe")


def export_custom(exe: str, text: str, seed: str) -> Bundle:
    import Utils
    try:
        st = os.stat(exe)
        build: str = f"{st.st_size}:{st.st_mtime_ns}"
    except OSError:
        build = ""
    key: str = hashlib.sha256(f"{text}\0{seed}\0{build}".encode("utf-8")).hexdigest()[:20]
    out: str = Utils.cache_path("ootrr", f"{key}.json")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    if not os.path.isfile(out):
        flags: int = subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0
        # A settings string that excludes many locations is too long for a command line.
        held: str = f"{out}.settings"
        try:
            with open(held, "w", encoding="utf-8") as f:
                f.write(text)
            r = subprocess.run([exe, "ap-export", "--settings", f"@{held}", "--seed", seed, "--out", out], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=600, creationflags=flags)
        except OSError as e:
            raise ValueError(f"OOTRR: could not run the OOTRR app at {exe}: {e}") from e
        finally:
            if os.path.isfile(held):
                os.remove(held)
        if r.returncode != 0 or not os.path.isfile(out):
            lines = (r.stderr or r.stdout or "").strip().splitlines()
            said: str = lines[-1] if lines else f"exit code {r.returncode}"
            raise ValueError(f"OOTRR: the OOTRR app refused these settings: {said}")
    with open(out, encoding="utf-8") as f:
        b = Bundle(json.load(f))
    unknown = [n for n in b.free_names if n not in LOCATION_NAME_TO_ID] + [n for n in set(b.pool) if n not in ITEM_NAME_TO_ID]
    if unknown:
        raise ValueError(f"OOTRR: the OOTRR app and this apworld are different versions ({len(unknown)} unknown names, for example {unknown[0]!r}). Use the apworld that comes with your OOTRR app")
    return b


class OOTRRItem(Item):
    game = GAME


class OOTRRLocation(Location):
    game = GAME


class OOTRRState(LogicMixin):
    _ootrr_sweeps: Dict[int, Sweep]

    def init_mixin(self, multiworld) -> None:
        self._ootrr_sweeps = {}

    def copy_mixin(self, new: CollectionState) -> CollectionState:
        new._ootrr_sweeps = dict(self._ootrr_sweeps)
        return new


class OOTRRWeb(WebWorld):
    theme = "grass"


class OOTRRWorld(World):
    """
    OOTRR is a randomizer for the Ocarina of Time remake. In Archipelago, the items of every
    shuffled chest, NPC reward and pickup can come from other games, and yours go to them.
    """

    game = GAME
    web = OOTRRWeb()
    options_dataclass = OOTRROptions
    options: OOTRROptions
    topology_present = False
    item_name_to_id = ITEM_NAME_TO_ID
    location_name_to_id = LOCATION_NAME_TO_ID
    item_name_groups = ITEM_GROUPS
    origin_region_name = "Menu"
    settings_key = "ootrr_options"
    settings: typing.ClassVar[OOTRRSettings]

    b: Bundle
    dead: List[str]
    pre_items: List[Item]
    own_only: Set[str]
    local_names: Set[str]

    def generate_early(self) -> None:
        bad: List[str] = sorted(n for n, k in self.options.start_inventory.value.items() if k > 0 and n not in GIVE)
        if bad:
            raise ValueError(f"OOTRR: {self.player_name}'s start_inventory has {', '.join(bad)}, which OOTRR cannot hand over. Remove it, or use the starting items of the OOTRR settings")
        text: str = str(self.options.settings_string.value or "").strip()
        if text:
            try:
                exe: str = str(self.settings.ootrr_exe)
            except FileNotFoundError as e:
                raise ValueError(f"OOTRR: {self.player_name} uses an OOTRR settings string, which needs the OOTRR app on this computer. Set ootrr_options.ootrr_exe in host.yaml") from e
            pid: str = "custom settings"
            self.b = export_custom(exe, text, f"ap{self.multiworld.seed}p{self.player}")
        else:
            pid = presets()[self.options.preset.value]["id"]
            self.b = bundle(pid)
            pid += " preset"
        held: Dict[str, int] = {}
        for n in self.b.pool:
            held[n] = held.get(n, 0) + 1
        full: Sweep = self.b.sweep(held)
        if not full.won:
            raise ValueError(f"OOTRR: {self.player_name}'s {pid} cannot be beaten with its own items")
        self.dead = [n for n in self.b.free_names if n not in full.reach]
        local = {n for n, m in self.b.meta.items() if m.get("local")}
        self.options.local_items.value |= local
        self.pre_items = []
        self.local_names = local

    def logic(self) -> Bundle:
        """This world's bundle. An item link's own world has none, so it uses its first player's."""
        b: Optional[Bundle] = self.__dict__.get("b")
        if b is None:
            first: int = min(self.multiworld.groups[self.player]["players"])
            b = self.b = self.multiworld.worlds[first].b
        return b

    def sweep(self, state: CollectionState) -> Sweep:
        s: Optional[Sweep] = state._ootrr_sweeps.get(self.player)
        if s is None:
            held: Dict[str, int] = {n: k for n, k in state.prog_items[self.player].items() if n in self.b.adv_names}
            s = self.b.sweep(held)
            state._ootrr_sweeps[self.player] = s
        return s

    def collect(self, state: CollectionState, item: Item) -> bool:
        changed: bool = super().collect(state, item)
        if changed:
            state._ootrr_sweeps.pop(self.player, None)
        return changed

    def remove(self, state: CollectionState, item: Item) -> bool:
        changed: bool = super().remove(state, item)
        if changed:
            state._ootrr_sweeps.pop(self.player, None)
        return changed

    def classify(self, name: str) -> ItemClassification:
        b: Bundle = self.logic()
        if name in b.adv_names:
            return ItemClassification.progression
        m: Optional[Dict[str, Any]] = b.meta.get(name)
        if m is None or m.get("junk"):
            return ItemClassification.filler
        return ItemClassification.useful

    def create_item(self, name: str) -> Item:
        return OOTRRItem(name, self.classify(name), self.item_name_to_id[name], self.player)

    def create_regions(self) -> None:
        menu: Region = Region("Menu", self.player, self.multiworld)
        self.multiworld.regions.append(menu)
        dead = set(self.dead)
        player: int = self.player
        self.own_only = set()
        for name in self.b.free_names:
            if name in dead:
                continue
            loc: OOTRRLocation = OOTRRLocation(player, name, self.location_name_to_id[name], menu)
            loc.access_rule = lambda state, n=name: n in self.sweep(state).reach
            deny: frozenset = self.b.deny[name]
            foreign: bool = bool(self.b.row[name]["foreign"]) and name not in self.b.blind
            if not foreign:
                self.own_only.add(name)
            if self.b.row[name].get("excluded"):
                loc.progress_type = LocationProgressType.EXCLUDED
            loc.item_rule = lambda item, deny=deny, foreign=foreign: (item.name not in deny) if item.player == player else foreign
            menu.locations.append(loc)
        self.multiworld.completion_condition[player] = lambda state: self.sweep(state).won

    def create_items(self) -> None:
        pool: List[str] = list(self.b.pool)
        for n in self.dead:
            pool.remove(self.b.pool[self.b.free_names.index(n)])
        forced = dict(self.b.forced)
        for loc, item in forced.items():
            if loc in self.dead:
                continue
            self.get_location(loc).place_locked_item(self.create_item(item))
            pool.remove(item)
        self.plando(pool, forced)
        local_dungeon = {n for n, m in self.b.meta.items() if m.get("local") and m.get("dungeon")}
        for n in pool:
            it: Item = self.create_item(n)
            if n in local_dungeon:
                self.pre_items.append(it)
            else:
                self.multiworld.itempool.append(it)

    def plando(self, pool: List[str], forced: Dict[str, str]) -> None:
        who: str = self.player_name
        for loc, item in dict(self.options.ootrr_plando.value or {}).items():
            loc, item = str(loc).strip(), str(item).strip()
            if loc not in self.b.free_names or loc in self.dead or loc in forced:
                raise ValueError(f"OOTRR: {who}'s plandomizer names {loc!r}, which these settings do not shuffle")
            if item not in pool:
                raise ValueError(f"OOTRR: {who}'s plandomizer puts {item!r} at {loc!r}, but {item!r} is not in {who}'s item pool, or every copy of it is already placed")
            spot: Location = self.get_location(loc)
            it: Item = self.create_item(item)
            if not spot.item_rule(it):
                raise ValueError(f"OOTRR: {who}'s plandomizer puts {item!r} at {loc!r}, which OOTRR does not allow there")
            spot.place_locked_item(it)
            pool.remove(item)

    def get_pre_fill_items(self) -> List[Item]:
        return list(self.pre_items)

    def check_links(self) -> None:
        """Items that an item link took out of this world's pool must be ones another world can send."""
        groups = self.multiworld.groups
        for loc in self.multiworld.get_filled_locations():
            it: Optional[Item] = loc.item
            if loc.player not in groups or it is None or it.player != self.player:
                continue
            if it.name in self.local_names or it.name not in GIVE:
                raise ValueError(f"OOTRR: {self.player_name}'s item link has {it.name}, which must stay in its own world with these settings. Take it out of the item_pool of that item link")

    def pre_fill(self) -> None:
        self.check_links()
        self.fill_first()
        self.fill_own_only()

    def fill_first(self) -> None:
        """Fills the spots that take only one kind of item, then places the dungeon items that stay
        home. An unlucky start can leave an item with no spot, so this tries again from scratch, as
        OOTRR's own generator does: an error here would stop the whole room."""
        spots: List[Location] = self.multiworld.get_unfilled_locations(self.player)
        pool: List[Item] = list(self.multiworld.itempool)
        mine: List[Item] = list(self.pre_items)
        for left in reversed(range(FILL_TRIES)):
            try:
                self.fill_special(True)
                self.fill_dungeons()
                self.fill_special(False)
                empty: List[str] = [l.name for l in spots if l.item is None and not self.b.row[l.name]["foreign"]]
                if empty:
                    raise ValueError(f"OOTRR: {self.player_name}'s {', '.join(empty)} take only some of {self.player_name}'s own items, and none of them fit there")
                return
            except (FillError, ValueError) as e:
                if not left:
                    # Archipelago's own error does not say whose settings stopped the room.
                    out: List[str] = sorted({it.name for it in mine + pool if it.player == self.player and it.location is None and (it in mine or it.name in self.b.bound)})
                    names: str = ", ".join(out[:5]) + (f" and {len(out) - 5} more" if len(out) > 5 else "")
                    why: str = f"have no spot for some of their own items ({names})" if out else "leave some of their own spots empty"
                    raise ValueError(f"OOTRR: {self.player_name}'s settings {why}. {self.player_name} can exclude fewer locations, or change where those items may go") from e
            for loc in spots:
                if loc.item is not None:
                    loc.item.location = None
                    loc.item = None
                    loc.locked = False
            self.multiworld.itempool = list(pool)
            self.pre_items = list(mine)

    def own_state(self, skip: Set[int]) -> CollectionState:
        """A state with this slot's items that have no spot yet, except `skip`. The fill adds the
        ones already placed here as it reaches them: counting them all let two items each wait
        behind the other, and the room could not be beaten."""
        state: CollectionState = CollectionState(self.multiworld)
        for it in self.multiworld.itempool + self.pre_items:
            if it.player == self.player and id(it) not in skip:
                state.collect(it, True)
        for loc in self.multiworld.get_filled_locations():
            it = loc.item
            # Plando can put one in another world, which this fill does not go through.
            if loc.player != self.player and it is not None and it.player == self.player and id(it) not in skip:
                state.collect(it, True)
        return state

    def fill_special(self, bound: bool) -> None:
        """Fills the spots that take only one kind of item, such as the bosses when they give only
        Stones and Medallions, or the song spots when songs stay on them. `bound` places only the
        items that fit nowhere else, also the ones no rule asks for. They come first: one of the
        song spots is in the Ice Cavern, and its Map there would leave a song with no spot."""
        spots: List[Location] = [l for l in self.multiworld.get_unfilled_locations(self.player) if not self.b.row[l.name]["foreign"]]
        fit: List[Item] = [it for it in self.multiworld.itempool if it.player == self.player and any(l.item_rule(it) for l in spots) and not (bound and it.name not in self.b.bound)]
        if not spots or not fit:
            return
        self.random.shuffle(spots)
        self.random.shuffle(fit)
        # The fill takes from the end, and progression needs the room more.
        fit.sort(key=lambda it: it.advancement)
        skip: Set[int] = {id(x) for x in fit}
        self.multiworld.itempool = [it for it in self.multiworld.itempool if id(it) not in skip]
        fill_restrictive(self.multiworld, self.own_state(skip), spots, fit, single_player_placement=True, lock=True, allow_partial=True, allow_excluded=True, name="OOTRR special spots")
        self.multiworld.itempool.extend(fit)

    def fill_own_only(self) -> None:
        spots: List[Location] = [l for l in self.multiworld.get_unfilled_locations(self.player) if l.name in self.own_only]
        if not spots:
            return
        self.random.shuffle(spots)
        mine: List[Item] = [it for it in self.multiworld.itempool if it.player == self.player and not it.advancement]
        self.fill_own_progression(spots, len(mine))
        free: List[Location] = [l for l in spots if l.item is None]
        # Excluded spots pick first, so that they get plain filler while there is some.
        free.sort(key=lambda l: l.progress_type != LocationProgressType.EXCLUDED)
        self.random.shuffle(mine)
        placed: Set[int] = set()
        for loc in free:
            plain: bool = loc.progress_type == LocationProgressType.EXCLUDED
            fits: List[int] = [k for k, x in enumerate(mine) if loc.item_rule(x)] if plain else []
            k: Optional[int] = next((k for k in fits if not mine[k].useful), None)
            if k is None:
                k = next((k for k, x in enumerate(mine) if loc.item_rule(x)), None)
            if k is None:
                continue
            it: Item = mine.pop(k)
            placed.add(id(it))
            loc.place_locked_item(it)
        self.multiworld.itempool = [it for it in self.multiworld.itempool if id(it) not in placed]

    def fill_own_progression(self, spots: List[Location], others: int) -> None:
        """Puts progression at the own-only spots. They get the share of progression the slot's whole
        pool has, so an NPC is as likely to matter as a chest, or more when the slot does not have
        enough other items (`others`) for the rest. Excluded spots get none."""
        away: Set[str] = set(self.options.non_local_items.value)
        pool: List[Item] = [it for it in self.multiworld.itempool if it.player == self.player]
        prog: List[Item] = [it for it in pool if it.advancement and it.name not in away]
        open_: List[Location] = [l for l in spots if l.progress_type != LocationProgressType.EXCLUDED]
        first: int = sum(l.progress_type == LocationProgressType.PRIORITY for l in open_)
        share: int = round(len(open_) * len(prog) / len(pool)) if pool else 0
        want: int = min(len(open_), max(share, first, len(spots) - others))
        # Priority spots come first: the fill tries the spots in order.
        self.random.shuffle(open_)
        open_.sort(key=lambda l: l.progress_type != LocationProgressType.PRIORITY)
        self.random.shuffle(prog)
        while want > 0 and prog:
            take: List[Item] = prog[:want]
            prog = prog[want:]
            skip: Set[int] = {id(x) for x in take}
            self.multiworld.itempool = [it for it in self.multiworld.itempool if id(it) not in skip]
            free: List[Location] = [l for l in open_ if l.item is None]
            fill_restrictive(self.multiworld, self.own_state(skip), free, take, single_player_placement=True, lock=True, allow_partial=True, name="OOTRR own items")
            want -= len(skip) - len(take)
            self.multiworld.itempool.extend(take)

    def fill_dungeons(self) -> None:
        if not self.pre_items:
            return
        held = set(id(i) for i in self.pre_items)
        state: CollectionState = self.own_state(held)
        items: List[Item] = sorted(self.pre_items, key=lambda i: (not i.advancement, i.name))
        locs: List[Location] = [l for l in self.multiworld.get_unfilled_locations(self.player)]
        self.random.shuffle(locs)
        fill_restrictive(self.multiworld, state, locs, items, single_player_placement=True, lock=True, allow_excluded=True, name="OOTRR dungeon items")
        if items:
            raise ValueError(f"OOTRR: {len(items)} dungeon items found no place in their dungeon")
        self.pre_items = []

    def get_filler_item_name(self) -> str:
        return FILLER

    def patch(self) -> Dict[str, Any]:
        mw = self.multiworld
        placements: Dict[str, str] = {}
        foreign: Dict[str, Dict[str, Any]] = {}
        for loc in mw.get_locations(self.player):
            it: Optional[Item] = loc.item
            if it is None:
                continue
            if it.player == self.player:
                placements[loc.name] = it.name
            else:
                who: str = mw.player_name[it.player]
                placements[loc.name] = foreign_label(it.name, who)
                foreign[loc.name] = {"item": it.name, "player": who, "game": it.game, "progression": bool(it.advancement)}
        for n in self.dead:
            placements[n] = self.b.pool[self.b.free_names.index(n)]
        remote: List[Dict[str, Any]] = []
        links: Set[int] = {g for g, x in mw.groups.items() if self.player in x["players"]}
        for loc in mw.get_locations():
            it = loc.item
            if it is None or it.code is None or loc.address is None:
                continue
            # The server sends a linked item to every player of its link, whoever finds it.
            if it.player not in links and (it.player != self.player or loc.player == self.player):
                continue
            remote.append({"key": record_key(loc.player, loc.address), "item": it.name, "player": mw.player_name[loc.player], "location": loc.name})
        remote.sort(key=lambda r: r["key"])
        start: List[Dict[str, Any]] = [{"key": record_key("start", k), "item": it.name} for k, it in enumerate(mw.precollected_items[self.player])]
        ids: Dict[str, int] = {l.name: l.address for l in mw.get_locations(self.player) if l.address is not None}
        return {
            "format": PATCH_FORMAT,
            "version": PATCH_VERSION,
            "app": self.b.app,
            "game": GAME,
            "preset": self.b.preset,
            "settings": self.b.settings,
            "seed": self.b.seed,
            "seed_name": mw.seed_name,
            "player": self.player,
            "slot": mw.player_name[self.player],
            "seed_key": self.seed_key(),
            "placements": dict(sorted(placements.items())),
            "foreign": dict(sorted(foreign.items())),
            "remote": remote,
            "start": start,
            "extra": [{"key": k, "item": n} for n, keys in self.spares().items() for k in keys],
            "location_ids": dict(sorted(ids.items())),
        }

    def spares(self) -> Dict[str, List[str]]:
        out: Dict[str, List[str]] = {}
        for n in sorted(set(self.b.pool) | {FILLER}):
            if n in GIVE and n not in self.local_names:
                many: int = SPARE_PROGRESSION if n in self.b.adv_names else SPARE_OTHER
                out[n] = [record_key("spare", n, k) for k in range(many)]
        return out

    def seed_key(self) -> str:
        return record_key("archipelago", self.multiworld.seed_name, self.player)

    def generate_output(self, output_directory: str) -> None:
        path: str = os.path.join(output_directory, self.multiworld.get_out_file_name_base(self.player) + PATCH_EXT)
        f: OOTRRPatchFile = OOTRRPatchFile(path, self.player, self.player_name)
        f.text = json.dumps(self.patch(), ensure_ascii=False, indent=1)
        f.write()

    def fill_slot_data(self) -> Mapping[str, Any]:
        patch: Dict[str, Any] = self.patch()
        detect: Dict[str, List[List[str]]] = {}
        for loc in self.multiworld.get_locations(self.player):
            f, k = self.b.detect.get(loc.name, ([], []))
            if loc.address is not None and (f or k):
                detect[loc.name] = [list(f), list(k)]
        return {
            "patch_version": PATCH_VERSION,
            "app": self.b.app,
            "preset": self.b.preset,
            "seed_key": self.seed_key(),
            "detect": detect,
            "ids": {n: self.location_name_to_id[n] for n in detect},
            "spare": {str(self.item_name_to_id[n]): keys for n, keys in self.spares().items()},
            "quiet": [r["key"] for r in patch["remote"] + patch["start"] + patch["extra"] if r["item"] in QUIET],
        }
