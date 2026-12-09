# Demo data

`library.json` is OpenDerive's built-in sample library, staged for the demo recording:
- a *Getting Started* notebook with derivative notes and a graph, a rectangle-perimeter problem, radial waves in 3D and linear equations
- a *Physics* notebook

On *Rectangle perimeter*, only the first two lines of working are written (`2(x+3)+2x=26`, `4x+6=26`). The handwriting reader is set to the built-in offline one, so the recording never needs an AI connection. Nothing in it is personal.

```sh
demo=$(mktemp -d); cp demo/library.json "$demo/"
OPENDERIVE_DATA_DIR=$demo OPENDERIVE_WINDOW_SIZE=1440x900 app/OpenDerive.app/Contents/MacOS/OpenDerive
```

`strokes/` holds the pen strokes the demo writes, made with the app's own handwriting synthesiser (`recognize::write_text`):
- `wrong-NN.json` writes `4x=26+6`, which has the sign error the tutor catches
- `fix-NN.json` writes the corrected `4x=20`

Each file is one stroke, given as `[x, y]` fractions of a 1440×900 window at 100% zoom. The media tools copy `demo/` into a temporary folder, launch the app against it, and replay the strokes with `drag` `path` beats from `.portfolio/storyboard.json`.

An empty data folder opens the same sample library, with all three lines already written. That is what `--screenshot` always uses.
