# Giver matrix

The giver matrix is a set of offline tests that cross every location that hands the player an item with every item kind, build a mod for each pair, and check in the flow simulator that the built flows hand out the placed item once. It finds givers that lose, double or misname an item without anyone playing the game.

It is a simulator test. Nothing in it is a game test, and a PASS says the built event flows behave in the simulator, not that a person saw the item in the game.

## Request

The user's decisions, in order:

1. 29 Nov: a per-item matrix run is required in the branch recipe ("Yes, our recipe").
2. 30 Nov: a fault list of known cells and a comparison with a stored run of nightly, both ("2c"). The run goes in the branch recipe ("3a"). The work ranks in the top 5 of the to-do list.
3. 30 Nov: an item with no row and no reason fails the test ("(a) Guard on").
4. 30 Nov: a CI job on each pull request, once the matrix is settled. Not done.

## How it works

A cell is one location crossed with one item kind. Each cell builds a real mod (`crate::slice::edit::build_for`) from a plando seed that puts the item at the location, reads the event flows the build wrote, and runs every entry of the location's grant in the flow simulator twice: on the game's own flows (vanilla) and on the built ones. The matrix is test code only (`#[cfg(test)]` modules under `randomizer/core/src/flow_extra/`).

### Checks per entry

Each entry is compared with the same entry's vanilla run.

