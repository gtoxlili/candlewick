# Windows 窗口

[窗口登记](../src/window.rs)和[工作区](workspace.md)与 macOS 共用。屏幕坐标取自目标显示器的工作区，按实际 DPI 换算。打开新工作区默认 1200 × 760，最小 880 × 560。设置窗口默认 760 × 600，最小 680 × 480。小屏优先保证标题栏和可操作边缘在可见范围内。新工作区错开 28 个逻辑像素，空间不足时折返。

- GPUI Kit 的 TitleBar 处理客户区标题栏。左边从 12 个逻辑像素起排，右侧保留最小化、最大化或还原、关闭按钮。系统仍负责窗口拖移、贴靠和鼠标命中行为。
- 在支持材质的 Windows 11 22H2 及以后版本，工作区与设置请求 Mica，搜索、速览和浮窗请求 Acrylic。旧系统、增强对比度或禁用透明度时使用不透明底色。字体首选 Segoe UI Variable Text，回退到 Segoe UI。两种都不可用时再查 Arial 或 Liberation Sans。正文基准 14 个逻辑像素。参见[图形语言](design.md)。
- 点击任务栏行情条或托盘图标打开速览。托盘右键、Win+B 选中后回车或行情条次要点击打开原生菜单。浮窗用 HWND_TOPMOST 与 SWP_NOACTIVATE 留在桌面。回到已最小化的工作区时先还原再激活。
- 快捷键用 Ctrl 作为主修饰键，Ctrl+B 收起边栏。按 / 看当前操作，Ctrl+/ 打开快捷键索引。提醒走系统通知，实际送达取决于应用身份和通知偏好。
- 最后一个交互窗口关闭后，即使还留有报价浮窗，进程也可以回到效率模式。打开工作区、设置或速览时恢复正常调度。

[GPUI Fast 的 D3D11 动态纹理](https://github.com/longbridge/gpui-fast/blob/v0.1.25/crates/gpui_renderer_d3d11/src/fast/dynamic_textures.rs)在设备重建后保留标识和尺寸，内容须重新上传。[设备恢复](../src/ui/prism/device.rs)记录显卡移除和成功呈现之间的状态。恢复期间与每个窗口恢复后的第一次绘制都从完整图像开始。升级依赖时应核对 [D3D11 回调](https://github.com/longbridge/gpui-fast/blob/v0.1.25/crates/gpui_renderer_d3d11/src/fast/mod.rs)仍与实际使用的渲染器同版本。

[离屏工作室](studio.md)测试多窗口纹理和收件时间共读。系统背景、全屏置顶、混合 DPI、真实显卡重建与标题栏交互仍需在 Windows 桌面核验。构建和任务栏实现见 [Windows](windows.md)。
