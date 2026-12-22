# Controls: the controller, the layout of each system, and the controls of each game

This spec is the design of the redesign of the controls (tasks T163 to T166). The player sees each control as a RetroPad letter, sees where it is on his controller, can test every input live, and can change the controls of one game, one system or all games. The menus never change because of a game.

Relation to the other specs:

- `docs/spec/input-remapping.md` stays the spec of the map of a controller (sources, bindings, the file `pads.toml`, cancel, the minimum). This spec replaces its sections "The order of the controls", "A control pressed twice" (in "What counts"), "The end: keep or cancel", "The screen" and "The Input panel and the page of a controller", and its rows "A press used twice" and "A map per game or per system" in "Open questions". That spec carries a note at each replaced place.
- `docs/spec/pad-model.md` stays. Its Q4 ("the 20 steps") becomes "the steps of the kind" (section 6.3): a gamepad keeps a step for every control.
- `docs/spec/input-generic-pads.md` stays. The generic layout still drives the menus of a controller that nobody has mapped.
- `docs/spec/ui-navigation.md` stays. Every dialog here follows "Back in a dialog".

## 1. The owner's decisions

1. The RetroPad letters (A, B, X, Y, L, R, L2, R2, L3, R3, Start, Select, and the four directions) are the main language on screen. The place on the controller is the helper (`top row 3`). The raw name (`Button 8`) shows in the test and on the page of a controller.
2. Three layers, kept apart (section 3). Layers 2 and 3 change only what the game sees.
3. Kinds of controller: the most used ones, retro games first (section 4).
4. The 8-button stick: top row Y X R L, bottom row B A R2 L2. The 6-button stick: top row Y X L, bottom row B A R.
5. Neo Geo on a stick: A B C D in one row, on the bottom row, by default. The box is a choice per game.
6. Levels of an override: this game, this system, all games.
7. No note at the start of a game. The UI shows which level set each button, and the player can reset each level at any time.
8. The test screen ends with A and B held together for 1 s, or 30 s with no input, or Back on a keyboard or another controller. The screen always shows the rule.
9. Detection: NEPTRON proposes the kind when it can know it, and asks with the shortest guided mapping when it cannot (section 5).
10. In a dialog with choices only Accept acts. "Keep this layout?" and "Keep this picture?" are timed trials: Back gives the old one back.
11. No hard rails (owner, 2026-12-21): the kind, the drawing, the detection and the layouts are helpers. They never limit the player. Each one can be changed or ignored. Any input can be any letter, every step can be skipped, and one input has one letter (owner, 2026-12-22). An unknown shape is normal. No text says that a layout is wrong or not supported.
12. The one rail: a map of a controller has the four directions, A and B, or it is not kept (owner, 2026-12-21). This minimum is the only hard rule of a map. The reason: a controller alone can always drive the menus. Layers 2 and 3 are not bound by it, because they never change the menus.
13. Neo Geo on a 6-button stick or pad: A B on the bottom row, C D above (owner, Q1).
14. Back in the trial `Keep this layout?` gives the old layout back at once, as in `Keep this picture?` (owner, Q2). The trial opens on `Keep` (2026-12-22).
15. The level of a change (this game, this system, all games) is asked once, in the keep prompt at resume (owner, Q3).
16. Overrides: one set for all players (owner, Q4).
17. One button does one action of a game (owner, 2026-12-22). A change to a button that is in use swaps the two buttons. An action can have no button.

## 2. Words

| Word | Meaning | On screen |
| --- | --- | --- |
| Controller | One USB device that the player holds: a pad, a stick, an adapter. | `Controller` |
| Kind | The shape of a controller: `Gamepad`, `6-button pad`, `6-button stick`, `8-button stick`, `Other`. It chooses the drawing, the place names and the steps of the mapping. It is a helper. | `Kind` |
| Place | Where an input is on a controller of a kind: `top row 3`, `bottom button`, `L trigger`, `lever up`. A controller of the kind `Other` has no places. | in rows and prompts |
| Letter | A RetroPad control: A, B, X, Y, L, R, L2, R2, L3, R3, Start, Select, Up, Down, Left, Right, and the two sticks. | `A`, `R2` |
| Raw input | A button, a hat direction or an axis of the device, by index. | `Button 8`, `Hat 0 up`, `Axis 2 +` |
| Map | Layer 1: raw input to letter, for one controller model. | `Layout` on the page of a controller |
| Layout | Layer 2: what each letter of the controller becomes for the game, shipped by NEPTRON for each system and kind. | `Layout` in the Controls page |
| Override | Layer 3: a change of the player, for one letter of the game. | a row with the level `Game`, `System` or `All` |
| Level | Where an override is kept: this game, this system, all games. | `Game`, `System`, `All`, `Default` |
| Action | What a letter does in a game, with the words of the game (`Strong Punch`), from the input descriptors of the core. | the row label in the Controls page |

## 3. The three layers

```
 device --(1) map, per controller model--> letters of the controller --> menus, quick menu, hotkeys
                                                    |
                                                    +--(2) layout of the system, per kind
                                                    +--(3) overrides: game > system > all games
                                                    v
                                            letters of the game --> core
```

1. **The map** (layer 1). Raw input to letter, once per controller model, in `config/input/pads.toml`. It drives the menus. The minimum rule holds here and only here.
2. **The layout** (layer 2). A table per system (and core) and per kind: for each letter of the game, which letter of the controller feeds it. NEPTRON ships it in `data/input/layouts.toml`. The player chooses one per game or per system, or `None`.
3. **The overrides** (layer 3). For one letter of the game, which letter of the controller feeds it, or none. Kept at the game, system or global level of the settings. For each letter of the game the most specific level wins: game, then system, then all games, then the layout, then the same letter. One button does one action: section 8.3 has the rule.

The session applies layers 2 and 3 to the pad of each port after the menu mask and before the core (section 10). The menus, the quick menu and the hotkeys read the port state, so they read layer 1 only. No layout and no override can change Accept, Back, the quick menu or the blind recovery.

### 3.1 Worked example: an 8-button stick on a generic encoder

The player has a stick with a lever and two rows of four buttons, wired to a USB encoder that SDL3 does not know (`USB Encoder`, 12 buttons, 2 axes).

**Layer 1.** The stick connects. NEPTRON has no map for it, so the generic layout drives the menus. The notice `New controller` offers `Set up`. The player accepts. The kind picker proposes `8-button stick` (12 buttons, 2 axes, no hat). The guided mapping asks `Press the lever up`, `Press the lever right`, then `Press top row 1 (Y)` to `Press bottom row 4 (L2)`, then Start and Select: 12 presses. The axes give Down and Left with no step. The trial shows the test drawing, and Accept keeps the map. `pads.toml` now has the map (letters as keys) and a `[[controller]]` entry with `kind = "stick8"`. The second stick of the same model gets the same map.

| Place | Raw input (this encoder) | Letter (layer 1) |
| --- | --- | --- |
| top row 1, 2, 3, 4 | Button 0, 3, 5, 4 | Y, X, R, L |
| bottom row 1, 2, 3, 4 | Button 1, 2, 7, 6 | B, A, R2, L2 |
| Start, Select | Button 9, 8 | Start, Select |
| lever | Axis 0, Axis 1 | Up, Down, Left, Right |

**Street Fighter III: 3rd Strike, FinalBurn Neo (system `arcade`).** FinalBurn Neo reads its "Classic" layout: Weak, Medium, Strong Punch on Y, X, L, and the kicks on B, A, R (`docs/spec/arcade.md`). Layer 2 for `arcade` on an `8-button stick` is `Capcom 6 buttons`: the game's L comes from R, R from R2, L2 from L, R2 from L2.

| Place | Letter (1) | Game letter (2) | Action |
| --- | --- | --- | --- |
| top row 1, 2, 3 | Y, X, R | Y, X, L | Weak, Medium, Strong Punch |
| bottom row 1, 2, 3 | B, A, R2 | B, A, R | Weak, Medium, Strong Kick |
| top row 4, bottom row 4 | L, L2 | L2, R2 | 3 Punches, 3 Kicks (FinalBurn Neo macros, needs-check) |

**Layer 3.** The player wants Strong Punch on top row 4. In the quick menu, `Controls`, he chooses the row `Strong Punch`, presses top row 4, which does `3x Punch`, and answers `Swap`. The game's L now comes from L (top row 4) and the game's L2 from R (top row 3). Both rows show `Game`. At resume the keep prompt asks `This game`, `System` or `All games`; he keeps `This game`. Every other arcade game keeps the layout.