1. Some run that ends in `Done` grants the placed item (its right tier) exactly once, no run grants it twice, and none grants the vanilla item with it. A dungeon item is owned through its credit write, because its pouch row pushes nothing, so a location counts credits instead of get windows.
2. Every paying path writes the location's own flags: the bound flags the vanilla paying paths write, and the `flow_extra` once flag.
3. A return visit (the paying path's end state, run again without free flags) grants nothing of it.
4. Broken paths (loop, fail, limit) are not above vanilla. A write that every vanilla paying path made and no edited paying path makes is listed as "dropped" in the row's note and does not fail the cell.

A spot that hands out one fixed tier (`slice::tier_order`, the songs) is checked as the build fixed it, with the tiers below it owned.

### Simulator options

`flow_sim::run::Opts` gains two fields. Both are off by default, so no caller outside the matrix changes behaviour.

- `free`: a list of flow names. In those flows, a game flag the scene does not pin branches both ways the first time a flow reads it, so one run covers every save the entry can be reached from. Item ownership stays pinned. Empty by default.
- `bottles`: when set, `EventTriggerPushToEmptyBottle` counts its `Item` number as a gift of that bottle content (the values of `PlayerStatus.AssignableItem.BottleInfo.BottleA.BottleItem`, without Empty). The flow's actor name is only the model Link holds up. Off by default.

### Verdicts

| Verdict | Meaning |
|---|---|
| PASS | The cell's checks hold. |
| FAIL | A check failed. The row's note says which. |
| IO ERROR | The build hit a file error, so the cell was not tested. Always fails the run. |
| NOT BUILDABLE | A placement rule, the seed or the build refuses the pair. |
| NOT IN FLOW | The give is not a `flow_locations` edit (for example a story-skip scene give). |
| NO SCENE | The entry or the whole location has no vanilla paying path in the simulator, or a generic get end starts after the point that picks the tier or checks the bag. |

A sweep never stops on a cell. It prints a table, and writes TSV to `$OOTRR_MATRIX_OUT.<part>` when that is set.

### Known faults

`matrix_known.rs` lists the cells that are expected to FAIL, with a reason that names a report. The sweep passes only when the failing cells are exactly those of the list, and every fault clause of such a cell holds one of the words the list gives for that cell. A second fault in a known cell therefore fails the run. A known cell that now passes also fails it, so a fixed bug leaves the list. At 59068a37 five entries are left, covering the frog songs, the Bug Game, the Water Temple fountain's Farore's Wind trap, and the Market Potion Shop's red potion.

### No-row guard

Every item of `data/items.json` has either a row in the matrix or an entry in `matrix_left_out.rs` with a reason. An item with neither fails `giver_matrix_rule_every_item_has_a_row_or_a_reason`. The test needs no game files. At this commit, 289 items are covered: 20 have a row, 269 are left out with a reason, and 91 of those say "no row yet".

### Result file and stored-run comparison

When every part has run, the last one writes one row per cell and entry to `$OOTRR_MATRIX_RESULT` (result format 2): location, item kind, entry, verdict, and the classes of the fault clauses with counts and event numbers taken out. It then compares the rows with the file `$OOTRR_MATRIX_NIGHTLY`, a result an earlier run on nightly wrote. A row that got worse fails the run, and so does a FAIL that gained a class. Rows only in the new file or only in the stored file make the run INCOMPLETE in the recipe's verdict. A stored file in the old format without the `classes` column is refused. With neither variable set, the comparison is skipped and the run says so. With either set, missing game files or an absent stored file fail the run.

## Run it

Set `OOTRR_ROMFS` to the extracted game files. Without them the matrix parts skip and count as passed. The rule tests that need no game files still run.

| Variable | Effect |
|---|---|
| `OOTRR_ROMFS` | Extracted game files. Without it the game-file parts skip. |
| `OOTRR_MATRIX_RESULT` | File the last part writes the result to. |
| `OOTRR_MATRIX_NIGHTLY` | Stored nightly result to compare with. |
| `OOTRR_MATRIX_OUT` | Prefix of per-part TSV files. |
| `OOTRR_MATRIX_ONLY` | Locations to run, separated by `;`. The run writes no result file. |
| `OOTRR_MATRIX_KINDS` | Item kinds to run, separated by `,`. The run writes no result file. |
| `OOTRR_MATRIX_TRACE` | When non-empty, prints traces of the paths. |

Tests, in a release build:

- `cargo test --release -p ootrr-core --lib giver_matrix_` runs everything: 120 flow parts (`giver_matrix_flow_part_001` and up), 6 ends parts (`giver_matrix_ends_part_N`) and the rule tests.
- `cargo test -p ootrr-core giver_matrix_rule` runs the rule tests, 32 of them. Each pins one decision of the checks above.
- `giver_matrix_probe` prints rows for the cells named in `OOTRR_MATRIX_PROBE` (`location|kind`, separated by `;`).

The full run takes about 49 minutes: about 14 minutes of release build and 35 minutes of tests.

### Per-branch recipe

The branch recipe wraps the tests in four commands on the matrix branch's checkout:

1. `prepare <feature branch>` makes a scratch worktree, merges the feature branch into a copy of the matrix branch and refuses a matrix branch that lacks the current nightly.
2. `run <name>` queues the run with the result file and the stored nightly file set.
3. `verdict <name>` reads the job log and the result file.
4. `store <nightly hash> --from <name>` keeps a new nightly run as the stored file. It never overwrites.

The verdict is PASS only when the job exited 0, its log says "compared N rows with M stored ones: 0 changed for the worse" with N equal to M, and the result file has N rows. It is FAIL when the run found something, and INCOMPLETE when it did not reach a verdict. A feature that adds rows is INCOMPLETE until a new nightly run is stored.

## Limits

- Simulator only. Nothing here is a game test.
- Without game files the matrix parts skip. They count as passed unless a matrix variable is set.
- The no-row guard compares names only. An item whose reason is stale still passes, and a branch that adds items needs rows or reasons for each.
- The known-fault words are substrings of the clause. The class of a clause drops text in parentheses, so a second cause inside parentheses or after the phrase can still pass.
- `giver_matrix_rule_known_names_real_rows_once` accepts any reason with the word "report" and a date-shaped text. It does not look the report up.
- The tier guard added in nightly makes these cells NOT BUILDABLE, so their tier checks are no longer covered: Sheik in Kakariko, Sheik at the Colossus, and the Colossus Great Fairy.
- Each spot gets one random Ice Trap look. The kind `ice_trap_own_look` is not written.
- The simulator's `PushToEmptyBottle` can count a shown item as given.
- Anju with a later trade item held is not tested.
- The cow miscount R3, the shop shelves, missing item forms and the trade rule against upstream fb3afc8b were left unclosed at 129 failing cells in an earlier round. The current run is on the nightly that fixed part of them.
- A cell read as a transient file error (for example "Access is denied") shows as IO ERROR and fails the run. Run it again.

## Numbers

Stored run on nightly e5d8db0a (`nightly-e5d8db0a.tsv`): 3671 rows. PASS 2656, FAIL 18 (all in the known list), NOT BUILDABLE 228, NOT IN FLOW 44, NO SCENE 725. The baseline `verdict baseline` run says "BASELINE ok". On the squashed commit, rule tests: 32 passed, 0 failed. Full workspace: 2929 passed, 0 failed, 13 ignored, with 0 rows changed for the worse.

The first run of the recipe on a feature branch (`pr/giver-test`, 1 Dec) said PASS with 3672 of 3672 rows and 0 worse.

## Commit message

```
The giver matrix tests every item spot against every item kind offline

A new test crosses every location that hands out an item with every item kind, builds a mod for each pair and runs the built event flows in the flow simulator. It reports where a built giver loses the item, hands it out twice, hands out the vanilla item as well, or skips the flags the vanilla flow writes. Nothing here changes a build: the code is test-only, and the simulator gains two options that are off by default.

## Cause

Giver bugs (an item given twice, a lost key, a missing flag) were found one at a time by playing. No test covered a location against every item kind.

## Change

- `flow_extra/matrix.rs` builds each cell from a plando seed and compares the built flows with the vanilla flows, entry by entry, with game flags left free so one run covers every reachable save.
- `matrix_known.rs` lists the cells that fail today, with the words each fault clause must hold, so a second fault in a known cell fails the run.
- `matrix_left_out.rs` gives every item with no row a reason. An item with neither fails a test.
- `matrix_result.rs` writes one row per cell and entry (format 2) and compares it with a stored run of nightly: a row that got worse fails, and so does a FAIL that gained a fault class.
- `flow_sim`: `Opts.free` (flows whose unpinned flags branch both ways) and `Opts.bottles` (a bottle push counts as a gift). Both are off by default, `pick` has one caller, and the default path returns no extra fix, so the simulator's other callers behave as before.
- `flow_extra.rs` declares four test-only modules.

## Checked

- Rule tests through the build gate with the game files: 32 passed, 0 failed.
- `cargo test --workspace` with the game files and the stored nightly e5d8db0a file: 2929 passed, 0 failed, 13 ignored in 15 test binaries. The matrix compared 3671 rows with 3671 stored ones: 0 changed for the worse. Rows: PASS 2656, FAIL 18 (all in the known list), NOT BUILDABLE 228, NOT IN FLOW 44, NO SCENE 725.
- A feature branch (`pr/giver-test`) run through the same recipe: PASS, 3672 of 3672 rows, 0 worse.
- No production code changes: the matrix modules are `#[cfg(test)]`, so default output is unchanged.
- Simulator only. Nothing was played in the game.

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>
```
