# Scattershot

## WHAT IS IT

Draw on a screenshot. Show your coding agent what to fix. No more “the thing by the other thing.”

## HOW TO GET IT

Mac only for now. Install Rust, then run this from the repo:

```sh
cargo build --release -p scattershot
target/release/scattershot daemon
```

Mac says no? Give your terminal **Screen Recording** permission in **System Settings → Privacy & Security**. Restart the terminal and run the daemon again.

Got PNG already? `target/release/scattershot edit your.png`

## HOW TO USE IT

Press **⌘⇧2**. The screen freezes. Drag a box around the part you want. Or press **Space**, point at a window, scroll to a smaller bit, and click.

![Frozen desktop: highlight a window, scroll to a smaller region, then drag a crop with a size readout.](docs/readme/capture.webp)

Grab a button and move it. The old spot fills in. Drag a corner to resize, hit **Delete** to remove a layer, or press **Return** to retype text.

![A detected Play mix button is selected and dragged to the right; its old spot blends into the background.](docs/readme/move.webp)

An arrow says “this.” A note says why. A box says “here.” A scribble says “grrr.”

![The editor draws an arrow, types More bass please, outlines a card, and scribbles under another.](docs/readme/marks.webp)

Pink lines line things up and make the gaps match. Hold **⌘** to make the guides go away.

![A card snaps into a row between its neighbours; magenta alignment lines and equal-distance labels appear.](docs/readme/guides.webp)

## KEYS

| Key | Do thing |
| --- | --- |
| `L` / `V` | Grab layer / pick mark |
| `T` / `A` / `D` | Text / arrow / draw |
| `R` / `F` | Outline / fill; pick box or oval in toolbar |
| `G` | Smart guides on or off |
| `⌘C` / `⌘V` | Copy picked layers / paste layers |
| `⌘↵` | Copy picture and prompt; `⌘C` with nothing picked does same |
| `⌘S` | Save files in `.scattershot/<timestamp>/` |

## WHAT THE AGENT GETS

Press **⌘↵** for the before, the after, and the words. Paste into your agent. No files unless you save.

![The actual Copy output: before above after, with a lettered change on the moved button.](docs/readme/output.png)

<!-- demo-prompt:start -->
```text
UI feedback from Scattershot on the attached before/after screenshot. Coordinates are pixels in the 752x418 original screenshot, in both halves; marks are drawn on the after half.

Make the UI match the after image. Changes, lettered as on the image:
A. Region at (224, 118) 112x48: move 264px right and 2px up.
```
<!-- demo-prompt:end -->

Need fresh demos? `tools/readme-assets.sh`. Need Mac, Python, and Pillow with WebP.
