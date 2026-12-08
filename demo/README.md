# Demo data

An empty data folder opens OpenDerive's built-in sample library: a *Getting Started* notebook with derivative notes and a graph, a rectangle-perimeter problem worked by hand (with one sign error for the tutor to catch), radial waves in 3D, linear equations, and a *Physics* notebook. Nothing in it is personal.

```sh
OPENDERIVE_DATA_DIR=$(mktemp -d) app/OpenDerive.app/Contents/MacOS/OpenDerive
```
The first edit writes `library.json` into that folder. To stage a richer demo, edit it there and copy the resulting `library.json` into this directory. The media tools copy `demo/` into a temporary folder and launch the app against it.
