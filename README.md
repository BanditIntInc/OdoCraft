# OdoCraft
Open Source 3D modelling Application

<img src="assets/logo.png" alt="The OdoCraft logo" width="200">

OdoCraft is a free program for building, painting, animating and rendering 3D models.
It is written from scratch in Rust. So far it has only been tried on Windows.

> **Early version (0.1.0).** Expect rough edges, and keep backups of scenes you care about.

## Features
- **Modelling:** points, edges and polygons, basic shapes, bevels, extrusions, loops, slices, curves, text, booleans and subdivision surfaces
- **Fusion:** joins bodies with rounded transitions and rebuilds the surface as even quads
- **Deforming and duplicating:** tools with falloffs, mirror, arrays, instances and replicators
- **Shading:** a shader tree with materials, pictures, patterns and gradients
- **Rendering:** a path-traced preview that updates while you work
- **Hair:** fur on surfaces, guide curves and brushes to comb, curl and stretch them
- **Particles:** emitters, forces, flocking, colliders and modifiers, shown as objects through replicators
- **UV maps and painting:** unwrapping, packing, sculpting, texture painting and weight maps
- **Animation:** key frames, links between items, and bones
- **Scripting:** small [Rhai](https://rhai.rs) programs that drive the modeller

## Build and run
1. Install a current stable version of Rust from <https://rustup.rs>.
2. Get the code and start it:

```
git clone https://github.com/BanditIntInc/OdoCraft.git
cd OdoCraft
cargo run --release
```

The first build takes a few minutes. On Windows the finished program is `target/release/odocraft.exe`.

To open a file straight away, add its path: `cargo run --release -- scene.ocraft`

## Getting around

| Action | Input |
| --- | --- |
| Orbit / pan / zoom | Alt + drag / Alt + Shift + drag / Alt + Ctrl + drag (left button) |
| Points / edges / polygons / materials / items | `1` / `2` / `3` / `4` / `5` |
| Next selection mode | `Space` |
| Move / rotate / scale | `W` / `E` / `R` |
| Bevel | `B` |
| Extrude | `Shift+X` |
| Loop slice | `Alt+C` |
| Select loop / ring | `L` / `Alt+L` |
| Subdivision surface on or off | `Tab` |
| Undo / redo | `Ctrl+Z` / `Ctrl+Shift+Z` |

On a Mac, Cmd takes the place of Ctrl and Option is Alt, with the mouse too. Only `Ctrl+H` (swap hidden and shown)
stays as it is, because the system uses Cmd+H to hide the program.

## File formats

| Format | Open | Save or export |
| --- | --- | --- |
| `.ocraft` (OdoCraft's own) | yes | yes |
| `.lxo` | yes | yes, see below |
| `.lxl`, `.lxp` | yes | no |
| `.obj` | yes | yes |
| `.stl` | no | yes |

Files saved as `.lxo` have only been read back by OdoCraft itself. When you save over a file that came from
another program, a copy of it is kept beside the new one.

## Scripting
The Scripting tab runs small programs. This one builds a flight of stairs:

```
clear();
let steps = 10;
for i in 0..steps {
  tool("Cube", #{
    "Position Y": 0.1 + i * 0.2, "Position Z": -0.3 * i,
    "Size X": 1.2, "Size Y": 0.2, "Size Z": 0.3
  });
}
print(`${count_polygons()} polygons`);
```

## What does not work yet
Entries shown in grey are not built yet, among them rigid and soft bodies, fluids, audio, image inks and several palettes.
Particles show up in finished pictures only through a replicator.

## Tests
```
cargo test
```
Tests that need sample scenes look for LXO files in the folder named by the environment variable `ODOCRAFT_SAMPLES`;
without it they have nothing to check.
A test run may use at most 4 GB of memory; beyond that it ends with an error instead of slowing down the computer.

## Contributing
Bug reports and pull requests are welcome. Most source files in `src/` start with a short note on what they do;
`src/app.rs` holds the program's state and commands and is a good place to begin.
Please run `cargo test` before sending a change.

## License
[MIT](LICENSE)
