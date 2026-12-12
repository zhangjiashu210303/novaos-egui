# NovaOS 文件管理器

基于 egui 的大型文件管理器，用来验证 NovaOS 图形栈在大控件量、滚动列表和
实时文本预览下的表现。

- 浏览真实文件系统（BootFS / RAMFS / NTFS 根目录）
- 按名称、大小、类型排序，按文件名搜索过滤
- 列表和磁贴两种视图
- 文本 / 十六进制文件预览（上限 64 KB）
- F5 刷新、Backspace 返回上级、Enter 打开、F 返回演示面板

访问文件通过 Rust 标准库，最终落到 NovaOS 内核的 Win32 shim
（CreateFileW / FindFirstFileW / ReadFile），没有沙箱旁路。