**The King of Fighters '98, FinalBurn Neo (system `neogeo`).** FinalBurn Neo Classic puts Neo Geo A, B, C, D on B, A, Y, X. Layer 2 `A B C D in a row` (the default on an 8-button stick): the game's Y comes from R2, X from L2, R2 from Y, L2 from X. The bottom row gives A, B, C, D from left to right. In this game's Controls page the player can choose `Box: A C over B D` or `None`.

**A Mega Drive 6-button game, Genesis Plus GX (system `megadrive`).** The core reads Mega Drive A on Y, B on B, C on A, X on L, Y on X, Z on R. Layer 2 `Mega Drive 6 buttons` on an `8-button stick`: the game's L comes from Y, X from X, R from R, Y from B, B from A, A from R2, L2 from L, R2 from L2. So the top row gives X Y Z and the bottom row gives A B C, as on the pad of the console. Select is Mode.

In all three games the menus read Y X R L / B A R2 L2 of layer 1: Accept is bottom row 2 (A) and Back is bottom row 1 (B), in every game.

## 4. The kinds

| Kind | Why it is in the list | Places | Letters by place |
| --- | --- | --- | --- |
| `Gamepad` | The SNES shape and every modern pad (Xbox, PlayStation, Switch Pro, 8BitDo). The most common controller. | D-pad; `bottom`, `right`, `left`, `top` button; `L shoulder`, `R shoulder`; `L trigger`, `R trigger`; `left stick`, `right stick` and their presses; Start; Select | B, A, Y, X; L, R; L2, R2; L3, R3. As libretro and SDL3: by position, not by the print |
| `6-button pad` | Mega Drive and Saturn games, and many fighters on those consoles. Six face buttons in two rows of three. | D-pad; `top row 1` to `3`; `bottom row 1` to `3`; `L shoulder`, `R shoulder` (Saturn); Start; `Mode` | top Y X L; bottom B A R; shoulders L2 R2; Mode is Select |
| `6-button stick` | Cheap encoders and older panels: a lever and two rows of three. | `lever`; `top row 1` to `3`; `bottom row 1` to `3`; Start; Select | top Y X L; bottom B A R |
| `8-button stick` | Every modern fight stick and the Vewlix panel. Branded sticks send this layout with no mapping. | `lever`; `top row 1` to `4`; `bottom row 1` to `4`; Start; Select | top Y X R L; bottom B A R2 L2 |
| `Other` | Anything else: a dance mat, a one-hand pad, an adapter, a spinner, an adaptive controller. | none | the player chooses every letter |

Dropped, with the reason:

- A NES pad, a 2-button or 4-button pad: a `Gamepad` with places that have no input. The guided mapping skips them.
- An N64 pad, a light gun, a mouse, a wheel: not in the systems of 0.2 (light gun and mouse are T107). `Other` serves them until then.
- A Neo Geo pad or stick with 4 buttons in a row: an `8-button stick` with the bottom row only. Its top row stays with no input.
- A two-player encoder that shows as one device: it needs a split of one device into two ports. Not in this redesign (section 13).

Rules of the kind:

- The kind is a helper. It chooses the drawing, the place names, the order of the guided mapping and which layout table applies. It never limits a binding: on every kind, any raw input can be any letter.
- `6-button pad` and `6-button stick` have the same letters by place, so one layout table serves both (section 8).
- The two stick defaults differ in column 3: top row 3 is L on 6 buttons and R on 8 buttons. Section 8.1 explains why both stay and how layer 2 absorbs it.

### 4.1 The drawings

Simple shapes, at least 2 px wide, no line of 1 px (it flickers on an interlaced picture). Each part has three looks: at rest (a filled block in a dark tone with its letter), pressed (the `focus` colour with dark text), and the target of a prompt (the `accent` colour). A place with no input is an outline of 2 px with a dim letter. Sizes at 320x240: a stick button is 18 to 20 px, the lever gate 34 px with a ball of 12 px, a gamepad stick box 32 px with a dead zone square and a dot of 6 px, a trigger bar 40 x 8 px with a threshold mark. The drawing of `Other` is a grid of raw inputs (section 7.2).

The drawing is a mask of named regions in `neptron-ui`, like the icons: one asset per kind, drawn with rectangles. `neptron-ui` keeps its own small types for it (`DrawKind`, a fixed array of part states), because it depends on no other NEPTRON crate.

```
8-button stick                 6-button stick           6-button pad (Mega Drive, Saturn)
       Select [=] Start [=]         Select[=] Start[=]      [L2]                    [R2]
 +----+  (Y)(X)(R)(L)         +----+  (Y)(X)(L)            +--------------------------+
 | () |  (B)(A)(R2)(L2)       | () |  (B)(A)(R)            |  +  Mode  (Y)(X)(L)     |
 +----+                       +----+                       |     Start (B)(A)(R)     |
                                                           +--------------------------+
Gamepad
 [L2====]                [R2====]
 [  L   ]                [  R   ]
    +      Select Start     (X)
   +++                    (Y)  (A)
    +                        (B)
       [ . ]      [ . ]
```

## 5. Detection: what NEPTRON can know

NEPTRON knows the map of a controller when SDL3, the community database or the NEPTRON mapping file has a gamepad mapping for it (`docs/spec/input-generic-pads.md`). Such a map is by position: a branded fight stick that reports as an Xbox or PlayStation pad sends West, North, RB, LB on its top row and South, East, RT, LT on its bottom row, which is Y X R L / B A R2 L2. So a known stick needs only its kind.

NEPTRON cannot know the wiring of a generic encoder board: the player plugs each button into any pin. The counts of buttons, hats and axes say little: most encoders report 12 buttons, whatever is wired. For such a controller NEPTRON proposes a kind and asks for the shortest guided mapping.

| # | What NEPTRON sees | Kind | Map | What the player sees |
| --- | --- | --- | --- | --- |
| 1 | The player has set the kind (`[[controller]]` in `pads.toml`) | the player's | as today | nothing new |
| 2 | A known map, and the vendor and product are in `data/input/controllers.toml` | from the list | the known map | nothing; the page shows the kind |
| 3 | A known map, and the name has a word of a stick: `arcade`, `fight`, `fighting`, `stick` as a whole word (not `joystick`), `hitbox`, `panel` | `8-button stick` | the known map | nothing; the page shows the kind |
| 4 | A known map, nothing else | `Gamepad` | the known map | nothing |
| 5 | No known map, and the device has a direction and 2 buttons or more | proposed from the counts: 4 axes or more: `Gamepad`; 12 buttons or more and at most 2 axes: `8-button stick` (most encoder boards); 6 to 9 buttons and at most 2 axes: `6-button stick`; else `Gamepad` (a USB SNES pad reports 10 buttons and 2 axes). The thresholds need a check on the bench. | the generic layout, so the menus work now | the notice `New controller`: `Later` or `Set up` (section 7.5) |
| 6 | No known map, fewer than 2 buttons or no direction | `Other` | none: it cannot reach the minimum | the notice of today, in neutral words: `USB Switch has too few inputs to drive the menus.` |
| 7 | Two controllers of one model | the same kind | one map for both | as for one |

- Case 3 is only for a known map: a generic `USB Joystick` is case 5.
- A proposal of case 5 is the focus of the kind picker. The player can choose any kind.
- A controller with a known map gets no notice: it works, and the row `Kind` of its page is the way to change the kind.
- The notice of case 5 shows once per model. Each answer stores that the player answered (`asked = true` in `[[controller]]`), so the notice does not come back in a later start. A model with a map of the player gets no notice either. The answer stores no kind: the kind stays a proposal until the player chooses one, so a better proposal of a later version can apply. In a game the notice does not show, because its mapping runs only in the game list: it shows when the player is back there.
- A controller with no known map takes nothing from `controllers.toml`: its wiring can be any.
- `data/input/controllers.toml` starts with the stick that the bench checked. Each entry names its source. An entry with no source is not added, and the parser skips it.
- The kind comes from pure code (`kind_of` in `neptron-input`): the choice of the player, else the list, else the proposal.

## 6. The map of a controller (layer 1)

### 6.1 What stays from `input-remapping.md`

The sources of a map, the bindings, cancel (Back from another device, 15 s idle, 300 s total, the pad goes away), the skip by a hold of 2 s and the skip of the rest by a hold of 5 s, the file rules, the minimum. Mapping, change of one button and reset run only in the game list: in a game the session owns the source.

### 6.2 The rails, reviewed

