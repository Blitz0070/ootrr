# OOTRR 0.9.0

**The short version:** you can play OOTRR in Archipelago multiworlds and make race seeds that nobody can peek at. Any item can now be at almost any shuffled spot. There are Ice Traps, shuffled adult trade items and a dungeon key tracker. Much more of the story can be done in any order, the logic has had another big pass, and many softlocks are fixed.

## Before you update

- **Finish your current seeds and races on the version that made them.** The same seed and settings give a different result now.
- **Many locations have new names.** If your plandomizer file or settings name a location, check that name.

## The big new features

### Archipelago

- Play OOTRR in a multiworld with other people and other games. Items that belong to other players appear as an Archipelago medallion.
- The app's new **Archipelago** page helps you set it up, make your player file, build your mod and open the client.
- You can use a preset or your own settings. Cosmetics and plandomizer entries work too.
- The website can make your player file and build your mod. To play in a room, you still need the desktop app.
- **Limits for now:**
  - There is no entrance shuffle or DeathLink.
  - Other players' items can be in chests, on the ground, in pots and other breakables, on Gold Skulltulas and in shops. Songs, NPC gifts, boss rewards and some other spots can only hold your own items.
  - No support for any Emulator (Only Recomp Projects such as Longshot are supported and tested).

### Race seeds

- Turn on **Generate a race seed** on the Configuration page. The app makes no spoiler log and never shows where items are, even to the person who made the seed.
- Share the race file (`Seed.ootrr`). Everyone who builds it gets the same seed.
- Five item icons under the title screen logo let players check that their seeds match.
- The new **Races (Pre-Release Ruleset)** preset has the current race settings. You still need to turn on the race seed option yourself.

### Items can be almost anywhere

- Almost all the old limits on which items could go where are gone.
- Dungeon items on the ground, in pots or in shops belong to the right dungeon and show its name, for example "Small Key (Fire Temple)".
- With small keys set to **Own dungeon**, the logic decides where they go, so they can be in more places. For this mode, the Fire Temple's Boss Key loop door starts unlocked and one Fire key is removed from the pool.

### Ice Traps

- This new setting is off by default. It turns 1 to 10 junk items into traps that look like something useful, then freeze Link and give nothing.
- It also turns six of the game's own trap chests into normal chests with shuffled items.
- In shops, a small spelling mistake in the name can give a trap away. The spoiler log lists each trap and what it looks like.

### Shuffled adult trade items

- The ten adult trade items, from the Pocket Cucco to the Claim Check, can be anywhere. You can trade them in any order.
- One trade item is active at a time. Press A on the trade slot in the menu to switch. Grog and Fado appear depending on which one is active.
- Child Link only sees child trade items, and adult Link only sees adult ones.

### Threads of Time tracker

- Threads of Time now shows your small keys and Boss Key for each dungeon, including how many keys you have found in total. It replaces the game's own quest list, and the "next objective" pop-ups are gone.
- When Medallions, or Stones and Medallions, unlock the Rainbow Bridge or Ganon's Boss Key, a card tells you when you have enough.

### Merging with your other mods *(experimental)*

- On the Mods page you can pick the folder your other mods are in. The seed is merged with the mods that are on, so text, model and voice mods keep working next to it.
- Every build can be downloaded as a zip.
- Builds are now named `zz_OOTRR-<seed>`, because Longshot serves a shared file from the mod lowest in its list.

## More new settings

**World and items**
- **Skip Zelda Meeting:** start after the castle visit, with the checks for Zelda's Letter and Impa's song already given.
- **Shuffle Weird Egg** and **Gerudo Membership Card:** choose whether each one is shuffled. Both are on by default when Story and NPC rewards are shuffled.
- **Full Wallets:** start with a full wallet. Each wallet upgrade comes full too.
- **Starting items:** the Bunny Hood is now available.
- **Medallions** can now open the Rainbow Bridge. They can also unlock Ganon's Boss Key through the Light Arrows Cutscene.
- **Silver Rupees:** a Silver Rupee room now opens only when you hold all five of its Silver Rupee items. Threads of Time shows each room's count, and the Ice Cavern gate lights one gem for each one you hold. The setting needs Return with Navi.
- **Pots, rocks, bushes and beehives:** shuffling them works better, but it is still very experimental.
- **Coloured keys:** when keys can be outside their dungeon, small keys and Boss Keys are coloured by dungeon.

