# SunFire Castle Map Editor

Plan SunFire Castle positions on the 160-cell diamond grid: paint cells, name teams, add labels, move the border lines, and share the result as a link or an image.

**Live site:** https://cloudbed-invi.github.io/castle-map/

Written in Rust and compiled to WebAssembly. There is no JavaScript framework and no server; maps are saved in the browser.

## Using it

- **Paint / Erase:** pick a colour and drag over cells. Painting a cell that already has that colour clears it.
- **Name:** click a cell to write which player takes it, or paste a list in **Players**.
- **Players:** search a name, cell number or coordinates to see the place on the map and copy the coordinates to teleport to.
- **Move:** drag labels and the zigzag border lines. Drag a round handle to lengthen or shorten a line.
- **Look around:** scroll or pinch to zoom; drag with the right mouse button, two fingers, or the Pan tool.
- **Details:** titles, castle battle (SvS or internal), colour names for the map key, labels, border colour.
- **Automatic:** pick who takes each side to fill it, get labels along the edges, and paste a list of players to seat them closest to the castle first. A map moves on to its next battle date by itself.
- **Two maps:** SvS and Internal are saved separately. The date, or the switch on the map, opens the right one.
- **Share:** choose **Public** or **Members only** (everything, with names and coordinates). For SvS, Public holds only the state numbers and which side each one takes; for Internal, it leaves out player names, then download a PNG, copy a link that contains the whole map, make a short link, or upload to ImgBB.

Short links use your TinyURL or Bitly key if you add one in Settings, otherwise the free is.gd service. Keys stay in your browser.

| Keys | Action |
| --- | --- |
| B, E, N, V, H | Paint, Erase, Name, Move, Pan |
| Ctrl+Z, Ctrl+Y | Undo, redo |
| +, -, 0 | Zoom in, zoom out, fit |
| Delete | Remove the selected label |

## Game data

- **Battles** are every second Saturday, alternating SvS and internal. The 28-day SvS cycle matches the history on [wosnerds.com](https://wosnerds.com).
- **Coordinates** put the castle centre at 599:599, with each cell one 2x2 city.
- **March times** use IKKEREKI3's formula from the wosnerds layout planner, for a 25% march speed bonus. The with-pet time is an estimate that adds a level 80 Snow Leopard's 30%, assuming the bonuses add together.

## Development

Needs [Rust](https://rustup.rs), the WebAssembly target and [Trunk](https://trunkrs.dev):

```
rustup target add wasm32-unknown-unknown
cargo install --locked trunk
```

| Command | What it does |
| --- | --- |
| `trunk serve` | Run at http://localhost:8080/castle-map/ |
| `cargo test --lib` | Unit tests |
| `cargo clippy --target wasm32-unknown-unknown` | Lint |
| `trunk build --release` | Optimised build in `dist/` |
| `./scripts/deploy.ps1` | Test, build and publish to `gh-pages` |

`tests/ui.js` checks the running page. Paste it into the browser console on the dev server; it replaces the map saved there and returns the failures and a pass count.

### Layout

| File | Contents |
| --- | --- |
| `src/grid.rs` | Cell numbering, geometry, hit testing |
| `src/borders.rs` | Border line editing |
| `src/state.rs` | The map, its JSON format and share links |
| `src/schedule.rs` | Castle battle dates |
| `src/history.rs`, `src/view.rs` | Undo/redo; pan and zoom |
| `src/app.rs`, `src/dom.rs` | Page events and drawing |
| `src/export.rs` | PNG export |

Saves and links use the same format as the earlier React version, so old links still open.

## License

MIT
