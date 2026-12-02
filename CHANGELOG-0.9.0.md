# OOTRR 0.9 Patch Notes

**Note:** Seeds from older versions won't match, and many locations have been renamed. Finish current seeds first, and check your plandomizer files.

## Added
- **Archipelago multiworld support**
  - New Archipelago page in the app for setup, player files, mod builds and opening the client
  - The website can make player files and build mods, but you need the desktop app to play in a room
  - Items for other players appear as an Archipelago medallion
  - Songs, NPC gifts, cows and story checks can now hold other players' items
  - Item links, excluded and priority locations work, and Gossip Stones and hints name other players' items
  - Player files are `.apootrr` containers that archipelago.gg can offer for download
  - Checks found while offline are kept until the server has them
  - Limits for now: no entrance shuffle or DeathLink, a few shops and minigames only hold your own items, and only Recomp projects such as Longshot are supported (no emulators)
- **Race seeds**: no spoiler log, and five icons on the title screen to check seeds match
- Races (Pre-Release Ruleset) preset
- **Items can now go almost anywhere**
- **Ice Traps** (1 to 10, off by default)
- **Shuffled adult trade items**, tradeable in any order
- **Threads of Time dungeon key and Boss Key tracker**
- **Quick gear switching**: hold D-pad up for masks and the Lens of Truth, hold D-pad down for boots
- **Merge seeds with your other mods** on the new Mods page
- Every build downloads as a zip
- Skip Zelda Meeting
- Shuffle Weird Egg and Shuffle Gerudo Membership Card settings
- Full Wallets
- Bunny Hood as a starting item
- **Medallions as a Rainbow Bridge and Ganon's Boss Key condition**
- Skulltulas by day
- Night Gold Skulltulas expect Sun's Song
- **Free Scarecrow's Song**
- **Skip the tower escape**
- Skip area intros
- Disable low-health warnings
- Experimental difficulty options: one-hit kills, Enemy randomizer, Random fuses, Shorter timers, harder cucco game, roaming Volvagia
- Many more recolourable parts, and separate colours for parts of the tunics
- No Music option, and music shuffle now covers more areas
- Seed files (`Seed.ootrr`) and Import > Open a seed file
- Automatic nightly builds, plus a website version that follows them

## Changed
- **Dungeon items show which dungeon they belong to**
- **Own dungeon small keys are placed by the logic**
- Skip first pickup text now covers Nuts, Sticks, Bombs and Bombchus
- Skippable cutscenes' "All locks, fewer talks" choice also cuts six explanation scenes, such as the Kokiri Shop shield lesson
- No ammo drops is now Limited ammo
- **Fishing: any fish wins the prize**
- Skull Kids' Ocarina game: one round of six notes
- **Dampé's race: one race is enough**
- Dampé's gravedigging: your first dig in a Heart Piece spot gives the check
- Goron City spinning pot Heart Piece is now shuffled
- Ruto's Letter is always shuffled
- Time of day always passes
- Mido's post-Deku Tree scene is skipped
- Invisible walls at Zora's River removed
- **Shop spots renamed by shelf position, special deals sell once, and the Cheap price range is 0 to 95 rupees**
- Child Link can always buy tunics
- **The Door of Time no longer depends on meeting Zelda**
- **Open Forest acts as if the Deku Tree is beaten**
- Rescuing the carpenters repairs the Gerudo Valley bridge
- **All adult trade timers removed, including Biggoron's wait**
- Link the Goron keeps rolling until you stop him with a bomb
- The Forest Temple Bow room and the Spirit Temple statue room door start open on new files
- **Logic: seven more dungeons matched to the remake, and 144 N64-only checks removed**
- Logic: only Bombs count as explosives, Nayru's Love can replace tunics, and Magic Beans are tracked
- Excluded locations only get rupees or a little ammo, and they no longer stop seeds from generating
- Silver Rupees now needs Return with Navi
- **Seed generation is about 3x faster, and mod builds are faster**
- Builds are named `zz_OOTRR-<seed>`, so they load last in Longshot
- The mod folder and Delete other seeds options are gone from Configuration
- New app icon

## Fixed
- **Blue warps changing Link's age, and leading to the wrong place in dungeon entrance shuffle** (regenerate older dungeon entrance shuffle seeds)
- **Silver Rupee rooms opening without the five Silver Rupee items**
- Freeze entering Kakariko for the Nocturne of Shadow
- Softlock in the Forest Temple Bow room
- Fire Temple Boss Key chest stuck locked
- Navi trips stopping the game from saving
- Sun stuck over Death Mountain
- Lake Hylia gate opening by itself in dungeon entrance shuffle
- Jabu-Jabu taking you to the wrong dungeon in dungeon entrance shuffle
- Chest size not matching the contents
- Items looking too big or sinking into the ground or shelf
- Shuffled cows not giving progressive upgrades or Talon's milk bottle
- Dungeon items at shuffled cows and frog songs being counted wrong
- Chests showing ammo instead of a Blue Rupee when you don't have the bag
- Shop shelves showing the count of the old goods
- The Bean Merchant talking about beans while selling another item
- The windmill man checking for Song of Storms instead of his lesson when songs are shuffled
- Builds failing with an upgrade at the Crater scrub and Scrubs (menu) on
- Built-in presets failing to make seeds
- `.nup` and `.nx` builds failing with some settings
- Crashes from mod file paths that were too long

## Thanks

This update includes work from Dean Rather, Matthew-Whisenant, mmmick, Ontico, OruizGl and REALAZK. Thank you to everyone who tested the nightlies and reported bugs. The Archipelago support builds on ideas from Moz's OotrR.
