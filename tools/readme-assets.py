#!/usr/bin/env python3
import shutil
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageEnhance, ImageFilter, ImageFont, ImageOps

DESKTOP_SIZE = (1440, 1040)
SCALE = 2
TITLEBAR_HEIGHT = 56  # 28 points at 2×, like the editor.
RADIUS = 20
TRAFFIC_LIGHTS = ("#FF5F57", "#FEBC2E", "#28C840")
HARNESS_MARGIN = 16
WALLPAPER = "nasa-iss040e081008.jpg"
DASHBOARD = "shadcn-dashboard-light.png"
# The "Growth Rate" card and its shadow, in dashboard pixels. The demo makes
# the card that goes in its place.
MISSING_CARD = (1566, 550, 2510, 950)
DASHBOARD_VIEW = (0, 0, 2560, 1180)
DASHBOARD_WIDTH = 1100
PROMPT_START = "<!-- demo-prompt:start -->\n"
PROMPT_END = "<!-- demo-prompt:end -->"


def fit_width(image, width):
    return image.resize((width, round(image.height * width / image.width)), Image.Resampling.LANCZOS)


def screenshot(path, crop, width):
    with Image.open(path) as source:
        return fit_width(source.convert("RGB").crop(crop), width)


def wallpaper(sources, size):
    with Image.open(sources / WALLPAPER) as source:
        return ImageOps.fit(source.convert("RGB"), size, Image.Resampling.LANCZOS)


def window_mask(size):
    mask = Image.new("L", size)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, size[0] - 1, size[1] - 1), RADIUS, fill=255)
    return mask


def draw_lights(draw, colors):
    for index, color in enumerate(colors):
        left = 19 + 40 * index
        draw.ellipse((left, 16, left + 23, 39), fill=color)


def paint_window(desktop, window, mask, at):
    x, y = at
    shadow = Image.new("L", desktop.size)
    shadow.paste(mask.point(lambda alpha: alpha * 0.65), (x, y + 14))
    desktop.paste("#130D0B", (0, 0, *desktop.size), shadow.filter(ImageFilter.GaussianBlur(27)))
    desktop.paste(window, at, mask)


def desktop_window(desktop, image, at):
    window = Image.new("RGB", (image.width, image.height + TITLEBAR_HEIGHT), image.getpixel((20, 2)))
    window.paste(image, (0, TITLEBAR_HEIGHT))
    draw = ImageDraw.Draw(window)
    draw_lights(draw, TRAFFIC_LIGHTS)
    separator = ImageEnhance.Brightness(window.crop((0, 0, image.width, 1))).enhance(0.88)
    window.paste(separator, (0, TITLEBAR_HEIGHT - 1))
    paint_window(desktop, window, window_mask(window.size), at)
    return (*at, *window.size)


def dashboard_without_a_card(sources):
    with Image.open(sources / DASHBOARD) as source:
        dashboard = source.convert("RGB")
    ImageDraw.Draw(dashboard).rectangle(MISSING_CARD, fill="white")
    return fit_width(dashboard.crop(DASHBOARD_VIEW), DASHBOARD_WIDTH)


def prepare(frames, repo, sources):
    desktop = wallpaper(sources, DESKTOP_SIZE)
    back = screenshot(sources / "shadcn-login.png", (92, 145, 1100, 1160), 460)
    rear_bounds = desktop_window(desktop, back, (900, 46))
    front_bounds = desktop_window(desktop, dashboard_without_a_card(sources), (96, 214))
    (frames / "windows.txt").write_text(
        "".join(" ".join(map(str, bounds)) + "\n" for bounds in (front_bounds, rear_bounds))
    )
    desktop.save(frames / "desktop.png")
    cursors = frames / "cursors"
    cursors.mkdir()
    subprocess.run(["swift", repo / "tools" / "readme-cursors.swift", cursors], check=True)


class Cursors:
    def __init__(self, directory):
        self.cursors = {}
        for line in (directory / "hotspots.txt").read_text().splitlines():
            name, x, y = line.split()
            with Image.open(directory / f"{name}.png") as image:
                self.cursors[name] = (image.convert("RGBA"), (int(x), int(y)))

    def draw(self, canvas, name, at):
        image, (x, y) = self.cursors[name]
        canvas.alpha_composite(image, (round(at[0]) - x, round(at[1]) - y))