| Rail of today | Decision | Reason |
| --- | --- | --- |
| The minimum: four directions, A, B | Kept | Owner, 2026-12-21. A controller alone can always drive the menus. |
| A stored map below the minimum is not used; the pad gets its default map | Kept | Same reason. When its controller is connected in the game list, the notice `Layout not complete` names what is missing (`Missing: Left, B.`), and its `Set up` maps the missing controls only. |
| A press used twice is refused | Kept: the step stays and names the letter that has the input (6.4). New: the change of one button offers `Swap` (6.6) | Owner, 2026-12-22. One input has one letter. A press twice is most often a slip. |
| 20 steps in a fixed order | Changed: steps by kind, place first (6.3) | Fewer steps, and the drawing shows where. |
| A stick axis control takes only an axis | Changed: it also takes two digital inputs (6.6) | A button as a stick direction. |
| A joystick with fewer than 2 buttons or no direction is not a gamepad | Kept, neutral text (`<name> has too few inputs to drive the menus.`) | It cannot meet the minimum. Section 13. |
| Without Start and Select a map can be kept, with a note | Kept | The quick menu opens from another device. |
| Mapping only in the game list | Kept for layer 1. The test screen is allowed in a game (read only). Layers 2 and 3 work in a game. | A change of the device map under a paused core is a risk for no gain. |

### 6.3 The steps of the guided mapping

The prompt names the place first and the letter second: `Press top row 3  (R)`. The drawing lights the target in the accent colour, the done places in a mid tone, and the places to come as outlines. With the kind `Other` the prompt names the letter only: `Press Up`.

Directions: the mapping asks `Press the lever up` (D-pad: `Press up on the D-pad`), then right. When up is a hat direction or a half axis, down and left follow from it (the other direction of the same hat, the other half of the same axis) with no step. When up is a button, it asks down, then left. With `Other` it asks all four.

| Kind | Steps | Count |
| --- | --- | --- |
| `8-button stick` | lever up, lever right, top row 1 to 4, bottom row 1 to 4, Start, Select | 12 (14 with buttons as the lever) |
| `6-button stick` | lever up, lever right, top row 1 to 3, bottom row 1 to 3, Start, Select | 10 (12) |
| `6-button pad` | D-pad up, right, top row 1 to 3, bottom row 1 to 3, Start, Mode, L shoulder, R shoulder | 12 (14) |
| `Gamepad` | D-pad up, right, bottom, right, left, top button, L, R shoulder, L, R trigger, Start, Select, left stick right, left stick down, left stick press, right stick right, right stick down, right stick press | 18 (20) |
| `Other` | Up, Down, Left, Right, A, B, X, Y, L, R, L2, R2, L3, R3, Start, Select, the four stick axes | 20 |

Each step can be skipped with a hold of 2 s, and the rest with a hold of 5 s (`pad-model.md`, Q4). A letter that is skipped has no input.

### 6.4 The screen of a step

```
Map buttons                         Step 5 of 12
+--------------------------------------------+
| USB Encoder                  8-button stick |
|           Select [=] Start [=]              |
|   +----+   [Y] [X] (R) ( L)                 |
|   |  o |   (B) (A) (R2)(L2)                 |
|   +----+                                    |
|#########  Press top row 3  (R)  ###########|
| [==========                              ] |
| That is X.                                 |
| No input: cancel in 12 s                   |
+--------------------------------------------+
Hold: skip             Keyboard Back: cancel
```

Texts:

- Title: `Map buttons`, right: `Step 5 of 12`.
- Prompt: `Press top row 3  (R)`, `Press the lever up`, `Press the bottom button  (B)`, `Move the left stick right`, `Press Up` (kind `Other`). A long prompt takes two lines in portrait.
- Note, only when there is one: `That is X.`; `Release every control.`; `Move a stick, or hold a button to skip.`; `L2 skipped. Hold: skip the rest.`
- Hint band: `Hold: skip` and `Keyboard Back: cancel`. The hint names the keyboard, because the controller of the mapping sends no action. No key `Esc` is bound to Back, so the hint names the action and not a key. Back of another controller cancels too.
- The last line of the box: `No input: cancel in 12 s`.
- There is no sentence that explains the screen: the drawing and the prompt say what to do.

A press used twice: one input has one letter, so the step stays and the note names the letter that has the input. The drawing lights that letter. The player presses another input, or holds to skip.

The one input with two letters is the axis of the left stick on a pad that has its D-pad there: it can be the stick and the two directions along it. Both must move the same way. A left stick moved against the D-pad on that axis is refused with the same note, because the menus read both and one push would give two opposite moves.

### 6.5 The end: the trial on the test screen

After the last step the test screen opens in trial mode with the new map (section 7). Its title is `Keep this layout?`. Under the lines of the test it has a row of three choices: `Cancel`, `Redo`, `Keep`, with the focus on `Keep`, and the hint band says `Accept: choose` and `No input: old layout in 15 s`.

- The new map goes to the pad when the pad is neutral. A button that is held through the change gives no action until its release.
- The drawing lights each input of the new map, so the player sees the result before he keeps it.
- **The focus starts on `Keep`.** In the other dialogs the focus starts on the choice that changes nothing. Here the time is the safety: no answer gives the old map back. So one press of A keeps it. The press proves that some device can still choose: it can come from the controller, a keyboard or another pad. The time protects a player who has only this controller. `Keep this picture?` keeps its own rule.
- Left and Right move the focus, Accept acts. `Redo` starts again: the change of the one button after a change, else the guided mapping from its first step. `Cancel` gives the old map back.
- Back gives the old map back at once, as in `Keep this picture?` (`Dialog::on_trial`). Owner decision Q2: Back is either the real Back (the player wants out) or a swapped Accept, and both mean the old map.
- `MAP_REVIEW_TIMEOUT_NS` (15 s) with no input of the pad gives the old map back. Each input of the pad starts the 15 s again, because the player tests. `MAP_TRIAL_TOTAL_NS` (300 s) ends the trial also while the pad gives input, so an input that chatters never keeps a bad map.
- Below the minimum the trial does not open. A direction that the left stick moves against (6.4) is missing too. A dialog names what is missing and offers to map only that: title `Layout not complete`; text `Missing: Left, B.` and `The menus need the four directions, A and B.` (the reason stays, because without it the player cannot know why the map is not kept); buttons `Cancel` (focus), `Map them`. `Map them` runs the steps of the missing letters only, then the trial. 15 s with no answer cancels.
- Without Start or Select the trial has the note `No Start and Select: no quick menu.`

### 6.6 Change one button

On the page of a controller each letter row is an action. Accept opens:

```
Change one button                       Player 1
+--------------------------------------------+
| USB Encoder                  8-button stick |
|           Select [=] Start [=]              |
|   +----+   [Y] [X] (R) [L]                  |
|   |  o |   [B] [A] [R2][L2]                 |
|   +----+                                    |
|###  Press the button for top row 3  (R)  ###|
| Now: Button 7                              |
| No input: cancel in 12 s                   |
+--------------------------------------------+
Hold: none             Keyboard Back: cancel
```

- The press binds that input to the letter. When the input drives another letter already, a question says what the swap gives: title `Button 7 is R`; text `Swap: Button 7 is L, Button 6 is R.`; buttons `Cancel` (focus), `Swap`. 15 s with no answer cancels.
- The other letter gets the old input of the changed letter. When there is none, or when it does not fit (a button for a stick), the other letter has no input, and the text says it: `Swap: Button 7 is L, R has no input.` The minimum then applies.
- An input for an axis can take the inputs of more than one letter. The title is then `Already in use`, and the text names each letter.
- A hold of 2 s leaves the letter with no input.
- An axis control (`Left stick X`) takes an axis, or two digital inputs one after the other: `Press left for the left stick`, then `Press right for the left stick`. The binding text is `b4,b5` (minus, plus), a new form; an older build reads it as a damaged binding and loses only that binding. The same input for both ends is not taken: `The same input. Press another one.`
- A change that can change a menu action goes through the trial (6.5): a change of or a swap with Up, Down, Left, Right, A, B, X (the menu button) or the left stick, which moves as the D-pad. A change of any other letter applies at once.
- The first change of a pad with a known map goes through the trial too, for any letter: it moves the whole pad to a map of raw inputs.
- A change that leaves the map below the minimum shows `Layout not complete` with `Map them`.
- A pad with a known map keeps its other buttons: the change starts from the known map as raw inputs (`PadFacts::raw_map`, ADR 0039). When the backend does not give it, the rows are information, and `Map buttons` maps all of them.
- When the controller goes away at any point of 6.3 to 6.6, the mapping ends with no change, and a notice says `The controller went away. Its layout did not change.`

## 7. The screens

All texts fit `text_chars` (46 in landscape, 34 in portrait) and `dialog_chars` (35 and 34). Row height 12 px. The pictures are in `target/ui/controls-design/` (section 12).

A screen shows no sentence that explains itself. A text is on the screen only when the player cannot act without it.

### 7.1 The Input panel and the page of a controller

