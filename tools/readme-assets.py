#!/usr/bin/env python3
import shutil
import sys
from pathlib import Path

from PIL import Image

ANIMATIONS = ("capture", "move", "marks", "guides")
PROMPT_START = "<!-- demo-prompt:start -->\n"
PROMPT_END = "<!-- demo-prompt:end -->"


def assemble_animation(source, output):
    frames, durations = [], []
    for line in (source / "timing.txt").read_text().splitlines():
        name, duration = line.split()
        with Image.open(source / name) as image:
            frames.append(image.convert("RGB"))
        durations.append(int(duration))
    frames[0].save(
        output,
        save_all=True,
        append_images=frames[1:],
        duration=durations,
        loop=0,
        lossless=True,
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


def main(source, repo):
    output = repo / "docs" / "readme"
    output.mkdir(parents=True, exist_ok=True)
    for name in ANIMATIONS:
        assemble_animation(source / name, output / f"{name}.webp")
    shutil.copyfile(source / "output.png", output / "output.png")
    insert_prompt(repo / "README.md", source / "prompt.txt")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
