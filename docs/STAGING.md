# Battle staging

Reference of `crates/stage`, the crate that stands between the rules of a battle and its picture. It takes the events that [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core) logs and describes moments: who stands where, in which posture, under which camera, with which line of text and which sounds. The crate declares its inputs, its output and their bounds. It holds no code that plays a script.

The crate decides nothing and changes no result. It is `no_std` and depends on `playdqmj1-core` alone. `crates/stage/tests/architecture.rs` refuses any other dependency, a clock, a file, a global, a float and every name of the core that its list does not admit: the list holds no rule and no type with a hidden state.

## Time

The unit is the step: two refreshes of the console, `REFRESHES_PER_STEP`. `Pace` is one, two or four steps at a time and changes no duration. The caller plays the sounds of every step and draws the last moment.

`since` is the step where a posture, a camera shot, an effect or a number began. The frame of an animation is `step - since`. Two moments are interpolated only when their `since` is equal; otherwise the picture cuts.

## Inputs

| Type | Content | Bound | Refusal |
| :--- | :--- | :--- | :--- |
| `Opening` | board of the viewer, masters, scenery, music, message speed, camera seed | one monster or more on each side; a scenery name of 1 to 7 visible ASCII signs | `OpeningError` |
| `Script` | events of a turn, board after it | 640 events; none that the viewer of the board must not see, none that hides what is its own | `ScriptError` |
| `Lengths` | frames of each posture and effect file | 1 to 512 frames, slot below 8, file below 512 | `LengthError` |
| `MessageSpeed` | setting of the game | 0 to 7 | `None` |
| `StageTables` | effects, looks, species and messages read by the core | the readers of the core | `FormatError` of the core |

`Script::new` judges each event with `ShownEvent::of`, so a hidden amount cannot enter. Events logged for another viewer are refused at the first recovery or item that they hide from its owner. Events without one are the same for every viewer, except the MP changes that only their owner is told, which are then missing. The camera of a blow is drawn from `Opening::camera_seed`, never from the generator of the rules. `crates/stage/tests/bounds.rs` holds each bound.

## Output

A `Moment` is plain data in the fixed point of the game, 4096 for one. It holds no reference, compares exactly and stays below one kibibyte (`crates/stage/tests/moment.rs`).

| Field | Content |
| :--- | :--- |
| `step`, `phase` | steps since the opening; entrance, orders, action, closing or over |
| `actors` | place, point faced, posture, opacity from 0 to 31, number shown; HP and MP for the side of the viewer only |
| `camera` | eye and target; the field of view is 30 degrees |
| `effects`, `sounds`, `gaps` | at most 8, 4 and 4 |
| `caption` | section, entry and page of a message with its values, or an event to write as plain text; whether a key is awaited |

Command `0xFD` of a text opens its next page. The `since` of a caption is the step where its page began.

A `Gap` names what could not be staged, such as a figure without a model, for the log of the caller. An event without staging is a line of text and never stops the scene.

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

The original draws from its main generator at every step, even when nobody acts. Its later draws therefore depend on how long the scene lasts. The rules of the core do not follow this: a battle here matches the rules of the original, not the draws of a given console.

## Comparison with the original

No scene is compared with the original: that needs the code that plays a script. The rules of such a comparison follow.

`0x0221E418` counts the steps of a battle. A recording of the memory at every refresh is reduced with this counter to the last refresh of each step, because the writes of one step can span two refreshes. A step that lasts longer than two refreshes while a file loads is to be reported, not reproduced.

Phase, action, posture, place, message, HP, effect and camera have to be equal, in fixed point. The comparison has to refuse a recording with a missing step, a pause shorter by one step and an unexpected `Gap`. A recording holds data of the game and stays out of this repository.

Not measured: critical and missed blows, spells, healing, ailments, items, several targets, sounds, numbers and the opacity of a fallen monster.
