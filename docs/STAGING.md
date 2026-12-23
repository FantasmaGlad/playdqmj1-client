# Battle staging

Reference of `crates/stage`, the crate that stands between the rules of a battle and its picture. It takes the events that [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core) logs and describes moments: who stands where, in which posture, under which camera, with which line of text and which sounds. `Stage` plays the script of each turn and gives one moment per step.

The crate decides nothing and changes no result. It is `no_std` and depends on `playdqmj1-core` alone. `crates/stage/tests/architecture.rs` refuses any other dependency, a clock, a file, a global, a float and every name of the core that its list does not admit: the list holds no rule and no type with a hidden state. It also refuses an allocation in the sources that a step runs.

## Time

The unit is the step: two refreshes of the console, `REFRESHES_PER_STEP`. `Pace` is one, two or four steps at a time and changes no duration. The caller plays the sounds of every step and draws the last moment. `crates/stage/tests/machine/replay.rs` checks that every pace gives the same moment to the same step.

`since` is the step where a posture, a camera shot, an effect or a number began. The frame of an animation is `step - since`. Two moments are interpolated only when their `since` is equal; otherwise the picture cuts.

## Inputs

| Type | Content | Bound | Refusal |
| :--- | :--- | :--- | :--- |
| `Opening` | board of the viewer, masters, scenery, music, message speed, camera seed | one monster or more on each side; a scenery name of 1 to 7 visible ASCII signs | `OpeningError` |
| `Script` | events of a turn, board after it | 640 events; none that the viewer of the board must not see, none that hides what is its own | `ScriptError` |
| `Lengths` | frames of each posture and effect file; `Stage` does not read it | 1 to 512 frames, slot below 8, file below 512 | `LengthError` |
| `MessageSpeed` | setting of the game | 0 to 7 | `None` |
| `StageTables` | effects, looks, species and messages read by the core | the readers of the core | `FormatError` of the core |

`Script::new` judges each event with `ShownEvent::of`, so a hidden amount cannot enter. Events logged for another viewer are refused at the first recovery or item that they hide from its owner. Events without one are the same for every viewer, except the MP changes that only their owner is told, which are then missing. `Opening::camera_seed` is kept for the camera of a blow, which never draws from the generator of the rules. `crates/stage/tests/bounds.rs` holds each bound.

## Playing

`Stage::open` gives moment 0 with the music of the battle. `Stage::step` gives the next moment. A clone goes on from its step with the same moments.

`Stage::resume` opens a battle that has already begun: it awaits orders at once and plays no entrance. The board of the core does not say that a monster of the viewer left, so each one with HP is shown standing with `Gap::MaybeLeft`.

`Stage::step` is told whether the key is down. A wait ends when the key goes down during it: a key held for several steps or already down before the wait answers nothing more. The caller gives the same state to the two or four steps of a pace.

| Phase | Begins | Ends |
| :--- | :--- | :--- |
| entrance | with the battle, when a master faces the viewer: line 15 of section 1 of `message1` | when its window closes |
| orders | after the entrance or a script | with `Stage::play`, which is refused in any other phase and for a board with other fighters or another viewer |
| action | with the first event of a script | after its last event |
| closing | with the event that ends the battle | after the last event of the script |
| over | after the closing | never |

Each event opens a window, one after the other, and its window shows the event as plain text for one pause and is counted in `unstaged`. The game chooses the text of an event by the action, the side and the state of the fighter, at `0x021DFFA4`, `0x021E05F4` and `0x021E084C`; the core does not hold this choice. The number of a change shows while the window is open. HP, MP and standing change one step after it closes, and the next event begins at that step. Between two actions, 30 steps more pass. The events mark an action as follows (`crates/stage/src/action.rs`).

| Limit | Mark |
| :--- | :--- |
| before the action of a monster | `ActionStarted` or `ActionLost`, or just before the latter the price paid in vain or the end of the ailment that it names |
| after an item | `ItemUsed`, which the core logs after the effects of the item, when another action follows |

An item used after the action of a monster has no mark where it begins, so no step passes between the two. The core plays items first unless a monster is faster than their fixed rank.