The Input panel keeps its rows (`Player 1` to `Player 4`, `Extra controller`, `Keyboard`, `Hold Start for menu`). The note of a row becomes the kind when the player or the list set it: `Qanba Drone 2 (8-button stick)`; else as today (` (generic)`, ` (custom)`, nothing for a known map).

The page of a controller (picture 01; `Other`: picture 11):

```
Settings > Input > Player 1
+--------------------------------------------+
|           Select[=]Start[=]  Qanba Drone 2   |
|  +----+  [Y][X][R][L]       Layout: built-in |
|  | o  |  [B][A][R2][L2]                      |
|  +----+                                      |
|##Test controller###########################|
| Kind                       8-button stick > |
| Map buttons                                 |
| Reset layout                Already default |
| Up  Lever up                       Hat 0 up |
| Y   Top row 1                      Button 0 |
| X   Top row 2                      Button 3 |
| R   Top row 3                      Button 5 |
| L   Top row 4                      Button 4 |
+--------------------------------------------+
Accept: choose                      Back: return
```

- The head has the drawing, the name and where the layout comes from (the kind is in its row): `Layout: built-in`, `Layout: custom` or `Layout: generic`. The drawing lights each input live, as the test does. It reads the pad through the same watch (ADR 0038).
- Rows: `Test controller` (opens the test); `Kind` (opens the kind picker); `Map buttons` (the guided mapping); `Reset layout` (removes the map of the player, with its question; the kind stays; disabled with `Already default` when there is no map); then one row per place: the letter in the accent colour, the place, and the raw input at the right (`Button 0`, `Hat 0 up`, `Axis 2 +`, `Axis 1 inverted`, `Buttons 4 and 5`, `South button` for a known pad, `None`). The letters with no place follow, then the sticks, so every input can be changed. Accept on a place row changes that one button (6.6).
- A known pad whose face button has another print shows it in place of the raw name: `Marked A` in the row of B of an Xbox pad. The print comes from SDL3 (ADR 0039). With no label from SDL3, or with the same letter, the row shows the raw name (`South button`).
- The kind `Other` has no drawing: a mark at the left of each letter row lights while its input is held. Its rows are the letters in RetroPad order.
- In a game, the page is read only: `Kind`, `Map buttons` and `Reset layout` are disabled with `Not during a game`, and the place rows are information. `Test controller` works. While `pads.toml` cannot be written, the same rows are disabled with `File cannot be written`.
- With no controller on the port the page has no head and no place rows, and its actions are disabled with `No controller`.
- The kind picker (picture 10b) is a list: `Gamepad`, `6-button pad`, `6-button stick`, `8-button stick`, `Other`, with `In use` at the right of the kind in use (`Proposed` when it comes from the notice of a new controller), and the drawing of the focused kind under it. Back leaves with no change. The picker has no limit of time. A change of kind keeps the map: the same raw inputs keep their letters, and the places follow the new kind.

### 7.2 The test screen

Opens from `Test controller` (the page of a controller, the Controls page of a game) and at the end of a mapping (trial). It shows one controller. Pictures 02 (8-button stick in a game, landscape and portrait), 03 (gamepad), 04 (6-button pad with a stuck button), 11b (`Other`).

```
Test controller                         Player 1
+--------------------------------------------+
| Qanba Drone 2                8-button stick |
|              Select [=] Start [=]           |
|      +----+   [Y] [X] [R] [L]               |
|      | o  |   [B] [A] [R2][L2]              |
|      +----+                                 |
|--------------------------------------------|
| Last:  Button 0 = Y, top row 1             |
| Game:  Weak Punch                          |
| Lever: Hat 0, up                           |
+--------------------------------------------+
Hold A+B: leave          No input: leave in 24 s
```

- **Drawing**: each part lights while its input is held. A gamepad shows the two sticks as boxes with the dead zone square (`STICK_DEAD_ZONE`) and the dot, the percent of each axis under each box (`-3 % 28 %`), and the two triggers as bars with the threshold mark (`TRIGGER_THRESHOLD`). A stick press lights its box.
- **Last input line**: the raw name, the letter and the place of the last input that went down: `Button 0 = Y, top row 1`; `South button = B, bottom button` for a known pad, or `Marked A = B, bottom button` when the button has another print (7.1); `Axis 5 = R2, R trigger, 62 %`; `Button 13 = not set` for an input with no letter. For a direction the place is the area alone: `Hat 0 left = Left, D-pad` (picture 04). A letter or a place that says the same as the raw name is left out: `Left stick Y, -40 %`, `R trigger = R2, 62 %`, `Start button = Start`. The percent of an axis is live: signed for a stick (up and left are negative), the travel for a trigger. The line keeps the last input after its release, with the side that the axis was on. The names of the inputs have one rule, for this line, the notes and the place rows. A pad with a known map has the names of the standard layout (`South button`, `Left stick Y`, `R trigger`), because its map reads the standard layout. A pad with no known map, and a pad with a map of the player, has the raw names (`Button 0`, `Hat 0 left`, `Axis 1`), because that map reads raw indices. A letter that has no input is drawn as an outline with a dim letter.
- **Lever line** (stick kinds): `Lever: Hat 0, up`, the raw input of the lever direction held now, or `Lever: centre`. The directions come from their letters, or from the left stick past `STICK_DPAD_PRESS`: some sticks send the lever as the left stick (`Lever: Left stick Y, up`). The lever and the D-pad of a kind with no stick light the same way.
- **Letters with no place**: a letter that has an input and no place in the drawing shows in a short line under the drawing, `Also: L2 R2`, and lights when held. So no input with a letter is dark: a 6-button stick on an encoder with 8 buttons has two of them. The right stick is in the line as `Right stick`. The line is absent when every letter has a place.
- **In a game** a second line gives the action with the words of the game: `Game: Weak Punch` (through layers 2 and 3). An input that the game does not use: `Game: not used`.
- **Stuck**: an input that is held when the test opens, and is still held `TEST_STUCK_NS` (2 s) later, is drawn in the warning colour, and the note says `Button 2 (A) is stuck. Check the wire.` The time lets the player release the Accept that opened the test. A stuck input never counts for the hold that leaves. Its first release ends the stuck state.
- **Drift**: an axis that rests past the stick dead zone (`STICK_DEAD_ZONE`) and short of its end (`TEST_DRIFT_END`, 30000) for `TEST_DRIFT_NS` (3 s) with no other input is drawn in the warning colour: `Left stick Y drifts: 28 %.` for a pad with a known map, `Axis 1 drifts: 28 %.` for any other. Every note fits whole on both canvases, for every place of every kind. An axis inside the dead zone gets no note: the game does not see it. An axis that rests at its end is a trigger, not a drift. An axis "rests" while it stays within `TEST_AXIS_MOVE` (4096 units) of where it was last counted as an input.
- **Other**: a grid of the raw inputs of the device, one box of 7 characters per input (`B8` over `Select`), in the warning colour when stuck, lit when held; a box with no letter shows `none` as an outline. The grid shows every button that the app reads (`MAX_RAW_BUTTONS`, 32). With more than 18 inputs the boxes do not fit, so each input is one line (`B8 Select`), in 4 columns (portrait: 3). Then `Axes:` and `Hats:` with their values (`none.` when the device has none) (picture 11b).
- **Leave**: A and B (layer 1) held together for `TEST_LEAVE_HOLD_NS` (1 s), counted only for presses that start after the test opens; or `TEST_IDLE_TIMEOUT_NS` (30 s) with no input of this controller (noise inside the dead zone is no input); or the test runs for `TEST_TOTAL_TIMEOUT_NS` (300 s, as the guided mapping), also with input, so a player with one controller, a dead B and an input that chatters gets out (the hint band does not show this limit); or Back from a keyboard or another controller; or the controller goes away. The hint band always says `Hold A+B: leave` and `No input: leave in 24 s` (portrait: `No input: 24 s`). While the test shows, the tested controller sends no UI action: its A, B and D-pad are test inputs, and the hold of A and B is the only action it gives. The test belongs to the controller, not to its port: when another controller goes away and the ports move, the test follows, with the new player number. A control that is held when the test ends gives no action until its release; the other controls act at once, so a stuck button or a drifting stick does not lock the menus. The hotkeys keep working (the blind recovery is a safety rule).
- **The raw watch**: the test reads the raw state of the controller through `PadRoster::watch` (ADR 0038). The pad keeps sending its events, so the menus of the other devices and the hotkeys go on as usual.
- **In a game**: the test opens from the page of a controller (quick menu, `Settings`, `Input`, `Player 1`, `Test controller`). The game is paused under the quick menu, so it sees no input of the test; at resume the buttons still held are held back until their release, as for every quick menu. The `Game:` line reads the input descriptors of the core for the port of the controller, device `RETRO_DEVICE_JOYPAD`; with no descriptor for that port the line is absent. The words follow the layout of the game: the button that feeds Weak Punch says `Weak Punch`. The test opens from the Controls page of the game too (7.3).
- In trial mode (6.5) the choices stand under the lines of the test, and the hint band says `Accept: choose`. The controller drives the choices, so the hold of A and B does not leave.

