# Windows 上的窗口

工作区和设置窗口与 macOS 上是同一份 GPUI 视图（`src/ui/`），窗口参数在 `src/window.rs`：工作区 1200×760（最小 880×560），可以开多个，第二个起比前一个错开 28px；设置 760×600（最小 680×480），只有一个，再次打开是把它提到前面。结构与路由见 [workspace.md](workspace.md)。

- 标题栏：窗口自己画（GPUI Kit 的 `TitleBar`，34px 高），左边是内容，右边是最小化、最大化 / 还原和关闭。这块区域交给系统当标题栏：拖动、贴靠、双击最大化、右键系统菜单都由 Windows 处理；三个按钮用系统的非客户区命中测试，和资源管理器窗口上的按钮行为一致，Windows 11 上最大化按钮悬停会弹出贴靠布局。工作区的标题栏左侧从 12px 起（macOS 让出红绿灯，从 80px 起，`platform::window::TITLE_BAR_LEADING`）。
- 材质：工作区和设置窗口背板是 Mica（`WindowBackgroundAppearance::MicaBackdrop`），独立浮动搜索面板是 Acrylic（`WindowBackgroundAppearance::Blurred`）。GPUI 只在 Windows 11 22H2 及以后设置系统材质。
- 字体：Segoe UI Variable Text，系统没有这个字体时用 Segoe UI；正文 14px（macOS 上是 13px）。
- 按键：⌘ 换成 Ctrl（`primary!`），显示或隐藏边栏是 Ctrl+B（macOS 是 ⌃⌘S）。
- 通知：价格提醒走 Windows 的 toast 通知，应用在启动时设好身份，未打包运行也能发（见 [alerts.md](alerts.md)）。
- 最后一个窗口关掉后应用只剩任务栏：托盘、任务栏行情条和菜单照常，进程进入效率模式（EcoQoS）；再打开窗口时退出。

配色两个平台共用一套，见 [design.md](design.md)。
