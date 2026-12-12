#!/usr/bin/env bash
# 从 GitHub 上游源码构建全部五个 craft 应用，并打包为可在 NovaOS 上直接运行的 NVP。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ESP="${ESP:-/workspace/NovaOS/esp/NOVAOS}"
cd "$ROOT"

# 上游 crate 来自 /workspace/craft/wordcraft（storytold/wordcraft，commit 286aa14）。
# 这里只替换平台层：用 NovaOS 的 egui 后端取代 eframe/winit/wgpu。
# 解析、字体、排版、分页均为上游原码参与编译。
echo "== 上游源码检查 =="
for crate in doc docx layout fonts; do
    test -f "/workspace/craft/wordcraft/crates/$crate/src/lib.rs" || {
        echo "缺少上游源码: $crate" >&2; exit 1; }
    echo "  wordcraft-$crate: OK"
done

APPS=(filemgr wordcraft gridcraft deckcraft pdfcraft photocraft)
NAMES=(FILEMGR WORDCRAFT GRIDCRAFT DECKCRAFT PDFCRAFT PHOTOCRAFT)

for i in "${!APPS[@]}"; do
    app="${APPS[$i]}"
    name="${NAMES[$i]}"
    echo "== 编译 $name (CRAFT_BRAND=$app) =="
    CRAFT_BRAND="$app" CRAFT_FONTS_DIR=/workspace/craft-fonts cargo build --release
    cp -f target/x86_64-pc-windows-msvc/release/EGUIAPP.exe "$ESP/$name.EXE"
done

echo "== 打包 NVP =="
python3 nvp/build_nvp.py --esp "$ESP" --apps "$(IFS=,; echo "${APPS[*]}")"

echo "== NVP 校验 =="
for name in "${NAMES[@]}"; do
    python3 /workspace/NovaOS/tools/nvp.py verify "$ESP/$name.NVP"
done
echo "== 全部完成 =="