### 7.3 The Controls page of a game

A page of the quick menu, after `Volume` (`Controls`, icon `map_buttons`, so that it differs from `Controller type`). Its head line is `Player 1` with the name of the controller of port 0, or `No controller`. The head line only informs, so the focus never goes there. The page has no help box. The action rows follow the input descriptors of the core for port 0. Picture 07 (landscape and portrait) shows the whole page.

```
Street Fighter III: 3rd Strike > Controls
+--------------------------------------------+
| Player 1                      Qanba Drone 2 |
| Layout                   Capcom 6  Default > |
| Test controller                             |
| Weak Punch         Y  top row 1     Default |
| Medium Punch       X  top row 2     Default |
|#Strong Punch       L  top row 4        Game#|
| Weak Kick          B  bottom row 1  Default |
| Medium Kick        A  bottom row 2  Default |
| Strong Kick        R2 bottom row 3  Default |
| 3x Punch           R  top row 3        Game |
| Start                 Start         Default |
| Coin                  Select        Default |
| Up                    lever up      Default |
| ...                                         |
+--------------------------------------------+
Accept: change                      Back: return
```

- `Player 1`: the controller of port 0, whose places the rows show.
- `Layout`: the layout of this game for the kind of that controller (7.4), and the level that set it. Disabled with `None for this system` when the system has no layout for any kind, and with `No controller` when port 0 has no controller. When the stored layout has no table for this kind, the row shows the default of the kind with the source `Default` (section 8). Menu (X) on the row removes the choice that the game level stores, also when that choice is not in use for this kind.
- `Test controller`: the test of port 0, with the words of the game.
- **The action rows**: one row per action that the game names, with its words, the letter of the controller in the accent colour, its place, and the level that set it: `Game`, `System`, `All` (accent colour) or `Default` (dim: the layout, or no change). The buttons come first, in the order of the core, then Start, Select and the directions. In portrait a row has two lines, with the letter and the place on the second.
  - Start, Select and the directions show their place alone (`Start`, `Mode`, `lever up`). A stick press shows `left stick` or `right stick`. A controller of the kind `Other` has no places, so its rows show the letter alone.
  - An action with no button shows `none` as the place. So does an action whose letter the kind does not have, unless the player pressed that button for this action: then the row shows the letter alone. An action that a swap moved to such a letter shows `none`, also when the encoder of the controller has a button for that letter.
  - With no controller on port 0 there is no place to show, so the page has no action rows. The resets stay.
- **No descriptors**: the rows are the 16 letters of the RetroPad (A, B, X, Y, L, R, L2, R2, L3, R3, Start, Select, the directions), with the letter as the label.
- **The resets**, at the end: `Reset this game`, `Reset Neo Geo` (the name of the system; the folder in capitals, `Reset NES`, for a name of more than 16 characters) and `Reset all games`. Each asks first, with `Cancel` (focus) and `Reset`. A reset removes the buttons of its level and nothing else: the layout has Menu (X) on its own row. The row is enabled when the file of its level has a `[controls.letters]` of any content, also a damaged one. Else it is disabled with `Nothing to reset`.
- **Menu (X) on an action row** removes the override of the level that set it. After a swap both rows go back together: the other half of the swap goes too, at the same level, also in a game with another layout than the game of the change. The override of an action that holds the returned button goes as well. So the way back never leaves two actions on one button, and never leaves an action without the button that it had by default. One action stays as it is: another one that the player left with no button by the hold. Menu (X) on its own row brings it back. On a row with the level `Default` it does nothing.
- **A change, step by step**:
  1. Accept on `Strong Punch`.
  2. The prompt, in the form of 6.6: the drawing of the controller with the place of the action in the accent colour, `Press the button for Strong Punch`, `Now: R, top row 3`, `No input: cancel in 12 s`, and the hints `Hold: none` and `Keyboard Back: cancel`. Every input of the controller is read here, A and B too. A button counts at its release. A button that is down when the prompt opens counts only after its release. A button held for `MAP_SKIP_HOLD_NS` leaves the action with no button. The times are those of the guided mapping.
  3. The player presses top row 4 (letter L).
  4. When L already does another action that the game names, a dialog: title `Top row 4 does 3x Punch`, text `Swap: top row 4 does Strong Punch, top row 3 does 3x Punch.`, buttons `Cancel` (focus) and `Swap`. When Strong Punch had no button, or one that the kind does not have, the text ends with `3x Punch has no button.` With no answer for 15 s nothing changes. When L does nothing, or feeds a letter that the game does not name, there is no dialog: the change is made at once.
  5. The row shows `L  top row 4  Game`. The change works at once in the game.
  6. At resume the keep prompt of the quick menu asks the level (7.6).
- When the controller goes away during a change, nothing changes, and a notice says so.
- Any letter can be any action. The only limit is one action for each button (8.3). No text says that a change is wrong.

### 7.4 The layout choice of a game

`Layout` opens an option list (picture 09):

```
The King of Fighters '98 > Controls > Layout
+--------------------------------------------+
|#A B C D in a row                    Default#|
| Box: A C over B D                           |
| None: my buttons as they are                |
|--------------------------------------------|
|               Select [=] Start [=]          |
|        +----+  ( ) ( ) ( ) ( )              |
|        | o  |  [A] [B] [C] [D]              |
|        +----+                               |
|          Player 1: Qanba Drone 2            |
+--------------------------------------------+
Accept: use                         Back: cancel
```

- The options are the layouts of the system for the kind of the controller of port 0, then `None: my buttons as they are`. The default of the kind has the mark `Default`; when the kind has no default, `None` has it. The small blue square is on the option in use. A long option takes two lines in portrait.
- A kind with no layout in a system that has layouts for other kinds (a gamepad in a Neo Geo game) shows the list with the one option `None`.
- The drawing shows the actions of the game on the places of the focused option. Under it stands the name of the controller. The names come from the input descriptors of the core at run time; the tables give only the places. The word `button` is left out. A name has at most 3 characters, and 2 on a gamepad, whose buttons are small. One word gives its first characters (`A` for `Button A`, `ABC` for `Buttons ABC`, `Jum` for `Jump`), and several words give their initials (`WP` for `Weak Punch`, `3P` for `3 Punches`). Two actions never have one name: when the names are the same, each shows more of its last word (`SLe` for `Shoot Left`, `SLo` for `Shoot Low`), and when that does not tell them apart, its first character and a digit (`A1`, `A2`).
- The drawing shows what the layout gives. The buttons that the player changed (7.3) go on top of the layout in use, and their rows show them.
- A button that the game does not use is an empty outline. With no descriptors from the core each button shows its letter of the RetroPad. Start, Select and the directions keep their own names.
- A pick stores the id of the layout, or `none`, and acts at once in the game. A pick of the option in use changes nothing, with one exception: when the stored choice is not in use for this kind, the pick replaces it.
- The choice is written at the game level, as every quick menu change, and the keep prompt can move it to the system level (7.6). A layout has no all-games level: the layouts belong to a system.
- Each player's controller has the layout of its own kind (section 8). The list and the picture are for port 0.

### 7.5 The notice of a new controller

Picture 10, over any screen of the game list run:

```
+-------------------------------------+
|New controller                       |
|USB Encoder                          |
|                                     |
|Set up its buttons now?              |
|                                     |
|      [Later]          [Set up]      |
+-------------------------------------+
```

- `Later` (focus) closes it. `Set up` opens the kind picker with the proposal focused, then the guided mapping. Both store that the player answered, and no kind (section 5).
- It does not show in a game (section 5), so it has no disabled button.
- A stored layout below the minimum has the same dialog with the title `Layout not complete` and the text `<name>` and `Missing: Left, B.` (6.2).

### 7.6 The level of a change

The changes of the Controls page are game-level changes of the quick menu. They join the keep prompt of the quick menu (`docs/spec/ui-navigation.md`), which asks at resume (picture 08):

```
+-------------------------------------+
|Keep the changes?                    |
|Keep the new settings for this game  |
|only, for all games of this system,  |
|or for all games?                    |
|Changed: Strong Punch, 3x Punch.     |
|                                     |
| [This game]  [System]  [All games]  |
+-------------------------------------+
```

