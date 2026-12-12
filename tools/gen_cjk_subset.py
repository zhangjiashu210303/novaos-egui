#!/usr/bin/env python3
"""Rebuild assets/cjk-subset.otf.

egui's default faces are Latin-only, so the app ships a CJK fallback.  The
subset must cover every character the UI can show: GB2312 level-1 (3755
ideographs, i.e. all common Chinese) plus whatever appears in the sources.

Usage: python3 tools/gen_cjk_subset.py
"""
import glob
import os

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "assets", "cjk-subset.otf")
SRC = "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"


def sc_face_index(path):
    for i in range(10):
        try:
            f = TTFont(path, fontNumber=i, lazy=True)
        except Exception:
            break
        name = f["name"].getDebugName(1) or ""
        if "SC" in name:
            return i, name
    return 0, "?"


def gb2312_level1():
    out = set()
    for hi in range(0xB0, 0xD8):
        for lo in range(0xA1, 0xFF):
            try:
                out.add(bytes([hi, lo]).decode("gb2312"))
            except UnicodeDecodeError:
                pass
    return out


def main():
    idx, name = sc_face_index(SRC)
    print("source face %d: %s" % (idx, name))

    chars = gb2312_level1()
    chars |= set(chr(c) for c in range(0x20, 0x7F))
    for pat in ("src/*.rs", "*.md", "nvp/docs/*.md"):
        for p in glob.glob(os.path.join(ROOT, pat)):
            chars |= set(open(p, encoding="utf-8").read())
    # Punctuation the UI uses but GB2312 level-1 does not cover.
    chars |= set("·—…“”‘’《》、，。；：！？（）【】％＋－×÷≥≤→←↑↓")

    opts = subset.Options()
    opts.font_number = idx
    opts.layout_features = ["*"]
    opts.name_IDs = ["*"]
    opts.notdef_outline = True
    opts.recommended_glyphs = True
    font = subset.load_font(SRC, opts)
    s = subset.Subsetter(options=opts)
    s.populate(text="".join(sorted(chars)))
    s.subset(font)
    subset.save_font(font, OUT, opts)
    print("wrote %s: %d chars, %.0f KB" % (OUT, len(chars), os.path.getsize(OUT) / 1024))


if __name__ == "__main__":
    main()
