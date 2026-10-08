#!/usr/bin/env python3
"""Render classic_capture cell JSON files as faithful terminal PNGs."""
import argparse
import json
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont


def render(source: Path, font_path: Path):
    display = json.loads(source.read_text())
    font = ImageFont.truetype(str(font_path), 20)
    cell_width, cell_height = 12, 26
    bitmap = Image.new("RGB", (display["width"] * cell_width, display["height"] * cell_height), "black")
    draw = ImageDraw.Draw(bitmap)
    colors = {"Green": "#00d45a", "White": "#eeeeee", "Black": "#000000", "Reset": "#000000"}
    for y, row in enumerate(display["cells"]):
        for x, cell in enumerate(row):
            draw.text((x * cell_width, y * cell_height), cell["text"], font=font, fill=colors.get(cell["fg"], "#00d45a"))
            if cell["underline"]:
                draw.line((x * cell_width, (y + 1) * cell_height - 2, (x + 1) * cell_width - 1, (y + 1) * cell_height - 2), fill=colors.get(cell["fg"], "#eeeeee"))
    bitmap.save(source.with_suffix(".png"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--font", type=Path, default=Path("/usr/share/fonts/fonts-go/Go-Mono.ttf"))
    args = parser.parse_args()
    for source in sorted(args.directory.glob("*.json")):
        render(source, args.font)


if __name__ == "__main__":
    main()