- The line `Changed:` names the changes (at most 3, then `and 2 more`). It shows for every kind of change, not only controls. An action counts when this game has a button for it that it did not have when the quick menu opened. A button that went back to its default is no change.
- An answer moves only the buttons of this visit. The game at hand plays the same after each answer. When a move alone would change it, for example because the system has a button of its own and the answer is `All games`, the game keeps its buttons too.
- The wider file is written first, and the file of the game loses its buttons only after that write. When the wider file cannot be written, the buttons stay at the game level, and the player gets the notice of the failed write.
- The prompt has no button that takes the changes back. Menu (X) on a row and the resets do that.
- `All games` keeps the overrides of letters at the global level. A layout belongs to a system, so `All games` stores it at the system level, the widest level it has: the next game of that system has the layout, and other systems do not change. The other changes of the same prompt go to all games.
- The owner chose this time (Q3): one question, the one the player knows. No question comes after each change or when the player leaves the Controls page.
- Planned, no task: a Controls page of a system and of all games in Settings.

## 8. The layouts of each system (layer 2)

A layout gives, for some letters of the game, the letter of the controller that feeds it. A letter it does not name takes the same letter. Each table is one-to-one (a data test checks it), so no layout puts two actions on one button or leaves a button with none. The tables below list only the letters that change. "Game L <- R" means: the game's L comes from the controller's R.

| System (core) | Kind | Layout | Game letter <- controller letter | Source |
| --- | --- | --- | --- | --- |
| `arcade` (fbneo) | 8-button stick | `Capcom 6 buttons` (default) | L <- R, R <- R2, L2 <- L, R2 <- L2 | src (FinalBurn Neo Classic table, `others.md` 3.1); the macros on L2, R2: needs-check |
| `arcade` (fbneo) | 6-button stick, 6-button pad | none needed | | src: Classic is the 6-button panel |
| `neogeo` (fbneo) | 8-button stick | `A B C D in a row` (default) | Y <- R2, X <- L2, R2 <- Y, L2 <- X | src (Classic Neo Geo table); what top row 1 and 2 give then (macros): needs-check |
| `neogeo` (fbneo) | 8-button stick, 6-button stick, 6-button pad | `Box: A C over B D` | B <- Y, Y <- X, A <- B, X <- A | src (Modern = box) and analysis |
| `neogeo` (fbneo) | 6-button stick, 6-button pad | `A B below, C D above` (default) | none (Classic as it is) | src; owner decision Q1 |
| `neogeo` (fbneo) | Gamepad | none needed (the Neo Geo CD pad) | | doc |
| `megadrive` (genesis_plus_gx) | 6-button stick, 6-button pad | `Mega Drive 6 buttons` (default) | L <- Y, R <- L, Y <- B, B <- A, A <- R | doc (Genesis Plus GX table); that `RETRO_DEVICE_JOYPAD` gives the 6-button pad to a 6-button game: needs-check |
| `megadrive` (genesis_plus_gx) | 8-button stick | `Mega Drive 6 buttons` (default) | L <- Y, Y <- B, B <- A, A <- R2, L2 <- L, R2 <- L2 | doc and analysis; same check |
| `saturn` (no core ships yet) | 6-button stick, 6-button pad | none needed | | doc (Beetle Saturn table) |
| `saturn` | 8-button stick | `Saturn 6 buttons` (default) | L <- R, R <- R2, L2 <- L, R2 <- L2 | doc and analysis |
| `naomi`, `atomiswave` (flycast) | 8-button stick | `Arcade panel: 1 2 3 over 4 5 6` | B <- Y, A <- X, Y <- R, X <- B, R <- A, L <- R2, R2 <- L | src (`nao_joymap` and `aw_joymap`, `docs/spec/dreamcast.md`, section 6); needs-check |
| `naomi`, `atomiswave` (flycast) | 6-button stick, 6-button pad | `Arcade panel: 1 2 3 over 4 5 6` | B <- Y, A <- X, Y <- L, X <- B, R <- A, L <- R | same source; needs-check |
| `psx`, `dreamcast`, `nes`, `snes` | all | none needed | | doc: the 8-button stick is the layout of a PlayStation fight stick |
| every system | every kind | `None: my buttons as they are` | | |

The layout that a controller gets, on each port of the players (0 to 3):

1. The stored choice `none`: no layout, for every controller.
2. A stored layout that has a table for the kind of the controller: that layout.
3. Else the default of the kind (8.2). So the choice for the stick of player 1 does not take the default of the pad of player 2 away. The stored choice stays in the file, and it applies again to a controller whose kind has it.
4. No default for the kind, or no layout for the system and the core: the letters of the controller as they are.

One function gives the layout to the list, to the picture and to the game.

- The layouts of Naomi and Atomiswave ship with `needs_check = true`: they are offered as a choice, never as the default, until a trace of the input descriptors of Flycast confirms the table (T165, tier 3). The core has buttons 1 to 8 on B, A, Y, X, R, L, R2 and L2 (`docs/spec/dreamcast.md`, section 6). On the 8-button stick, buttons 7 and 8 are the fourth column. With `None` the picture shows what the core reports.
- The Gamepad and `Other` kinds get no layout by default: the cores are made for a pad.
- FinalBurn Neo keeps `RETRO_DEVICE_JOYPAD` (Classic). Every translation is NEPTRON's, so one code path serves every core, and the descriptors of Classic name the actions.

### 8.1 The two stick defaults, checked

The owner's defaults are consistent with `others.md` (8 buttons: the modern fight stick, the FinalBurn Neo Modern type, the Batocera "Modern Fightstick"; 6 buttons: the libretro classic panel, FinalBurn Neo Classic, MAME 2003-Plus "6-Button"). Two findings:

1. **Column 3 differs.** Top row 3 is L on 6 buttons and R on 8 buttons; bottom row 3 is R and R2. So one translation per system cannot serve both sticks: FinalBurn Neo Capcom and Saturn are right on a 6-button stick with no change, but on an 8-button stick Strong Punch would be on top row 4. **Fix**: a layout has one table per kind (section 8.2). The 8-button stick gets the table L <- R, R <- R2, L2 <- L, R2 <- L2 for these systems. Both defaults stay: the 8-button default is what every branded stick sends (the SDL3 positions), so a known stick needs no mapping; the 6-button default keeps L and R for console games and needs no change for FinalBurn Neo and Saturn. A 6-button default of Y X R / B A R2 would give one table for both sticks, but it would lose L on a 6-button stick in SNES games.
2. **Neo Geo A B C D in one row does not fit a 6-button panel** (3 buttons a row). **Fix**: on a 6-button stick or pad the default is `A B below, C D above` (FinalBurn Neo Classic, no change), and `Box` is the choice. Owner decision Q1.

### 8.2 The file `data/input/layouts.toml`

```toml
format = 1

[[system]]
system = "neogeo"
core = "fbneo"

[[system.layout]]
id = "row"
name = "A B C D in a row"
source = "FBNeo retro_input.cpp, Classic Neo Geo table; macros needs-check"
short = "A B C D"
stick8 = { y = "r2", x = "l2", r2 = "y", l2 = "x" }

[[system.layout]]
id = "rows"
name = "A B below, C D above"
source = "FBNeo Classic, as it is"
stick6 = {}
pad6 = {}

[[system.layout]]
id = "box"
name = "Box: A C over B D"
source = "FBNeo Modern Neo Geo table"
stick8 = { b = "y", y = "x", a = "b", x = "a" }
stick6 = { b = "y", y = "x", a = "b", x = "a" }
pad6 = { b = "y", y = "x", a = "b", x = "a" }
```

- Keys of a table: the letter of the game. Values: the letter of the controller. Names as the control keys of `pads.toml`.
- Kind keys: `gamepad`, `pad6`, `stick6`, `stick8`, `other`. A layout without a table for a kind is not offered for that kind. An empty table is a layout that changes nothing.
- The default for a kind is the first layout in the file that has a table for it and no `needs_check = true`. None: `None`.
- `short` is the name for the narrow value column of the row `Layout`. It is optional: with no `short` the name is cut to the column.
- `source` is required. An `id` has 1 to 32 characters of `a-z`, `A-Z`, `0-9` and `_`. `auto` and `none` are not ids, because the settings give them a meaning (section 9). The settings store the ids, so an id never changes.
- `format` follows the rules of `data/cores`: a new optional key keeps 1. The parser is pure and tested.
- A damaged file never stops the boot or a game. A missing file, a file that does not parse or a file of another format gives no layouts. A `[[system]]` entry with a damaged layout is lost whole: without that layout the next one (`Box`) would become the default with no notice. The other systems keep theirs. The games of a lost entry get `None`, and each problem is a log line `input: layouts.toml: ...`.
- `data/input/controllers.toml`, format 1: `[[controller]]` with `vendor`, `product` (hex), `name` (for the reader), `kind` and `source`. It has no map fix: a different button order of a known controller is a line in `data/input/gamecontrollerdb.txt`, so one file holds every map that NEPTRON ships.

