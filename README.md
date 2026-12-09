# Scattershot

## WHAT IS IT

Draw on a screenshot. Show your coding agent what to fix. No more “the thing by the other thing.”

## HOW TO GET IT

Mac only for now (Apple silicon and Intel, macOS 14 or newer). It comes prebuilt, so no Rust needed. The repo and the Homebrew tap are private: you need access to both, an SSH key on GitHub, and a GitHub token so Homebrew can download the release.

```sh
export HOMEBREW_GITHUB_API_TOKEN="$(gh auth token)"   # put this in your shell profile
brew tap i/tap git@github.com:i/homebrew-tap.git
brew install --cask i/tap/scattershot
open -a Scattershot
```

That puts **Scattershot.app** in Applications and starts it. It runs in the background with an iris icon in the menu bar, and starts again at every login. The icon's menu can capture, open the settings, switch **Open at Login** off, or quit.

The first time it starts, macOS asks for Screen Recording permission. Turn on **Scattershot** in **System Settings → Privacy & Security → Screen Recording**, then choose **Quit Scattershot** from its menu bar icon and open it again from Applications. You only do this once; upgrades keep the permission.

To update: `brew update && brew upgrade --cask scattershot`. Without `brew update`, Homebrew may not see a new release for up to a day. It quits Scattershot and opens the new version.

Messages and errors go to `~/Library/Logs/Scattershot.log`.

Moving from the old formula? Run `brew services stop scattershot && brew uninstall scattershot` first.

Already have a PNG? Run `scattershot edit shot.png`.

## HOW TO USE IT

Press **⌘⇧2**. The screen freezes. Drag a box around the part you want. Or press **Space**, point at a window, scroll to a smaller bit, and click.

![The capture overlay takes a dashboard window with one card missing. In the editor, ⌘-dragging the Active Accounts card drops a copy in the gap, lined up by pink guides. The copy's title, number and subtitle are retyped, and an arrow with the note “Add this here” points at it.](docs/readme/demo.webp)

The editor opens in **Select**. Grab a button or annotation and move it. For a detected layer, the old spot fills in. Drag a selected corner to resize, hit **Delete** to remove, or double-click text to edit it. Hold **⌘** while you drag to move a copy and leave the original where it was. A copied card brings its text along, so you can retype it.

Drag a box from empty space or from inside an unselected container to select every layer the box touches. Containers you start the drag inside are left out, so dragging inside a card picks what is in it. Hold **Shift** to add to your selection.

An arrow says “this.” A note says why. A box says “here.” A scribble says “grrr.”

Pink lines line things up and make the gaps match. Hold **⌘** to make the guides go away, except while dragging a copy.

## KEYS

| Key | What it does |
| --- | --- |
| `V` | Select and move layers or marks; drag a box to select layers |
| `T` / `A` / `D` | Text / arrow / draw |
| `R` / `F` | Outline / fill; pick box or oval in toolbar |
| `G` | Smart guides on or off |
| `⌘C` / `⌘V` | Copy picked layers / paste layers |
| `⌘`-drag | Drag a copy of a layer or mark; set `copy_drag = "option"` to use `⌥` |
| `⌘↵` | Copy picture and prompt; `⌘C` with nothing picked does same |
| `⌘S` | Save files in `~/Pictures/Scattershot/<timestamp>/` by default |

If you customized `[shortcuts.editor]`, remove any old `layers = ...` entry. It is no longer accepted; use `select` for the combined tool.

## CHANGE THE SETTINGS

Run `scattershot config` to open your settings in `~/Library/Application Support/Scattershot/config.toml`. `scattershot config --path` shows the path, or set `SCATTERSHOT_CONFIG` to use a different file.

To use Scattershot instead of the Mac screenshot tool on **⌘⇧4**:

```toml
[shortcuts]
capture = "cmd+shift+4"
take_over_macos_shortcuts = true
```

The app reloads on edit. Quit it from the menu bar icon and **⌘⇧4** goes back to macOS. Copy keeps the capture in memory unless you set `auto = true`; **⌘S** always saves. Relative save paths start in your home folder.

To drag copies with **⌥** instead of **⌘**, the way most design apps do:

```toml
[shortcuts.editor]
copy_drag = "option"
```

Scattershot plays the Mac screenshot sound when you keep a capture. To turn it off:

```toml
[capture]
sound = false
```

## WHAT THE AGENT GETS

Press **⌘↵** for the before, the after, and the words. Paste into your agent. No files unless you save.

![The actual Copy output: before above after. The copied card and its retyped text are lettered, and the note and arrow are on the after half.](docs/readme/output.png)

<!-- demo-prompt:start -->
```text
UI feedback from Scattershot on the attached before/after screenshot. Coordinates are pixels in the 1100x563 original screenshot, in both halves; marks are drawn on the after half.

Written on the image:
- At (468, 512): Add this here

Make the UI match the after image. Changes, lettered as on the image:
A. Region at (268, 296) 396x159: add a copy at (677, 296).
B. Text "45,678" at (286, 343) 92x37: in copy A, change the text to "94.2%".
C. Text "Engagement exceed targets" at (289, 419) 157x15: in copy A, change the text to "Up 3 points this quarter".
D. Text "Active Accounts" at (287, 319) 94x19: in copy A, change the text to "Retention".

Also marked on the image:
- arrow from (610, 520) to (740, 440)
```
<!-- demo-prompt:end -->

## HACK ON IT

From the repo, run `cargo run -p scattershot -- daemon`.

To regenerate the demo, run `tools/readme-assets.sh` on a Mac with Swift (the Xcode Command Line Tools), Python, and Pillow with WebP support.

To redraw the app icon, run `python3 tools/app-icon.py` on a Mac with Pillow.

To cut a release, see [docs/RELEASING.md](docs/RELEASING.md).

Demo screens: shadcn/ui (MIT). Wallpaper: NASA.
