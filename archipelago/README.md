# OOTRR in Archipelago

OOTRR can play as one game in an Archipelago multiworld. The items of your shuffled chests, NPC rewards, pickups, pots, Gold Skulltulas and shops can belong to other players, and their games can hold yours. This support is experimental. The first test card passed in Longshot on 2026-11-24.

## What you need

- Archipelago 0.6.7 or newer.
- `ootrr.apworld`. The app's Archipelago page installs it or saves it for you; `tools/build_apworld.py` builds the same file from this folder.
- The OOTRR app (`ootrr.exe`) of the same version as the apworld.
- Your game dump and Longshot, as for a normal OOTRR seed.

## The quick way: the app's Archipelago page

The OOTRR app has an **Archipelago** page (in the menu, under Configuration) that does the steps below for you:

1. **Set up Archipelago:** pick your Archipelago folder. The app puts the OOTRR world in `custom_worlds` and writes its own place into `host.yaml`. Do it again after you update the app.
2. **Make your player file:** type your player name and save the file. It names the preset your settings match, or carries your settings string. The host's copy of the world can be saved from here too.
3. **Build your mod:** open the `.apootrr` file the host sent you. The mod goes to the mod folder of the Configuration page.
4. **Play:** type the room's address and open the OOTRR Client.

## Steps by hand

1. Put `ootrr.apworld` in Archipelago's `custom_worlds` folder.
2. Write your player file with `game: OOTRR` and pick a preset:

   ```yaml
   name: YourName
   game: OOTRR
   OOTRR:
     preset: default
   ```

   The presets are OOTRR's own: `default`, `easy`, `keysanity`, `full_shuffle` and `open_world`.

   To use your own settings instead, copy the settings string from the OOTRR app:

   ```yaml
   OOTRR:
     settings_string: "<your OOTRR settings string>"
   ```

   The settings string replaces the preset. The computer that generates the room then runs the OOTRR app to work out your world, so the host needs `ootrr.exe` and its path under `ootrr_options` in `host.yaml` (Archipelago asks for it the first time).
3. The host generates the multiworld as usual. Each OOTRR player gets a `.apootrr` file in the output. A room on archipelago.gg also offers it for download.
4. Build your mod from it:

   ```
   ootrr ap-build <your file>.apootrr <romfs folder> <Longshot mods folder>
   ```

   The build checks the file with OOTRR's own logic first and refuses a world it cannot beat. Use the same OOTRR version for the whole room: a build from another version can be refused, and the message names the version you need.
5. Install the mod and start a new save. The mod marks the save with your slot's seed.
6. Open the Archipelago Launcher and start **OOTRR Client**. Connect to the room with your slot name. The first time, it asks where `ootrr.exe` is.

## The client's commands

| Command | What it does |
|---|---|
| `/ootrr` | Shows the link to the game. |
| `/ootrr queue` | Lists the items that are waiting. |
| `/ootrr pause`, `/ootrr resume` | Stops and starts items. Checks are still sent while items are paused. |
| `/ootrr skip`, `/ootrr skip 3` | Skips an item until you type `/ootrr unskip`. With no number, it skips the item the game closed on or the next one. Use it when an item crashes the game. |
| `/ootrr resend`, `/ootrr resend 3` | Lists the last items this save received, or hands one over again. |
| `/ootrr link` | Links a save again after it was saved with the mod off. It explains the choices first. |

## How it works

- **Checks** are read from the running game's memory. Chests use their own opened flags. Pickups and Gold Skulltulas use the flags and object keys OOTRR's tracker knows. A Gold Skulltula's check is sent when you pick up what it leaves, not when you kill it. Pots, crates, beehives, rocks and grass use the key the game saves when they break. Shop deals use the shop's sold counters, which a deal keeps for good. NPC, song, scene and cow checks get their own saved flag from the mod, set right before the item is given. With Skip Zelda Meeting, Zelda's Letter and Impa's song are given at new game, so their checks are sent as soon as the client is linked to the save. A check must show in two reads in a row before it is sent. A location OOTRR cannot see holds only your own items.
- **Items from other worlds** are handed over by the mod. The client sets a flag in memory, the mod plays the item get, and a saved flag keeps that you have the item. Rupees are added at once, with no item get. Items wait while another event plays, while you ride, and while a minigame timer runs.
- **Older saves:** each save holds its own list of the items it has, so an older save gets back only what it is missing. Your own items are not sent again, because their check is also open again in that save.
- **While you are not connected,** the client keeps watching the game it was linked to. It sends the checks and the goal it saw when you connect again, also after a restart.
- **Another room:** you can connect to another room in the same client. Nothing from the first room goes to the second.
- **Items for other players** show as an Archipelago item with the item's name and its player: a gold ring around the logo's six colours. Picking one up always shows its text, and it never goes in your inventory, so a shop can sell several with the same name. Gossip Stones and character hints use the same names, and also tell you which of your items are in another world.
- **Items the server sends** (`/send`, `!getitem`) use spare records in the mod: three for each progression item and one for each other item that can leave your world. When they run out, the client says so, and the host can use `/send_location`.
- **Item links** work. An item link cannot use an item that must stay in its own world.
- **Excluded and priority locations:** progression is kept off excluded locations where OOTRR fills the spots itself, except dungeon items that have nowhere else to go. Locations excluded in the OOTRR settings are excluded in Archipelago too.

## Limits for now

- Only Longshot can be linked, with game version 1.1.1. The web version of OOTRR can build the mod but cannot link to the game.
- DeathLink is not supported.
- Use the same OOTRR version to make the room and build the mods. Since `0.9.0-nightly.20261129.30`, an `.apootrr` file is a zip. An older app or an old browser tab cannot open it and says `unexpected character at byte 0`. Update the app or reload the page.
- A settings string needs the OOTRR app on the computer that generates the room.
- The client cannot see these checks yet: Medigoron, the Death Mountain Crater Deku Scrub, the frogs' songs and bug game, and the Gerudo Fortress cow. They hold only your own items. Progression can be there too, at the same rate as in your whole item pool.
- A pot, crate, beehive, rock or grass tuft sends its check when it breaks. The other player gets the item even if you do not pick it up.
- Other players' items on the ground, in breakables, at Gold Skulltulas and in shops are new in world version 0.4.0. They were first played in a room of two on 2026-11-30.
- A room keeps the rules it was generated with. Only a new room puts other players' items at these spots. Updating the world in an older room still fixes when its Gold Skulltulas are sent, and sends the checks that Skip Zelda Meeting gives (world 0.4.1).
- Dungeon items stay in their own world unless their setting is Anywhere. Hideout keys, key rings and Silver Rupees always stay.
- With Songs set to Song locations, songs stay in their own world.
- Two players cannot share a slot: an item you find in your own world is not sent to the other player.
- `start_inventory` takes only items that another world could send. For others, use the starting items of the OOTRR settings.

## Tests

`tests/test_logic.py` needs only Python. `tests/test_client.py`, `tests/test_room.py` and `tests/test_fill.py` need Archipelago's modules on the path, and the world's `data` folder from `ootrr ap-export archipelago/ootrr/data`. To fill other settings too, set `OOTRR_AP_FILL` to a folder of bundles from `ootrr ap-export --settings` or `--roll`.