### 8.3 One button, one action

The overrides go on top of the layout, the widest level first: all games, then the system, then the game. The result is always one-to-one. One function gives it to the page, to the prompt and to the game (`OverrideLayers::resolve`).

- An override gives its action a button. The action that had this button takes the button that became free. So a stored swap that meets the layout of another system or of another kind leaves no button that does nothing. The row of the action that moved shows the level of the override that moved it.
- An action with no button (`""`) stays with none. Its button is free, and does nothing.
- Two overrides of one level that name the same button: the later one, in the order of the letters, loses its button, and the log has a line. This can come only from a file that was changed by hand.
- A change writes only the actions whose button changes: the one that the player chose, and the one that had the button. An action that would lose its button only because of this change gets an entry too. The other overrides of the level stay as they are, also when another layout is on screen. An action that goes back to what the wider levels give loses its entry.
- The keep prompt does the same at the wider level. An action of that level that loses its button to a kept change gets a new entry there.
- A swap is one choice and one moved action, and the moved action names the choice. Menu (X) removes the choice, all that it moved, and the overrides that stand on a returned button in the layout on screen.
- Two swaps can move one action: A takes the button of X, then B takes the button that X got. X then names the last choice, B. In the layout of the change Menu (X) takes both swaps back. In another layout it can take only one choice back, and the other choice stays. Menu (X) on its row or the reset removes it.

## 9. The stored formats

All additions are append-only.

**`config/input/pads.toml`, version stays 1.**

```toml
[[controller]]
identity = "8f3a2b1c0d4e5f60"
name = "USB Encoder"
kind = "stick8"
```

- A new table: an older build keeps it as an unknown table and writes it back. A file with no such table loads as before, with the kind from the list or the proposal. A damaged entry loses only itself. The identity rules of a `[[pad]]` hold (one value in any case, the last entry wins, unknown keys are kept).
- A new binding text for an axis control: `b4,b5` (two digital inputs, minus then plus); also `h0left,h0right`. An older build reads it as a damaged binding and loses only that one.
- The reserved keys `system` and `game` of a `[[pad]]` stay reserved and unused. Overrides are not device maps: a per-game device map would also change the quick menu of that game on that controller, which breaks the rule of section 3. Overrides go to the settings, with the levels, the keep prompt and the resets that the settings have.

**Settings files** (`games/<system>/<game>.toml`, `systems/<system>.toml`, `global.toml`), a new table, read by `neptron-settings` like the `[core.<id>]` tables:

```toml
[controls]
layout = "box"        # game and system levels only

[controls.letters]
l = "l"               # the player gave the game's L the controller's L
l2 = "moved_r_by_l"   # the choice for L took the button of L2, which got R
r3 = ""               # the player left the game's R3 with no button
```

- `layout` is the schema key `controls.layout`: `auto` (the default: each controller gets the default of its kind), `none`, or the id of a layout. An id that no layout of the system has acts as `auto`.
- `[controls.letters]` has a letter of the game as the key and a letter of the controller, or `""` for no button, as the value. Every level can hold it. The names are the control keys of `pads.toml`. The other half of a swap is `moved_<letter>_by_<action>`: the letter that it got, and the letter of the game whose choice took its button. With no button for it, it is `moved_by_<action>`. It gives the action the same button as the letter alone. The rest says that the player did not choose this button, and which choice is the other half, so the pair is certain on every layout. The rows (7.3) and the way back need both.
- A moved entry whose choice is not in the file acts as its button. Menu (X) on its row removes it, with the other entries that the same choice moved.
- An older build reports `[controls]` as unknown keys, keeps them in the file and ignores them.
- One table serves every port: an override names letters, so it means the same on every controller of the player (owner decision Q4: two identical sticks need one change).
- A key that is not a letter, or a value that has none of the forms above (`moved_`, `moved_r` and an entry that is moved by its own action too), is skipped with a log line, and so is the second of two letters with one button. The other entries stay. A damaged table never stops a game. A reset removes the whole table of its level, with the damaged entries.

## 10. Where each part sits in the code

| Part | Crate | Notes |
| --- | --- | --- |
| `Kind`, the places of each kind, the proposal of section 5, the steps of 6.3, the lookup of a controller by vendor and product, `ControlTable` (`control_table.rs`), the layouts of a system and the one that a kind gets (`game_layout.rs`), the overrides of the three levels and what they give (`overrides.rs`), the prompt for one button (`letter_prompt.rs`) | `neptron-input` | pure, tested with no I/O. `ControlTable` is one-to-one, and `with` swaps two buttons |
| `watch(Option<PadKey>)` and `watched()` on `PadRoster`: the raw state of a pad that keeps sending its events | `neptron-input` (`sdl.rs`, `scripted.rs`) | ADR 0038 |
| `pad_facts(PadKey)` on `PadRoster`: the USB ids, the printed labels and the known map of a pad | `neptron-input` (`facts.rs`, `sdl.rs`, `scripted.rs`) | ADR 0039 |
| The guided mapping by kind, one letter for each input, two inputs for an axis | `neptron-input` (`guided.rs`, `player_map.rs`) | |
| The game pad of each port: `PadMask::pad`, then the `ControlTable` of the port, then `host.set_pad` | `neptron-session` (`pads.rs`, `session/frame.rs`) | `Session::set_controls(port, table)` at launch, at a change of the layout or of a button, and when a controller comes, goes or moves; `Session::watch` in a game. ADR 0040 |
| A trigger follows its letter: the game's L2Analog takes the travel of the controller letter that feeds L2 (0 or 32767 for a button) | `neptron-session` | |
| The input descriptors to the app | `neptron-libretro` (exists), re-exported through `neptron-session` | no change of the host |
| `[controls]` in the settings files, its levels and reset | `neptron-settings` | `layout` is an entry of the schema. `[controls.letters]` is a table of its own, like `[core.<id>]`: `Layer::letters`, `set_letter`, `remove_letter` |
| The drawings, the test screen, the steps with a drawing, the Controls rows, the kind picker | `neptron-ui` | own types; `Snapshot::pad_test` is `Copy` |
| The pages, the files, the notices, the keep prompt line | `apps/neptron` | It parses `controllers.toml` (`controllers.rs`), `layouts.toml` (`layouts.rs`) and `pads.toml` (`pad_maps.rs`) and gives `neptron-input` plain data. A missing or damaged `controllers.toml` or `layouts.toml` gives log lines and never stops the boot. `controls_page.rs` makes the Controls page and the table of a controller, `shell/controls.rs` gives the tables to the session. `game_controls.rs` makes the action rows, the resets and the texts of a change, and `shell/game_controls.rs` carries them out |
| `layouts.toml`, `controllers.toml` | `data/input` | |

The frame thread allocates nothing for this work: `ControlTable` is a fixed array per port (`Copy`), resolved off the frame (at launch and at a change); the test reads `RawState` and the port state (`Copy`); its texts are built again each frame, into fixed buffers of the snapshot.

### 10.1 Contracts that change

| Contract | Change | ADR |
| --- | --- | --- |
| `PadRoster` (trait of `neptron-input`) | adds `watch` and `watched` | ADR 0038 |
| `PadRoster` | adds `pad_facts`: the layout, the USB vendor and product, the printed labels of the face buttons and the known map as raw inputs. A source with no facts gives `None`. The facts help and limit nothing | ADR 0039 |
| `Session` API | adds `watch`, `watched` | ADR 0038 |
| `Session` API | adds `set_controls`, `controls`, `input_descriptors` | ADR 0040 |
| The rule "the menus read layer 1 only" | a new safety rule of the input path | ADR 0040 |
| `pads.toml` | new table `[[controller]]`, new binding text; version 1 | none (append-only) |
| Settings files | new table `[controls]` | append, no ADR of its own (in ADR 0040) |
| `data/input/*.toml` | new files, format 1 | none |
| `Snapshot` of `neptron-ui` | new `Copy` fields | none (API of a crate) |
| Control protocol | none | |

## 11. The tasks

### T163: the test screen (and this spec)