**Time savers and comfort**
- **Skulltulas by day:** Gold Skulltulas that only come out at night are there all day.
- **Night Gold Skulltulas expect Sun's Song:** the logic waits until you can play Sun's Song before it expects you to get them.
- **Free Scarecrow's Song:** take out your Ocarina at one of Pierre's spots and he appears.
- **Skip the tower escape:** go straight from Ganondorf to Ganon. If you leave it off, the logic now expects you to have the Longshot.
- **Skip area intros:** skip the short scenes that show an area the first time you visit.
- **Skippable cutscenes:** the last choice, now called **All locks, fewer talks**, also cuts six explanation scenes: the bean planting talk, the Kokiri Shop shield lesson, and the speeches after the Silver Scale, Weird Egg, Pocket Egg and milk gifts.
- More story scenes inside the temples are skipped.
- **Skip first pickup text** now also covers Deku Nuts, Deku Sticks, Bombs and Bombchus.
- **Disable low-health warnings:** no beeping, flashing hearts or tired pose.

**Difficulty** *(experimental, everything is off by default)*
- **Damage Link takes** goes up to one-hit kills.
- You can also turn on the **Enemy randomizer**, **Random fuses**, **Shorter timers**, a **harder cucco game** at Lon Lon Ranch, and Volvagia roaming Hyrule Field as an unfinished extra.
- **No ammo drops** is now **Limited ammo**. Some boss fights still give you the ammo you need.
- The random enemy size options are in the menu but don't work yet.

**Cosmetics**
- You can recolour many more parts, including eyebrows, sword blades, shield details, gauntlets and Goron's Bracelet. Parts of the tunics can have separate colours.
- Music shuffle covers more areas and has a new **No Music** option.

## Always-on improvements

- **Quick gear switching:** hold D-pad up to switch between your masks and the Lens of Truth, or D-pad down to switch between the Iron and Hover Boots. A tap works as before. Link no longer hops when he changes boots.
- **Fishing:** any fish wins the prize.
- **Skull Kids' Ocarina game:** win one round of six notes to get the check.
- **Dampé's race:** you only need one race. It gives you the first reward, and the Heart Piece check is on the ground at the finish.
- **Dampé's gravedigging tour:** your first dig in one of the three spots that can hold the Heart Piece always gives you the check, with no second fee.
- **Goron City's spinning pot:** its Heart Piece is now a shuffled check when Story and NPC rewards are shuffled.
- **Ruto's Letter** is always shuffled.
- **Time of day:** time always passes. The setting to turn this off is gone.
- **Mido:** his scene after the Deku Tree is skipped.
- **Zora's River:** the invisible walls beside the front boulders are gone.

## Shops

- Shop locations are named by their place on the shelf, for example **KF Shop Right Side Top Left**.
- Special deals can sell nearly any item, and each deal sells once. Deals fill the right side of the shop first.
- The **Starting Wallet** price range is now **Cheap** (0 to 95 rupees), so you never need a wallet upgrade to buy those deals.
- Child Link can always buy tunics.
- Shelves show the count of what they sell. Bottle deals sell as new bottles, and the Potion Shop keeper explains why a sale is refused.
- Shops sell the next Hookshot, Bow and Slingshot upgrade correctly when you already own one.
- Ammo found without its bag is a Blue Rupee, and chests now show a Blue Rupee too. Shops and Medigoron no longer sell Bombs to a player without a Bomb Bag.

## More freedom in the story

- **Castle and Door of Time:** the Door of Time no longer depends on meeting Zelda. Doing the castle visit late no longer moves other quests back.
- **Open Forest:** the Kokiri act as if you have beaten the Deku Tree from the start. Mido keeps his Kokiri Sword hint until you beat Gohma, but he doesn't block the way.
- **Gerudo Valley bridge:** rescuing the carpenters repairs it, unless your settings already have it open. The Membership Card alone no longer does. The fortress guards still follow the card.
- **Rescue one carpenter:** the guard's reward is no longer always the Membership Card. If the card is shuffled, her reward is random.
- **Adult trade quest:** all timers are gone, and so is Biggoron's three-day wait. Anju no longer needs Talon or Epona's quest to move forward.
- **Link the Goron:** he keeps rolling until you stop him with a bomb, however far you are in the Fire Temple quest.

