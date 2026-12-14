<p align="center">
  <img src="crates/app/assets/icon.png" alt="Scattershot app icon: a seven-blade iris on a graphite tile" width="128">
</p>

<h1 align="center">Scattershot</h1>

<p align="center">Recompose your screenshots. Move stuff, edit text. Mark it up with labels and arrows. Then copy the before and after, with a list of every change.</p>

![A box dragged around a dashboard window with one card missing captures it. In the editor, ⌘-dragging the Active Accounts card drops a copy in the gap, lined up by pink guides. The copy's title, number and subtitle are retyped, and an arrow with the note "Add this here" points at it.](docs/readme/demo.webp)

## Installation

### macOS

Needs macOS 14 or newer. Install with Homebrew:

```sh
brew install --cask i/tap/scattershot
```

To update:

```sh
brew update && brew upgrade --cask scattershot
```

### From source

Install [Rust](https://rustup.rs). On macOS, install the Xcode Command Line Tools. On Linux, install a C toolchain, `pkg-config`, Wayland headers and libxkbcommon headers (`build-essential pkg-config libwayland-dev libxkbcommon-dev` on Debian and Ubuntu).

```sh
git clone https://github.com/i/scattershot
cd scattershot
cargo install --locked --path crates/app
```

On macOS this installs the command, not the app bundle. On Linux, capture works on X11, Hyprland, and KDE Plasma. Install `grim` for Hyprland, `spectacle` and `kscreen` for KDE Plasma on Wayland, or libxkbcommon's X11 support for X11 (`libxkbcommon-x11-0` on Debian and Ubuntu). Install Tesseract with English language data to edit text found in screenshots.

## Usage

### Start capture

**macOS:** Start Scattershot with `open -a Scattershot` after installing with Homebrew. It runs in the menu bar and starts again when you log in. To stop that, uncheck **Open at Login** in the menu. If you built from source, run `scattershot daemon` instead and leave that terminal open.

The first time, macOS asks to let Scattershot record the screen (for a source build, grant permission to your terminal instead):

1. Open **System Settings → Privacy & Security → Screen Recording**.
2. Turn on **Scattershot**.
3. Click the Scattershot icon in the menu bar, choose **Quit Scattershot**, and open it again from Applications.

You only do this once. Updates keep the permission.

**Hyprland:** Run `scattershot capture` or bind it in your Hyprland config. With Lua:

```lua
hl.bind("SUPER + SHIFT + 2", hl.dsp.exec_cmd("scattershot capture"))
```

With `hyprland.conf`:

```ini
bind = SUPER SHIFT, 2, exec, scattershot capture
```

Use the full path to `scattershot` if Cargo's bin directory isn't on Hyprland's `PATH`.

**KDE Plasma (Wayland):** Run `scattershot capture` or bind it to a custom shortcut in **System Settings → Keyboard → Shortcuts**. Drag to crop, or press **Space** and click to capture a display. Click-to-capture a window isn't available on KDE Wayland. On mixed-scale displays, Spectacle resizes the captures to a shared pixel scale.

**X11:** Run `scattershot daemon` and press **Ctrl+Shift+2**, or bind `scattershot capture` in your desktop's shortcut settings. The daemon uses the capture shortcuts in `scattershot config`.

### Taking a screenshot

1. Press the capture shortcut. The screen freezes.
2. Click the outlined window to capture it, or drag a box around the part you want. To pick a smaller part of a window, press **Space**, scroll, then click.
3. The editor opens. Change the screenshot until it looks the way you want.
4. Press **⌘↵** (**Ctrl+Enter** on Linux) to copy the picture and its list of changes.

Already have a PNG? Run `scattershot edit shot.png`.

### Moving things

Scattershot finds the buttons, cards, and text in the screenshot by itself. Each one is a **layer** you can pick up.

- Drag a layer to move it. The spot it left fills in with the background.
- Drag a corner to resize it. Hold **Shift** to keep its shape.
- Double-click text to change the words.
- Press **Delete** to remove it.
- Hold **⌘** while you drag to drag a copy. A copied card brings its text along, so you can change that text too.

Moving a layer or mark brings it to the front. Clicking only selects it.

### Picking things

- Click a layer to pick it. **Shift**-click to pick more.
- Double-click to pick the thing around it, like the card a button sits in. Double-click again to go one more step out.
- Drag a box over empty space to pick every layer it touches. Start the box inside a card to pick only the things in that card.

### Lining things up

Pink lines show when the thing you drag lines up with something nearby, or when the gaps on both sides match. It snaps into place. Hold **⌘** while you drag to stop the snapping, or press **G** to turn it off.

### Drawing

Draw arrows, text, boxes, ovals, and scribbles to point at things. They go on the after picture.

On macOS, press **E** or click the eyedropper next to the color swatch to sample a color anywhere on screen.

## Keyboard shortcuts

On Linux, use **Ctrl** wherever the table shows **⌘**.

| Key | What it does |
| --- | --- |
| `V` | Pick and move |
| `T` | Text |
| `A` | Arrow |
| `R` | Box or oval outline |
| `F` | Filled box or oval |
| `D` | Draw |
| `E` | Sample a color from the screen (macOS) |
| `1` / `2` / `3` | Small / medium / large brush size |
| `G` | Guides on or off |
| `⌘`-drag | Drag a copy |
| `⌘C` / `⌘V` | Copy / paste picked layers |
| `⌘Z` / `⌘⇧Z` | Undo / redo |
| `⌘↵` | Copy the picture and the list of changes |
| `⌘S` | Save the picture and the list of changes to a folder |
| `⌘W` | Close the editor window without saving |

## Settings

Run `scattershot config`. Your settings file opens in your text editor. Remove the `#` at the start of a line to change that setting. The daemon picks up changes when you save the file.

To use **⌘⇧4** for Scattershot instead of the Mac screenshot tool:

```toml
[shortcuts]
capture = "cmd+shift+4"
take_over_macos_shortcuts = true
```

When Scattershot quits, **⌘⇧4** goes back to the Mac screenshot tool.

To drag copies with **⌥** instead of **⌘**:

```toml
[shortcuts.editor]
copy_drag = "option"
```

**⌘↵** does not write any files. **⌘S** saves a timestamped PNG directly in `~/Pictures/Scattershot`. The PNG's `Description` metadata contains the Markdown prompt. On macOS and Linux, copied PNGs also embed the prompt, and the clipboard offers it as plain text. On macOS, choose **Open Screenshots Folder…** from the menu bar icon to open your save folder in Finder. To save every time you copy:

```toml
[save]
auto = true
```

To turn off the screenshot sound on macOS:

```toml
[capture]
sound = false
```

If capture fails, check the command's terminal output. For the macOS app bundle, look in `~/Library/Logs/Scattershot.log`.

## Development

Run it from the repo with `cargo run --release -p scattershot -- daemon`. The tests build in release mode too, so this reuses their build.

- Remake the demo: `tools/readme-assets.sh`. Needs Swift (Xcode Command Line Tools), Python, and Pillow with WebP support.
- Redraw the app icon: `python3 tools/app-icon.py`. Needs Pillow.
- Make a release: see [docs/RELEASING.md](docs/RELEASING.md).

Demo screens: shadcn/ui (MIT). Wallpaper: NASA.

## License

Scattershot is licensed under either of [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your option. The bundled Inter font uses the [SIL Open Font License](crates/render/fonts/Inter-LICENSE.txt).

Unless you say otherwise, anything you contribute is licensed the same way, with no extra terms.
