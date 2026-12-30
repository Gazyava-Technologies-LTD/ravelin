# Ravelin

An interface for [Equalizer APO](https://equalizerapo.com/) on Windows, in the style of Redan and built with GPUI.

- A graph with draggable bands, a fader for each band, and exact values in the side panel
- Separate settings for each device that Equalizer APO is installed on, plus shared ones for all devices
- Extra bands for the left or right channel
- Peak, shelf, pass, band pass, notch and all pass filters
- **Prevent clipping**, which lowers the preamp to match the highest boost
- Presets, including the `.peace` files that Peace has saved, and Equalizer APO `.txt` files such as AutoEq's
- Undo, a tray menu, and Redan's six themes

## How it works with Peace

Ravelin starts with what Peace applies now and changes nothing until you choose **Take over**. That writes `ravelin.txt`, loads it from `config.txt`, and comments out the line that loads Peace. The original stays in `config.before-ravelin.txt`. **Settings → Hand back** undoes it.

Use one of them at a time. If Peace adds itself back, Ravelin says so and offers to take over again.

## Controls

| Action | How |
| --- | --- |
| Add a band | Double-click the graph, or Ctrl N |
| Move a band | Drag its handle. Hold Shift to change only the gain |
| Change the width | Scroll over the graph |
| Turn a band off or on | Right-click its handle, or Space |
| Set a gain to zero | Double-click the handle or fader |
| Change the gain | Up and Down. Hold Shift for 0.1 dB steps |
| Choose a band | Left and Right |
| Remove a band | Delete |
| Turn the EQ off or on | Ctrl B |
| Undo, redo | Ctrl Z, Ctrl Y |
| Save or import a preset | Ctrl S, Ctrl O |

Fields accept values such as `2.5k` and `-3 dB`.

## Limits

- Convolution, GraphicEQ, delays, channel routing, conditions and other commands are kept and applied, but have no controls and are not in the graph. They run after the bands.
- Peace presets that use routing or channels other than left and right are loaded without those parts, with a note.
- The graph is calculated for 48 kHz.

## Build

```
cargo build --release
cargo test
```

For an exe to share, use the release script. It keeps the paths of your computer, and so your user name, out of the file, and writes `dist\Ravelin.exe`:

```
powershell -ExecutionPolicy Bypass -File release.ps1
```

To try it without touching the sound, copy the Equalizer APO `config` folder and set `RAVELIN_CONFIG_DIR` to the copy. With that set, `cargo run --features preview -- --preview` drives the window with real input, checks the files it writes, and saves pictures to `preview`.

AGPL-3.0-only. Icons are from Lucide; see `LUCIDE-LICENSE`.
