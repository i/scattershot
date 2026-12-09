#!/usr/bin/env python3
import shutil
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageEnhance, ImageFilter, ImageFont, ImageOps

DEMO_TITLES = {
    "capture": None,
    "move": "Scattershot – dashboard",
    "marks": "Scattershot – login",
    "guides": "Scattershot – login",
}
DESKTOP_SIZE = (960, 650)
TITLEBAR_HEIGHT = 56  # 28 points at 2×, like the editor.
RADIUS = 20
TRAFFIC_LIGHTS = ("#FF5F57", "#FEBC2E", "#28C840")
HARNESS_MARGIN = 16
WINDOW_MARGIN = 34
WALLPAPER = "nasa-iss040e081008.jpg"
PROMPT_START = "<!-- demo-prompt:start -->\n"
PROMPT_END = "<!-- demo-prompt:end -->"


def screenshot(path, crop, width):
    with Image.open(path) as source:
        image = source.convert("RGB").crop(crop)
    return image.resize((width, round(image.height * width / image.width)), Image.Resampling.LANCZOS)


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


def prepare(source, sources):
    dashboard = sources / "shadcn-dashboard-light.png"
    login = sources / "shadcn-login-light.png"
    screenshot(dashboard, (0, 0, 1840, 1200), 780).save(source / "dashboard.png")
    screenshot(login, (104, 152, 996, 1120), 720).save(source / "login.png")

    desktop = wallpaper(sources, DESKTOP_SIZE)
    back = screenshot(sources / "shadcn-login.png", (92, 145, 1100, 1160), 401)
    front = screenshot(dashboard, (0, 0, 2560, 1600), 730)
    rear_bounds = desktop_window(desktop, back, (519, 33))
    front_bounds = desktop_window(desktop, front, (68, 120))
    (source / "windows.txt").write_text(
        "".join(" ".join(map(str, bounds)) + "\n" for bounds in (front_bounds, rear_bounds))
    )
    desktop.save(source / "desktop.png")


class EditorChrome:
    def __init__(self, sources, fonts, size, title):
        width, height = size
        self.crop = (HARNESS_MARGIN, HARNESS_MARGIN, width - HARNESS_MARGIN, height - HARNESS_MARGIN)
        window_size = (width - 2 * HARNESS_MARGIN, height - 2 * HARNESS_MARGIN)
        desktop_size = tuple(length + 2 * WINDOW_MARGIN for length in window_size)
        self.origin = (WINDOW_MARGIN, WINDOW_MARGIN)
        self.mask = window_mask(window_size)
        self.desktop = wallpaper(sources, desktop_size)
        self.glass = self.desktop.filter(ImageFilter.GaussianBlur(40)).crop(
            (WINDOW_MARGIN, WINDOW_MARGIN,
             WINDOW_MARGIN + window_size[0], WINDOW_MARGIN + window_size[1])
        )
        self.glass = ImageEnhance.Brightness(self.glass).enhance(0.72).convert("RGBA")
        paint_window(self.desktop, self.desktop.crop(
            (WINDOW_MARGIN, WINDOW_MARGIN,
             WINDOW_MARGIN + window_size[0], WINDOW_MARGIN + window_size[1])
        ), self.mask, self.origin)
        self.header = Image.new("RGBA", window_size)
        draw = ImageDraw.Draw(self.header)
        draw.rounded_rectangle(
            (0, 0, window_size[0] - 1, window_size[1] - 1),
            RADIUS, outline=(255, 255, 255, 50), width=1,
        )
        draw_lights(draw, TRAFFIC_LIGHTS[:1])
        draw.text(
            (window_size[0] // 2, TITLEBAR_HEIGHT // 2), title,
            font=ImageFont.truetype(fonts / "Inter-Regular.ttf", 24),
            anchor="mm", fill="#E7E6E5",
        )

    def compose(self, frame):
        window = Image.alpha_composite(self.glass, frame.convert("RGBA").crop(self.crop))
        window.alpha_composite(self.header)
        desktop = self.desktop.copy()
        desktop.paste(window, self.origin, self.mask)
        return desktop


def assemble_animation(source, output, sources, fonts, title):
    frames, durations = [], []
    chrome = None
    for line in (source / "timing.txt").read_text().splitlines():
        name, duration = line.split()
        with Image.open(source / name) as image:
            if title:
                if chrome is None:
                    chrome = EditorChrome(sources, fonts, image.size, title)
                frames.append(chrome.compose(image))
            else:
                frames.append(image.convert("RGB").crop(
                    (HARNESS_MARGIN, HARNESS_MARGIN,
                     image.width - HARNESS_MARGIN, image.height - HARNESS_MARGIN)
                ))
        durations.append(int(duration))
    frames[0].save(
        output,
        save_all=True,
        append_images=frames[1:],
        duration=durations,
        loop=0,
        quality=92,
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


def assemble(source, repo, sources):
    output = repo / "docs" / "readme"
    fonts = repo / "crates" / "app" / "fonts"
    for name, title in DEMO_TITLES.items():
        assemble_animation(source / name, output / f"{name}.webp", sources, fonts, title)
    shutil.copyfile(source / "output.png", output / "output.png")
    insert_prompt(repo / "README.md", source / "prompt.txt")


if __name__ == "__main__":
    phase, source, repo = sys.argv[1:]
    source, repo = Path(source), Path(repo)
    sources = repo / "docs" / "readme" / "sources"
    if phase == "prepare":
        prepare(source, sources)
    elif phase == "assemble":
        assemble(source, repo, sources)
    else:
        raise SystemExit(f"unknown phase: {phase}")