## Logic

- **More dungeons checked against the remake:** the Deku Tree, Dodongo's Cavern, Jabu-Jabu's Belly, Ice Cavern, Gerudo Training Ground, Spirit Temple and Ganon's Castle. The dungeons rebuilt in 0.8.2 were corrected too.
- **Overworld:** many rules were fixed, and 144 checks that only existed in the N64 version were removed from the logic. Location names now match where things are in the remake.
- **Explosives:** only Bombs count.
- **Tunics:** in some hot or underwater areas, the logic can expect Nayru's Love and Magic instead of a tunic.
- **Magic Beans:** beans bought from the salesman count in the logic, so checks that need them can be required.
- **Excluded locations:** they are always shuffled and now only get rupees or a little ammo. Excluding them no longer stops a seed from being made.

## Important fixes

**Crashes, freezes and softlocks**
- Link no longer freezes when he enters Kakariko for the Nocturne of Shadow.
- You can no longer get trapped in the Forest Temple's Bow room without the Bow.
- The Fire Temple's Boss Key chest is no longer stuck locked.
- Goron City's spinning pot no longer crashes the game or gives its Heart Piece for free.
- A small key at Impa's song no longer stops Zelda's meeting.
- A Boss Key on its Vanilla spot opens its door again when the other key setting is Removed.

**Items and gifts**
- Shuffled cows give Talon's milk bottle, and a dungeon item at a cow or a frog song is counted once.
- Great Fairies, Medigoron, the frogs and story chests give progressive upgrades correctly.
- Full Wallets fills a wallet picked up off the ground.
- The adult trade quest no longer locks child Link out of the Weird Egg. Malon's and Anju's gifts are no longer blocked by other quests.
- Free Scarecrow's Song no longer opens the Sacred Forest Meadow storms grotto without the Song of Storms.
- The Gerudo Hideout pots are in the right rooms, with the right names and rules.

**World and travel**
- Returning with Navi no longer stops the game from saving. She also won't offer a trip while a minigame timer is running.
- The sun no longer gets stuck over Death Mountain in Hyrule Field and Lake Hylia. Affected saves are fixed the next time you walk into Hyrule Field.
- **Dungeon entrance shuffle:** the Lake Hylia gate no longer opens by itself. Jabu-Jabu takes you to the dungeon that was placed behind his mouth. If you clear Jabu-Jabu's Belly through another entrance, his mouth can still be opened. *(The Jabu-Jabu changes are experimental.)*
- **Blue warps:** the warp after a boss keeps Link's age. With shuffled dungeon entrances it leads back to the entrance you came in by. Phantom Ganon's warp now lands in the Sacred Forest Meadow.
- Chest size now always matches the contents when that option is on, except for a few special chests. Other items and shop goods no longer look too big or sink into the ground or shelf.

## App and website

- Making seeds and building mods are both noticeably faster.
- Every built-in preset can make a seed again. Easy, Full shuffle and Open world changed slightly, so check their settings before you play.
- If you include the spoiler log, the app also saves `Seed.ootrr`. Use **Import > Open a seed file** to load it again. This file contains the item locations, so only share it if spoilers are OK. Race files don't list them.
- The app can now delete all your other seeds when you make a new one.
- Building from `.nup` or `.nx` files no longer fails with some settings.
- If the mod's file paths would be too long, the build stops and tells you. Before, this could crash the game when you entered some areas.
- `ootrr.exe` and its installer have a new icon.
- The spoiler log lists shuffled dungeon entrances, and the viewer has an Entrances tab.
- The Tracker button opens the online tracker. The interface sounds are gone.
- Tooltips are shorter and plainer.
- Game files from version 1.0.0 can be used. This is limited and not yet checked in the game, so 1.1.1 is still the version to use.
- Automatic nightly builds are now available, along with a website version that updates with the latest nightly changes.

## Thanks

This update includes work from Dean Rather, Matthew-Whisenant, mmmick, Ontico, OruizGl and REALAZK. Thank you to everyone who tested the nightlies and reported bugs. The Archipelago support builds on ideas from Moz's OotrR.