class EditorWindow:
    """The editor's glass window, centred on the desktop like a new editor."""

    def __init__(self, desktop, fonts, frame_size, title):
        width, height = frame_size
        self.crop = (HARNESS_MARGIN, HARNESS_MARGIN, width - HARNESS_MARGIN, height - HARNESS_MARGIN)
        size = (width - 2 * HARNESS_MARGIN, height - 2 * HARNESS_MARGIN)
        self.origin = ((desktop.width - size[0]) // 2, (desktop.height - size[1]) // 2)
        self.mask = window_mask(size)
        bounds = (*self.origin, self.origin[0] + size[0], self.origin[1] + size[1])
        self.glass = ImageEnhance.Brightness(
            desktop.filter(ImageFilter.GaussianBlur(40)).crop(bounds)
        ).enhance(0.72).convert("RGBA")
        self.desktop = desktop.copy()
        paint_window(self.desktop, desktop.crop(bounds), self.mask, self.origin)
        self.header = Image.new("RGBA", size)
        draw = ImageDraw.Draw(self.header)
        draw.rounded_rectangle(
            (0, 0, size[0] - 1, size[1] - 1), RADIUS, outline=(255, 255, 255, 50), width=1,
        )
        draw_lights(draw, TRAFFIC_LIGHTS[:1])
        draw.text(
            (size[0] // 2, TITLEBAR_HEIGHT // 2), title,
            font=ImageFont.truetype(fonts / "Inter-Regular.ttf", 24),
            anchor="mm", fill="#E7E6E5",
        )

    def compose(self, frame):
        window = Image.alpha_composite(self.glass, frame.convert("RGBA").crop(self.crop))
        window.alpha_composite(self.header)
        desktop = self.desktop.convert("RGBA")
        desktop.paste(window, self.origin, self.mask)
        return desktop


def assemble_demo(frames, output, sources, fonts):
    """Each timing line is `file milliseconds scene x y cursor`: the pointer in
    the frame's points, or `-` when it is off the window."""
    desktop = Image.open(frames / "desktop.png").convert("RGB")
    title = (frames / "title.txt").read_text()
    cursors = Cursors(frames / "cursors")
    editor = None
    images, durations = [], []
    for line in (frames / "demo" / "timing.txt").read_text().splitlines():
        name, duration, scene, x, y, cursor = line.split()
        with Image.open(frames / "demo" / name) as frame:
            if scene == "capture":
                canvas = frame.convert("RGBA").crop(
                    (HARNESS_MARGIN, HARNESS_MARGIN,
                     frame.width - HARNESS_MARGIN, frame.height - HARNESS_MARGIN)
                )
                origin = (0, 0)
            else:
                if editor is None:
                    editor = EditorWindow(desktop, fonts, frame.size, title)
                canvas = editor.compose(frame)
                origin = editor.origin
        if x != "-":
            at = (
                origin[0] + float(x) * SCALE - HARNESS_MARGIN,
                origin[1] + float(y) * SCALE - HARNESS_MARGIN,
            )
            cursors.draw(canvas, cursor, at)
        images.append(canvas.convert("RGB"))
        durations.append(int(duration))
    images[0].save(
        output,
        save_all=True,
        append_images=images[1:],
        duration=durations,
        loop=0,
        quality=90,
        method=4,
    )


def insert_prompt(readme_path, prompt_path):
    readme = readme_path.read_text()
    before, body = readme.split(PROMPT_START, 1)
    _, after = body.split(PROMPT_END, 1)
    prompt = prompt_path.read_text().rstrip("\n")
    updated = f"{before}{PROMPT_START}```text\n{prompt}\n```\n{PROMPT_END}{after}"
    if updated != readme:
        readme_path.write_text(updated)


def assemble(frames, repo, sources):
    output = repo / "docs" / "readme"
    fonts = repo / "crates" / "app" / "fonts"
    assemble_demo(frames, output / "demo.webp", sources, fonts)
    shutil.copyfile(frames / "output.png", output / "output.png")
    insert_prompt(repo / "README.md", frames / "prompt.txt")


if __name__ == "__main__":
    phase, frames, repo = sys.argv[1:]
    frames, repo = Path(frames), Path(repo)
    sources = repo / "docs" / "readme" / "sources"
    if phase == "prepare":
        prepare(frames, repo, sources)
    elif phase == "assemble":
        assemble(frames, repo, sources)
    else:
        raise SystemExit(f"unknown phase: {phase}")