After the last event, the values of the board of the script replace the ones shown, with `Gap::VitalsDrift` for each fighter that differs. A monster that left stays away until an event revives it, because its board does not say that it left. `crates/stage/tests/machine/game.rs` plays whole battles with a ROM and finds no difference for a player or a spectator.

`Stage::skip` plays the steps until the next action, orders or the end, and answers every awaited key. It gives the last moment, with the last music asked, the gaps of all steps and the number of their unstaged events, and drops the other sounds. Beyond 8 gaps, the last one is `Gap::Crowded`.

Only orders, the end and an awaited key last until the caller acts. Any other wait ends: a line has at most 8 pauses, twice what the longest line of the game has, and a script of 640 events ends within 62,081 steps when each key is answered at once (`LONGEST_SCRIPT`). A line that is cut short or pauses more often closes with `Gap::BrokenMessage`.

The monsters and the masters stand where `0x021C1F7C` puts them, the side of the viewer in front. The camera keeps the first position of the menu, all postures are at rest and no effect plays.

## Output

A `Moment` is plain data in the fixed point of the game, 4096 for one. It holds no reference, compares exactly and stays below one kibibyte (`crates/stage/tests/moment.rs`).

| Field | Content |
| :--- | :--- |
| `step`, `phase` | steps since the opening; entrance, orders, action, closing or over |
| `actors` | place, point faced, posture, opacity from 0 to 31, number shown with its kind, MP lost apart from MP gained; HP and MP for the side of the viewer only |
| `camera` | eye and target; the field of view is 30 degrees |
| `effects`, `sounds`, `gaps` | at most 8, 4 and 8 |
| `unstaged` | number of events shown only as text since the moment before |
| `caption` | section, entry and page of a message with its values, or an event to write as plain text; whether a key is awaited |

Command `0xFD` of a text opens its next page. The `since` of a caption is the step where its page began.

A `Gap` names what could not be staged, such as a figure without a model, for the log of the caller. An event without staging is a line of text, is counted in `unstaged` and never stops the scene.

## Durations of the original

Read or measured in the European version under an emulator, over three actions of one turn: two blows and a breath. Not compared with a console. Addresses are those of overlay 1, except `0x0206DFF0`, in the ARM9 binary.

| Duration | Steps | Source |
| :--- | :--- | :--- |
| Launch of an action | value of `BtlChrTimeTbl` for the species and the posture | `0x021C6B1C`, `0x021C6968` |
| Posture of an attack or a breath | frames of its `.nsbca` | file |
| Posture of a wounded monster | frames of its `.nsbca`, less one | file |
| Effect | frames of its `.efc`, plus three | file |
| Pause in a message, command `0xE9` | 16, plus 8 for each notch of the setting; a key at 7 | `0x0206DFF0` |
| Message window | its pauses, plus two; 1 without a pause | `message1` |
| Next part after the launch | 1; 2 when the launch plays an effect | `0x021B3C88` |
| Damage message after the effect starts | 1 | `0x021B3C88` |
| HP after the window closes | 1 | `0x021B6068` |
| Next action after the HP | 29 or 30; the cause of the difference is unknown | measured |

`Stage` keeps the pause, the window, the HP after the window and 30 steps before the next action. It does not play the others. After the window of the death that ended the recorded battle, the original waited 24 steps before its next state; `Stage` waits none.

The original draws from its main generator at every step, even when nobody acts. Its later draws therefore depend on how long the scene lasts. The rules of the core do not follow this: a battle here matches the rules of the original, not the draws of a given console.

## Comparison with the original

No scene is compared with the original. The rules of such a comparison follow.

`0x0221E418` counts the steps of a battle. A recording of the memory at every refresh is reduced with this counter to the last refresh of each step, because the writes of one step can span two refreshes. A step that lasts longer than two refreshes while a file loads is to be reported, not reproduced.

Phase, action, posture, place, message, HP, effect and camera have to be equal, in fixed point. The comparison has to refuse a recording with a missing step, a pause shorter by one step and an unexpected `Gap`. A recording holds data of the game and stays out of this repository.

Not measured: critical and missed blows, spells, healing, ailments, items, several targets, sounds, numbers and the opacity of a fallen monster.
