# novaos-egui

**NovaOS 的标准图形库**：把 [egui](https://github.com/emilk/egui)（Rust 即时模式 GUI）移植到
[NovaOS](https://github.com/zhangjiashu210303/NovaOS) 内核上，并让真实的桌面应用
（WordCraft 文档引擎、文件管理器等）以原生 PE32+ 的形式在上面运行。

NovaOS 没有 X11/Wayland，也没有 wgpu 驱动，只提供三样东西：

* `nova_window_create` / `nova_window_blit` —— 一块位图窗口面（surface）
* `nova_app_callbacks(draw, key, mouse)` —— 内核合成器回调的绘制与输入
* `kernel/gl.cpp`、`kernel/vk.cpp` —— 内核内的软件 OpenGL 与 Vulkan 1.0 实现

本仓库就是这一层之上的完整图形栈：egui 负责布局、文本整形、三角化，
三个后端负责把 `ClippedPrimitive` 变成像素，最终由 NovaOS 合成器上屏。

## 它能跑什么

| 应用 | 说明 |
| --- | --- |
| `FILEMGR.EXE` | 大型文件管理器：真实文件系统、排序/搜索、列表与磁贴、文本与十六进制预览 |
| `WORDCRAFT.NVP` | WordCraft：用**上游 GitHub 源码**（`storytold/wordcraft` 的 `doc`/`docx`/`layout`）解析并分页真实 `.docx` |
| `GRIDCRAFT / DECKCRAFT / PDFCRAFT / PHOTOCRAFT` | 同一套图形栈上的品牌化构建，验证多应用共存 |

> 关键点：WordCraft 的解析、字体、换行、分页全部来自上游 crate 的原码，
> 本仓库只替换了平台层（eframe/winit/wgpu → NovaOS 后端）。见 `src/realdoc.rs`。

## 三种渲染后端

`EGUI_API=cpu|gl|vk cargo build --release` 选择默认后端（`build.rs` 写进 `OUT_DIR/api.txt`），
同一份源码产出三个二进制：

| 后端 | 路径 | 说明 |
| --- | --- | --- |
| `cpu` | `src/raster.rs` | 自带 CPU 光栅化：扫描线填充、双线性采样、预乘 sRGB 混合、纹理图集 |
| `gl` | `src/gl_render.rs` → `kernel/gl.cpp` | egui 网格直接喂给内核软件 OpenGL（正交投影 + 带纹理三角形） |
| `vk` | `src/vk_render.rs` → `kernel/vk.cpp` | 真正的 Vulkan 1.0 对象模型：device/queue、buffer+memory、pipeline、command buffer、queue submit |

```
egui::Context::run_ui ──► Shapes ──► tessellate ──► Vec<ClippedPrimitive>
                                                          │
                        ┌─────────────────────────────────┼──────────────────────────┐
                        ▼                                 ▼                          ▼
                   raster.rs                          gl_render.rs               vk_render.rs
              （CPU 三角形填充）                  （内核软件 GL）            （内核 Vulkan 1.0）
                        └─────────────────────────────────┴──────────────────────────┘
                                                          ▼
                                            nova_window_blit / present
```

## 真实文档引擎

`src/realdoc.rs` 只做三件事：把 NVP 里的 `doc.docx` 交给 `wordcraft_docx::read`，
用 `wordcraft_layout` 排版分页，把 `Draw::Glyphs/Fill/Line` 转成页、行、矩形。
`src/ui.rs` 的 `engine_view()` 再按磅值换算成屏幕坐标画纸张。

字体通过 `CRAFT_FONTS_DIR` 注入 `craft-fonts` 的字体存储，中文用内置的
Noto Sans CJK 子集（GB2312 一级字，1.8 MB）。

## NVP 应用包

NovaOS 的 `.NVP` 是「一个文件就是一个应用」的容器：64 字节包头 + JSON 清单 +
资源表 + PE32+ 载荷 + CRC32。本仓库的 `nvp/build_nvp.py` 把每个品牌的
`EGUIAPP.exe` 与示例文档打成一个包，内核 `kernel/nvp.cpp` 直接映射执行。

```bash
# 一次编译全部六个应用并打包
bash nvp/build_all.sh
```

## 构建

需要 Rust（`x86_64-pc-windows-msvc` target）、`lld-link`、`llvm-dlltool`。

```bash
rustup target add x86_64-pc-windows-msvc
python3 tools/gen_import_libs.py     # 按链接器的未定义符号生成 Win32 导入库
CRAFT_BRAND=filemgr cargo build --release
```

部署到 NovaOS：

```bash
cp target/x86_64-pc-windows-msvc/release/EGUIAPP.exe <NovaOS>/esp/NOVAOS/FILEMGR.EXE
echo FILEMGR.EXE >> <NovaOS>/esp/NOVAOS/PROGRAMS.LST
```

## 关于体积

很多同学第一反应是「为什么这么大」。先给结论：**没有把没用的函数链接进来**，
Rust 的编译单元 + `lld-link /OPT:REF` 已经做了函数级回收；体积来自三块真实数据：

| 部分 | 大约 | 是否可省 |
| --- | --- | --- |
| egui + epaint + 文本整形（harfrust/skrifa） | 3–4 MB | 这是 GUI 本身 |
| 中文字体子集 `cjk-subset.otf` | 1.8 MB | 可换更小字符集，但会缺字 |
| WordCraft 引擎（doc/docx/layout/fonts/proof） | 12–14 MB | 真实排版与 DOCX 解析，删不得 |

纯 egui 外壳（不含文档引擎）的构建是 **5.1 MB**；带真实引擎的 WordCraft 是 **18.3 MB**。
两者的差值就是引擎的可达代码与数据。

还可以再挤一点：

```toml
# Cargo.toml [profile.release]
opt-level = "z"      # 用 -Oz 而不是 -Os，代码段再小 10–20%
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
```

以及链接器加 `/OPT:ICF`（合并相同函数）。这些已经在默认 profile 里开启。

## 目录

| 文件 | 作用 |
| --- | --- |
| `src/novaos.rs` | 原生 ABI 绑定（窗口、回调、NVP、fs、GL/VK） |
| `src/raster.rs` | CPU 光栅化器 |
| `src/gl_render.rs` / `src/vk_render.rs` | OpenGL / Vulkan 后端 |
| `src/backend.rs` | 平台层：窗口生命周期、输入映射、每帧驱动、静态帧跳过 |
| `src/realdoc.rs` | 上游 WordCraft 引擎接线 |
| `src/filemgr.rs` | 大型文件管理器（真实文件系统访问） |
| `src/ui.rs` | 演示面板与品牌外壳 |
| `src/crt.rs` | mini-CRT：libm、`__chkstk`、TLS、RTTI 占位 |
| `nvp/` | NVP 打包脚本、清单、示例文档 |
| `host-replay/` | Linux 回放器：同一份光栅化代码出 PNG，做像素级比对 |

## 已知限制

* 没有 IME、剪贴板、拖放、多窗口、窗口缩放（surface 尺寸固定）。
* `Primitive::Callback` 未实现。
* 文件管理器的目录树依赖 NovaOS 的扁平命名空间：`C:\lib` 之类的伪目录可用，
  任意深层路径取决于内核的 NTFS 支持。

## 许可证

MIT。第三方组件见 `NOTICE`。egui 与 WordCraft 均为 MIT OR Apache-2.0。