- Delivers: this spec and its pictures; ADR 0038; `watch` and `watched` in the SDL3 source and the scripted pads; `Kind`, its places and the proposal (pure, no storage yet: the test draws the proposed kind of rows 3 to 6 of section 5); the drawings of the five kinds; the row `Test controller` first on the page of a controller; the test screen from that row, in the game list and in a game (read only), with the last input line, the letters with no place, sticks, triggers, stuck and drift notes, the leave rules. The drawing header and the place rows of the page (picture 01) come with T164. No controller gets the kind `6-button pad` in T163: detection never proposes it, and only the kind picker of T164 gives it. Its drawing and its scene exist now.
- Tests: the watch does not stop the events of the pad; the proposal of each row of section 5; leave by A+B held 1 s, not by a stuck A; the 30 s idle; the 300 s total; the test follows its pad when the ports move; no note is cut; Back from the keyboard; drift above and below the dead zone; a stuck input; the snapshot is `Copy` and the frame allocates nothing; the crawler reaches `pad-test` and leaves it.
- Goldens: `screens/pad-test-stick8`, `-stick6`, `-pad6` (with a stuck button), `-gamepad` (with a drifting stick), `-other`, `-in-game`, `-stuck` (a gamepad with a stuck button in a game, the most lines under the largest drawing), `-other-full` (32 inputs), in landscape; `-stick8`, `-gamepad`, `-other`, `-in-game`, `-stuck` and `-other-full` also in portrait.
- Hardware: an 8-button stick on a generic encoder and a known fight stick; an Xbox or DualShock pad (sticks, triggers); a worn stick (drift) on a CRT at 240 lines.

### T164: a mapping that shows where to press

- Delivers: ADR 0039 and `pad_facts`; the `[[controller]]` kind in `pads.toml`; `controllers.toml`; the `Kind` row and picker; the notices `New controller` and `Layout not complete`; the guided mapping by kind with the drawing; one letter for each input; two inputs for an axis; change one button; the printed label of a button of a known pad in the place rows and the last input line, when SDL3 gives one that differs from the letter; the trial on the test screen with `Cancel`, `Redo`, `Keep`; `Layout not complete` with `Map them`; `input-remapping.md` and `pad-model.md` (Q4) brought to the behaviour as built.
- Tests: the steps of each kind and the derived directions (hat, axis, buttons); skip and skip the rest; an input that has a letter already; the minimum and `Map them`; a change of one button with and without the trial; the file with the new table and binding text, read by the rules of an older build (unknown table kept, damaged binding lost alone); Back in the trial gives the old map back (Q2); A at once keeps; no input gives the old map back; a pad that goes away on each screen; the notice waits for the game list.
- Goldens: `screens/pad-page-stick8`, `-gamepad`, `-other`; `screens/pad-kind`, `-gamepad`, `-other`; `screens/pad-mapping-lever`, `-stick8`, `-gamepad`, `-stick-move`, `-other`, `-skip`, `-taken`; `screens/pad-change-one`, `screens/pad-change-shared`; `screens/pad-trial`, `-gamepad`; `screens/pad-incomplete`; `screens/notice-new-controller`. The crowded ones are also in portrait.
- Hardware: map two identical sticks once; a 6-button pad; a dance mat or an adapter as `Other`.

### T165: each system gets the right buttons

- Delivers: `layouts.toml` with section 8; the `ControlTable` in the session after the menu mask; the trigger rule; `[controls] layout` at the game and system levels; the quick menu page `Controls` with `Player 1`, `Layout`, `Test controller` and the layout choice (picture 09); ADR 0040.
- Tests: every table is one-to-one; the default per kind; `needs_check` is never the default; the session gives the core the translated pad and the menus the untranslated one (a scripted stick in a FinalBurn Neo, Neo Geo and Mega Drive game through `neptron-testcore`); the quick menu combination still opens with any layout; two players with controllers of two kinds each get their own layout, and a stored `None` counts for both; a damaged file or entry gives `None` with a log line; the crawler reaches the page and each option.
- Tier 3: `core-trace` records the input descriptors and the controller list of FinalBurn Neo (a CPS2 game and a Neo Geo game), Genesis Plus GX (a 6-button game) and Flycast (a Naomi fighter), and settles each needs-check of section 8.
- Goldens: `screens/quick-menu-controls`, `-none` (a system with no layouts); `screens/layout-neogeo`, `-box`, `-stick6`; `screens/layout-capcom`, `-none`; `screens/layout-megadrive`, `-pad6`; `screens/layout-gamepad`; `screens/layout-naomi`. `quick-menu-controls`, `layout-neogeo`, `-stick6`, `layout-gamepad` and `layout-naomi` are also in portrait.
- Hardware: Street Fighter III, KOF '98 and a Mega Drive 6-button game on the 8-button stick, by the owner.

### T166: the controls of a game

- Delivers: the action rows with the descriptors, the change with the `Swap` question, an action with no button, the level of each row, Menu (X) on a row, the three resets, the `Changed:` line of the keep prompt.
- Tests: resolution game > system > all > layout; a reset per level; `Swap`; one button for each action with any single override on every shipped layout and kind; the way back of both rows of a swap, on every layout; a change on one layout leaves the stored buttons of another; no override can change a menu action, the quick menu combination or the hotkeys (a game with A and B swapped and the quick menu still opens with Accept on A); no descriptors; a damaged file; two players; the crawler reaches each row kind.
- Goldens: `screens/game-controls`, `-override`, `-no-button`, `-no-names`, `-gamepad`, `-resets`, `-no-resets`; `screens/controls-change`, `-swap`, `-reset-game`, `-reset-system`, `-reset-all`; `screens/quick-menu-keep-controls`; all in landscape and portrait. `screens/controls-swap-no-button` in landscape.
- Hardware: change and reset at each level in a game on the CRT.

## 12. The pictures

In `target/ui/controls-design/`, PNG at 3x, made with the real font and palette by a throwaway script (`tools/mock.py`, not in the repository):

| File | Screen |
| --- | --- |
| `01-controller-page@3x.png` | page of an 8-button stick |
| `02-test-stick8-in-game@3x.png`, `-portrait` | test of an 8-button stick in a game, with the words of the game |
| `03-test-gamepad@3x.png` | test of a gamepad: sticks, dead zone, triggers, drift. It shows raw names (`Axis 1`); a pad with a known map has the standard names (`Left stick Y`, section 7.2) |
| `04-test-pad6@3x.png` | test of a 6-button pad with a stuck button. It leaves out the two shoulders (L2, R2); the drawing has them, because they are places of the kind (section 4) |
| `05-guided-mapping-stick@3x.png` | a step of the guided mapping on a stick |
| `06-change-one-button@3x.png` | change of one button |
| `07-game-controls@3x.png`, `-portrait` | Controls page of a game with one override |
| `08-keep-level@3x.png` | the level question after a change |
| `09-layout-neogeo@3x.png` | the layout choice of a Neo Geo game |
| `10-new-controller-notice@3x.png` | the notice of a new controller. The text as built is shorter (7.5) |
| `10b-kind-picker@3x.png` | the kind picker |
| `11-controller-page-other@3x.png` | page of a controller of the kind `Other` |
| `11b-test-other@3x.png` | test of a controller of the kind `Other` |

The screens as built are the goldens of section 11. They differ from the pictures in the texts that the owner removed (no explaining sentence), in the first focus of the trial, in the question of 6.6, and in the question of a swap in a game (`Cancel` and `Swap`, 7.3).

## 13. Known limits

- A device that cannot meet the minimum (one button, no direction: a single switch box) gets no map. A later item can join such a device to the port of another controller, as keyboards join port 0.
- A two-player encoder that shows as one device plays as one port.
- The overrides cover the buttons and the directions. The sticks and the trigger travel pass as they are.
- A controller of a known map whose SDL3 mapping is not readable cannot change one button alone (6.6).
- An override holds letters and not places. A change kept for `All games` can meet a system with another layout: there the same letters are on other places, so the change moves other buttons than in the game where the player made it. Menu (X) on the row of either action of the swap removes the whole swap, for all games.
- Turbo and macros of the player are not built.
- The keyboard shares port 0 with the first pad. While a pad is on port 0, the keyboard goes through the table of that pad. A keyboard alone keeps its letters.
- A controller that is plugged in during a game gets its table one frame after it connects.
- A pad with no L2 and R2 presses them with L and R in a system with analog triggers (`docs/spec/pad-model.md`). This rule is part of layer 1, so a table reads the result. On Naomi and Atomiswave such a controller presses two buttons of the game with one shoulder: a press of L or R is also a press of button 7 or 8. This is so with `Arcade panel` and with `None`.

## 14. The answers of the owner

The owner answered every question of the design on 2026-12-21. No question is open.

| # | Question | Answer |
| --- | --- | --- |
| Q1 | Neo Geo on a 6-button stick or pad: A B C D cannot be one row of 3. | `A B below, C D above` (FinalBurn Neo as it is). `Box: A C over B D` is one choice away. |
| Q2 | Back in the trial `Keep this layout?` | Back gives the old layout back at once, as `Keep this picture?`. |
| Q3 | When to ask the level of a change in the Controls page | Once, in the keep prompt at resume, as every quick menu change. |
| Q4 | Overrides for all players, or per player | One set for all players. Per player is a later item if asked. |
