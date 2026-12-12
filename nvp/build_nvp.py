#!/usr/bin/env python3
"""Build the five craft NVP packages.

Each package binds the real upstream application metadata (name, version,
licence, homepage — read straight from /workspace/craft/<app>/Cargo.toml) to
the NovaOS PE32+ build of its egui front end, plus an embedded sample
document.  The result is a single .NVP the kernel can launch without
unpacking:

    esp/NOVAOS/WORDCRAFT.NVP
      ├─ manifest    id/name/version/licence/entry/resources
      ├─ doc.md      sample document (resource)
      └─ payload     WORDCRAFT.EXE (PE32+ x86-64)

Usage: python3 nvp/build_nvp.py [--esp DIR] [--apps wordcraft,gridcraft,...]
"""

import argparse
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
CRAFT = "/workspace/craft"
NVP_TOOL = "/workspace/NovaOS/tools/nvp.py"

APPS = {
    "filemgr": dict(name="文件管理器", file="FILEMGR", category="system.file-manager",
                    tagline="真实文件系统 · egui 压力测试", theme="#5AC8A0",
                    surface="文件浏览"),
    "wordcraft": dict(name="WordCraft", file="WORDCRAFT", category="office.word-processor",
                      tagline="文字处理 · 文档排版", theme="#5A9BEB",
                      surface="文档编辑"),
    "gridcraft": dict(name="GridCraft", file="GRIDCRAFT", category="office.spreadsheet",
                      tagline="电子表格 · 公式计算", theme="#46BE82",
                      surface="工作表"),
    "deckcraft": dict(name="DeckCraft", file="DECKCRAFT", category="office.presentation",
                      tagline="演示文稿 · 幻灯片", theme="#F07A1E",
                      surface="幻灯片编辑"),
    "pdfcraft": dict(name="PdfCraft", file="PDFCRAFT", category="office.pdf",
                     tagline="PDF 阅读与编辑", theme="#E15050",
                     surface="页面视图"),
    "photocraft": dict(name="PhotoCraft", file="PHOTOCRAFT", category="graphics.photo",
                       tagline="图像编辑 · 照片处理", theme="#BE6EDC",
                       surface="画布"),
}


def upstream_meta(app):
    """Real metadata from the application's own Cargo.toml."""
    path = os.path.join(CRAFT, app, "Cargo.toml")
    if app == "filemgr":
        path = os.path.join(ROOT, "Cargo.toml")
    text = open(path, encoding="utf-8").read()
    m = re.search(r"\[(?:workspace\.)?package\](.*?)(\n\[|\Z)", text, re.S)
    if not m:
        raise SystemExit("no [workspace.package] in %s" % path)
    block = m.group(1)
    version = re.search(r'^version\s*=\s*"([^"]+)"', block, re.M)
    license_ = re.search(r'^license\s*=\s*"([^"]+)"', block, re.M)
    repo = re.search(r'^repository\s*=\s*"([^"]+)"', block, re.M)
    return dict(version=version.group(1) if version else "0.0.0",
                license=license_.group(1) if license_ else "unknown",
                homepage=repo.group(1) if repo else "https://getartcraft.com/")


def build(app, esp):
    meta = APPS[app]
    up = upstream_meta(app)

    payload = os.path.join(esp, meta["file"] + ".EXE")
    if not os.path.exists(payload):
        raise SystemExit("missing payload %s (build the brand first)" % payload)

    doc_path = os.path.join(HERE, "docs", app + ".md")
    doc = open(doc_path, "rb").read().decode("utf-8")

    docx_path = os.path.join(HERE, "docs", app + ".docx")
    docx = open(docx_path, "rb").read() if os.path.exists(docx_path) else b""

    manifest = {
        "id": "ai.storyteller." + app,
        "name": meta["name"],
        "version": up["version"],
        "vendor": "storytold / ArtCraft",
        "license": up["license"],
        "homepage": up["homepage"],
        "category": meta["category"],
        "tagline": meta["tagline"],
        "theme": meta["theme"],
        "surface": meta["surface"],
        "abi": "NovaOS PE32+ x86-64 · egui 0.38",
        "entry": meta["file"] + ".EXE",
        "resources": [
            {"name": "doc.md", "kind": "document", "bytes": len(doc.encode())},
            {"name": "doc.docx", "kind": "document", "bytes": len(docx)},
        ],
    }

    man_path = os.path.join(HERE, "manifests", app + ".json")
    os.makedirs(os.path.dirname(man_path), exist_ok=True)
    with open(man_path, "w", encoding="utf-8") as fh:
        json.dump(manifest, fh, ensure_ascii=False, separators=(",", ":"))

    out = os.path.join(esp, meta["file"] + ".NVP")
    cmd = [sys.executable, NVP_TOOL, "pack", "-m", man_path, "-p", payload,
           "-r", "doc.md=" + doc_path, "-o", out]
    if docx:
        cmd[cmd.index("-o"):cmd.index("-o")] = ["-r", "doc.docx=" + docx_path]
    subprocess.run(cmd, check=True)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--esp", default="/workspace/NovaOS/esp/NOVAOS")
    ap.add_argument("--apps", default=",".join(APPS))
    args = ap.parse_args()
    for app in args.apps.split(","):
        if app not in APPS:
            raise SystemExit("unknown app %r" % app)
        build(app, args.esp)
    subprocess.run([sys.executable, NVP_TOOL, "list", args.esp], check=True)


if __name__ == "__main__":
    main()
