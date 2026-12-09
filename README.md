# Scattershot

## WHAT IS IT

Draw on a screenshot. Show your coding agent what to fix. No more “the thing by the other thing.”

## HOW TO GET IT

Mac only for now (Apple silicon and Intel). It comes prebuilt, so no Rust needed. The repo and the Homebrew tap are private: you need access to both, an SSH key on GitHub, and a GitHub token so Homebrew can download the release.

```sh
export HOMEBREW_GITHUB_API_TOKEN="$(gh auth token)"   # put this in your shell profile
brew tap i/tap git@github.com:i/homebrew-tap.git
brew install i/tap/scattershot
brew services start scattershot   # runs the daemon now and at every login
```

The first time you press **⌘⇧2**, macOS asks for Screen Recording permission for `scattershot`. Grant it in **System Settings → Privacy & Security → Screen Recording**, then run `brew services restart scattershot`.

To update:

```sh
brew upgrade scattershot
brew services restart scattershot
```

Want the newest `main` instead of a release? `brew install --HEAD i/tap/scattershot` builds it from source (that one does pull in Rust).

Don't want it at login? Run `scattershot daemon` in a terminal instead. Give the terminal Screen Recording permission.

Already have a PNG? Run `scattershot edit shot.png`.

## HOW TO USE IT

Press **⌘⇧2**. The screen freezes. Drag a box around the part you want. Or press **Space**, point at a window, scroll to a smaller bit, and click.

![Two windows on a desktop. The capture overlay highlights the dashboard, narrows to Quick Create, then draws a crop box with a size readout.](docs/readme/capture.webp)

Grab a button and move it. The old spot fills in. Drag a corner to resize, hit **Delete** to remove a layer, or press **Return** to retype text.

![The dashboard’s Quick Create button moves down the sidebar. Its old spot fills in.](docs/readme/move.webp)

An arrow says “this.” A note says why. A box says “here.” A scribble says “grrr.”

![On a login page, an arrow and a “Too faint” note point to the password-reset link. A box surrounds the social sign-in buttons, and a scribble underlines Sign up.](docs/readme/marks.webp)

Pink lines line things up and make the gaps match. Hold **⌘** to make the guides go away.

![The middle social sign-in button snaps back into the row. Pink guides show the alignment and the matching gaps.](docs/readme/guides.webp)

## KEYS

| Key | What it does |
| --- | --- |
| `L` / `V` | Grab layer / pick mark |
| `T` / `A` / `D` | Text / arrow / draw |
| `R` / `F` | Outline / fill; pick box or oval in toolbar |
| `G` | Smart guides on or off |
| `⌘C` / `⌘V` | Copy picked layers / paste layers |
| `⌘↵` | Copy picture and prompt; `⌘C` with nothing picked does same |
| `⌘S` | Save files in `~/Pictures/Scattershot/<timestamp>/` by default |

## CHANGE THE SETTINGS

Make `~/.scattershot/config.toml` to use Scattershot instead of the Mac screenshot tool on **⌘⇧4**:

```toml
[shortcuts]
capture = "cmd+shift+4"
take_over_macos_shortcuts = true

[shortcuts.editor]
arrow = "b"

[save]
auto = false
directory = "~/Pictures/Scattershot"
```

Use a list for more than one capture shortcut. The daemon reloads the file while it runs; new editors get the new keys and save settings. Stop the daemon and **⌘⇧4** goes back to macOS.

Copy keeps the capture in memory by default. Set `auto = true` to also write the PNG and prompt when you copy. **⌘S** always saves. Relative save directories start in `~/.scattershot/`, not wherever you launched the app. Use `--out` to pick a different folder for one run.

## WHAT THE AGENT GETS

Press **⌘↵** for the before, the after, and the words. Paste into your agent. No files unless you save.

![The actual Copy output: before above after, with a lettered change on the moved button.](docs/readme/output.png)

<!-- demo-prompt:start -->
```text
UI feedback from Scattershot on the attached before/after screenshot. Coordinates are pixels in the 780x509 original screenshot, in both halves; marks are drawn on the after half.

Make the UI match the after image. Changes, lettered as on the image:
A. Region at (13, 54) 184x28: move 2px right and 384px down.
```
<!-- demo-prompt:end -->

## HACK ON IT

From the repo, run `cargo run -p scattershot -- daemon`.

To regenerate the demos, run `tools/readme-assets.sh` on a Mac with Python and Pillow with WebP support.

To cut a release (universal binary, GitHub release, tap formula), run `tools/release.sh <version>`.

Demo screens: shadcn/ui (MIT). Wallpaper: NASA.
