# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow"]
# ///
"""Refresh the look-test references from a Claude Design canvas export.

Export: Share, Export, PNG, 2x, all artboards (one zip). File names are the
artboard titles. The artboard `<name> tab (look-test reference)` becomes the
tab `<name>`; the one artboard that does not match is the board tab.
Artboards titled `full window …` (view-only pages for the owner) are skipped.

Each export is the whole 1840 x 1180 frame at 2x. The herdr window is cropped
at (60,60), size 2840 x 1880, and scaled to 1420 x 940 (docs/design/look-test.md).

    uv run scripts/look-refresh.py <export.zip>
"""

import io
import re
import sys
import zipfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "docs/design/prototypes/board"
FRAME = (3680, 2360)
CROP = (60, 60, 60 + 2840, 60 + 1880)
SIZE = (1420, 940)
TAB = re.compile(r"^(.+?) tab \(look-test reference\)\.png$")
SKIP = re.compile(r"^full window", re.IGNORECASE)


def tab_of(name: str) -> str | None:
    """Tab name for an artboard file name; None for the board artboard."""
    m = TAB.match(Path(name).name)
    if not m:
        return None
    tab = re.sub(r"[^a-z0-9-]+", "-", m.group(1).lower()).strip("-")
    if not tab or tab == "board":
        sys.exit(f"bad tab name in {name!r}")
    return tab


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    z = zipfile.ZipFile(sys.argv[1])
    pngs = [n for n in z.namelist() if n.lower().endswith(".png") and "__MACOSX" not in n]
    tabs: dict[str, str] = {}
    boards = []
    for n in pngs:
        if SKIP.match(Path(n).name):
            print(f"skipped: {n}")
            continue
        t = tab_of(n)
        if t is None:
            boards.append(n)
        elif t in tabs:
            sys.exit(f"two artboards for tab {t}: {tabs[t]!r}, {n!r}")
        else:
            tabs[t] = n
    if len(boards) != 1:
        sys.exit(f"want exactly one board artboard, got {boards}")
    tabs["board"] = boards[0]
    for t, n in sorted(tabs.items()):
        # Read in memory: nothing from the zip is written under its own name.
        img = Image.open(io.BytesIO(z.read(n))).convert("RGB")
        if img.size != FRAME:
            sys.exit(f"{n!r} is {img.size}, want {FRAME}: export at 2x")
        out = OUT / f"{t}-tab.png"
        img.crop(CROP).resize(SIZE, Image.LANCZOS).save(out, optimize=True)
        print(f"{t}: {n} -> {out.relative_to(ROOT)}")


main()
