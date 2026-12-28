# Avatar format

One JSON file per avatar, drawn by `player.js` (browsers) and `app/src/player.rs` (app preview).
Both must support everything here. To add an avatar: write the rig, add it to `proto::Character`
and to `avatars::rig`.

The canvas is 1000×1000, y down, standing on the bottom edge. `colors` gives the four adjustable
colours (`skin`, `hair`, `eyes`, `top`) a label and a default. `parts` are drawn in order:

| Key | Meaning |
|---|---|
| `d` | Path. Only `M L Q C Z`, absolute, a letter before every segment, spaces between everything |
| `e` | Ellipse instead of `d`: `[cx, cy, rx, ry]` |
| `to` | Other shapes per parameter, blended in by its value. Same letters in the same order as `d` |
| `fill`, `stroke` + `w` | Colour, or `{"lin": [x1,y1,x2,y2], "stops": [[0, c], …]}`, or `{"rad": [cx,cy,r], …}` |
| `a`, `alpha` | Opacity, and how much each parameter adds to it |
| `move`, `rot`, `scale`, `at` | Shift, degrees and size added per parameter; `at` is the pivot |
| `clip` | Shape that `parts` inside are cut to |
| `parts` | Children; they inherit position and opacity |
| `mirror` | Also draw a copy on the other side (`…L` parameters become `…R`) |
| `note` | Comment |

Colours: `#rrggbb`, `#rrggbbaa`, `$hair`, `$hair:-0.3` (30% darker), `$hair:0.3` (lighter),
`$hair@0` (transparent).

Parameters from the host, 0..1 unless noted: `yaw` `pitch` `roll` `eyeX` `eyeY` `brow` (-1..1; right,
down and clockwise are positive), `blinkL` `blinkR` (L = left on screen), `mouth` `smile` `frown` `wow`.
Added while drawing: `squintL/R` and `openL/R` (`smile` and `wow` for eyes, off while shut), `swing`
(things lagging behind the head), `breath`, `sway`, `twitch`.

`handL`/`handR` say how far each hand (as on screen) is raised, for hiding arms that hang down.

## Hands
Hands are drawn by code (`drawHand` in player.js, `app/src/hand.rs`), in front of all parts, from the
bone directions the host sends. `hands` in a rig says how they look:

| Key | Meaning |
|---|---|
| `face`, `unit` | Middle of the face, and the face width hand positions are measured in |
| `shoulder` | Left shoulder (the right one is mirrored) |
| `palm`, `arm` | Palm length, arm width |
| `sleeve`, `sleeveLine`, `cuff` | Arm colours |
| `skin`, `line`, `w` | Hand colour, outline and its width |
| `nail`, `joint` | Optional: finger nails; robot joints |
| `straight` | Arm goes straight from the shoulder to the hand, without sleeve and elbow |

`gestures.json` has the hands for the keyboard: 20 directions each, as for the left hand on screen.
