# 架构

## 1. 分层

```
应用（WordCraft / 文件管理器 / 第三方 NVP）
        │  egui 0.38 API
        ▼
novaos-egui  ── ui.rs / filemgr.rs / realdoc.rs
        │  egui::Context::run_ui → FullOutput
        ▼
backend.rs（窗口、输入、每帧驱动、静态帧跳过）
        │  ClippedPrimitive { mesh, clip_rect }
        ├──────────────┬──────────────┐
        ▼              ▼              ▼
   raster.rs      gl_render.rs   vk_render.rs
   CPU 光栅化      内核软件 GL     内核 Vulkan 1.0
        └──────────────┴──────────────┘
                       ▼
        nova_window_blit / nova_window_present
                       ▼
                NovaOS 窗口合成器
```

平台层只依赖 `src/novaos.rs` 里的 extern "C" 声明；内核通过 PE 导入表按**函数名**
解析这些符号，因此导入库里写哪个 DLL 名都不影响加载。

## 2. 三个后端

### CPU（`raster.rs`）

按三角形分三档：

1. 纯色不透明三角形 → 整数扫描线，只求每行交段；
2. 纯色 + 单通道 alpha 图集（文字）→ 定点双线性采样，只采一个通道；
3. 通用路径 → 重心坐标插值 uv/颜色。

混合方程与 egui 的 wgpu 后端一致：`dst = src + dst * (1 - src.a)`，sRGB，预乘 alpha。

### OpenGL（`gl_render.rs`）

`glOrtho(0, w, h, 0, -1, 1)` 建立像素坐标，每个 `Mesh` 一次
`glBegin(GL_TRIANGLES)`，纹理用 `glTexImage2D` 上传到内核 GL 的纹理会话。
内核侧把三角形交给 `gl.cpp` 的 tile 脏区光栅器，只重画变化的 32×32 tile。

### Vulkan（`vk_render.rs`）

走完整对象模型：instance → physical device → device → queue → swapchain 等价物
（内核 surface）→ buffer + device memory（`NovaGpuAlloc`，独立 24 MB GPU arena）→
image 上传 → graphics pipeline → command buffer → `vkQueueSubmit`。
顶点 20 字节（pos.xy + uv.xy + RGBA8），MVP 用 64 字节 push constant。

## 3. 与内核的契约

| 方向 | 接口 |
| --- | --- |
| 窗口 | `nova_window_create/close/present/blit`，尺寸查询 |
| 输入 | `nova_app_callbacks(draw, key, mouse)` |
| 时间 | `nova_ticks()`（100 ms 粒度） |
| 文件 | `nova_fs_write/size`；文件管理器另走 std → `CreateFileW/FindFirstFileW` |
| 包 | `nova_nvp_manifest/resource/self` |

输入映射的坑：内核只在按下/拖动时回调鼠标，不回调松开。后端在按下后 4 个 tick
内没收到新事件就补一个 `PointerButton{pressed:false}`，让 `clicked()` 生效。

## 4. 真实文档引擎接线

`realdoc.rs`：

```rust
let doc = wordcraft_docx::read(&bytes)?;           // 上游 DOCX 读取
let laid = wordcraft_layout::layout(&doc, &opts); // 上游排版/分页
let page = wordcraft_layout::page_display(...);   // 上游页面显示模型
```

把 `Draw::Glyphs/Fill/Line` 归一化成 `pages → runs → rules`，`ui.rs` 按磅值 × scale
换算，基线再上移 0.80 em。这样中文换行、表格列宽、分页位置都由上游决定。

## 5. 体积构成

| 段 | 大小 |
| --- | --- |
| `.text` | ~9.0 MB |
| `.rdata` | ~9.5 MB（字体 1.8 MB + 引擎常量表 + egui 字体） |
| `.pdata` / `.reloc` | ~0.16 MB |

`/OPT:REF` 已开启，函数级死代码会被回收；剩余体积都是可达代码。
