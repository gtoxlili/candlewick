# Windows 版

Windows 10 / 11 x64。通知区域里有 Candlewick 图标。主屏幕横向任务栏上还可显示自选小图、一个品种的价格或总资产。除了原生窗口、输入和系统服务，行情模型、图形计算、读数和[工作区](workspace.md)与 macOS 共用。

## 入口

| 操作 | 结果 |
|---|---|
| 单击托盘图标或行情条的文字 | 在所在屏幕的可用区域展开速览 |
| 单击自选小图中的一根 | 打开速览，直接显示那一项。固定总资产时也可以查看指定品种 |
| 右键，或 Win+B 选中托盘图标后回车 | 打开系统菜单 |
| 再次启动 | 唤起同一会话的工作区。预览版有独立的互斥量和窗口类 |

图标使用 `Shell_NotifyIconW` 的版本 4 协议。鼠标选择 `NIN_SELECT` 打开速览，`NIN_KEYSELECT` 和 `WM_CONTEXTMENU` 保留原生菜单。按任务栏所在屏幕的 DPI 查询 `SM_CXSMICON`。图标、菜单和行情条共用[状态图形](design.md#原生尺寸)，由 [resvg](https://github.com/linebender/resvg/blob/v0.51.0/CHANGELOG.md) 按所需尺寸直接栅格化。常态下 C 内的烛线可按所显示的涨跌方向着色。高对比度模式取系统文字色与高亮色。工具提示包含名称、报价及状态，预留 UTF-16 终止符并避免截断代理对。

[原生菜单](../src/platform/windows/menu.rs)每次展开时创建，金额和涨跌按制表位对齐，方向另有图形。持仓子菜单用 `bar::Holdings::slots` 组织账户、资产与合约行。菜单打开期间就地更新价格及状态，行数、分区或语言变化会在下次展开时重建。金额遮蔽在组装这些行以前生效。

## 行情条

[行情条](../src/platform/windows/ticker.rs)是 `Shell_TrayWnd` 下的分层子窗口。与任务栏一起隐藏和显示。以 `TrayNotifyWnd` 左缘为基准，读不到时预留 280 DIP。Windows 11 左对齐并显示小组件时再让出 160 DIP。预览版检测到普通版行情条，会排在它的左边。缺少宿主、竖放任务栏或放不下时保留托盘入口。Explorer 不为行情条预留空间，打开很多应用时，靠右的任务按钮可能被遮住。

[绘制](../src/platform/windows/draw.rs)用 Direct2D 在 32 位位图上完成，背景 alpha 为 1/255，空白处也能点击。DirectWrite 使用等宽数字、灰度抗锯齿和适合界面语言的字体回退。单行 14 DIP，双行 12 DIP、基线间距 16 DIP。任务栏高度低于 38 DIP 时将两行合为一行。内容、DPI、外观、悬停或尺寸变化才重画。

开启[自选小图](design.md#自选小图)后，共用的逻辑坐标按 DPI 取整到设备像素。松开鼠标时按上次已绘制的帧解析位置，把自选 ID 交给主线程。主线程用 `HMONITOR` 和显示器的有效 DPI 放置速览。任务栏在屏幕上方时向下展开。其他窗口的标题栏、材质与置顶见 [Windows 窗口](windows-ui.md)。

## 线程和电源

- [shell 线程](../src/platform/windows/shell.rs)拥有托盘、菜单和行情条。行情条是 Explorer 的子窗口，不能在其消息循环里等待 GPUI。窗口请求投递到主线程。系统菜单开启嵌套消息循环时释放当前借用，重入时借用失败的消息重新入队。
- 每 2 秒检查位置、层级和图标是否还在，允许合并至多 500 毫秒的唤醒。收到 `TaskbarCreated` 就重新挂接。响应显示器、DPI 和外观变化。关闭时解除电源和会话监听，停止定时器，移除图标和子窗口。
- 睡眠、显示器关闭、会话锁定与断开分别记录。全部解除后才恢复行情。桌面报价浮窗可以在效率模式下显示，打开工作区、设置、搜索或速览时恢复正常调度。
- 连接走 WinHTTP 读到的当前用户手动代理。依次取 HTTPS、通用、SOCKS 项。支持通配符和 `<local>` 绕过。SOCKS 使用版本 5，不执行 PAC 脚本。

## 本机数据和安装

普通版使用 `%APPDATA%\com.influo.candlewick`。凭据存于本机 `credentials.json`，属于明文敏感文件，请保护目录权限。预览版使用 `com.influo.candlewick.preview`，跳过凭据加载、同花顺、助手接入、开机注册与更新。指定 `CANDLEWICK_CONFIG_DIR` 时预览版还会进入其 `preview` 子目录。

普通版从安装位置首次启动会打开工作区并尝试注册登录启动。开关对应 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 和 `Explorer\StartupApproved\Run` 中的 Candlewick 项。NSIS 安装包按用户安装，英、简中、日三种语言。正常卸载清理这两项，覆盖升级保留。安装包目前没有 Authenticode 签名，更新程序另行验证更新签名，见[发布流程](release.md)。

## 构建和验证

使用 Rust 1.98 以上 MSVC 工具链、Visual Studio 的 C++ 生成工具与 Windows SDK。在 Windows 上执行以下命令。

```powershell
cargo run --release --locked --features preview
cargo test --locked --workspace
cargo build --locked --release
```

工作流打包时为 MSVC 设置 `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS=-Ctarget-feature=+crt-static`，把 [C 运行库静态链接](https://doc.rust-lang.org/reference/linkage.html#static-and-dynamic-c-runtimes)进程序。检查产物时可用 `dumpbin /dependents candlewick.exe` 确认它无需另装 Visual C++ 运行库。

GPUI Fast 嵌入应用清单。项目的 `build.rs` 添加版本信息和 `icons/icon.ico`。ICO 从同一组 Rust 几何分别采样 16、20、24、32、40、48、64、80、96、128、256 像素，生成方式见[图标](design.md#原生尺寸)。

从 macOS 可检查 Windows 路径。需要 x86_64-pc-windows-msvc 目标与 cargo-xwin。

```sh
XWIN_ACCEPT_LICENSE=1 cargo xwin clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings
```

类型检查不验证渲染。交叉构建 release 还需提供与锁定版 [GPUI Fast 构建脚本](https://github.com/longbridge/gpui-fast/blob/v0.1.25/crates/gpui_renderer_d3d11/build.rs) 同源的 `GPUI_SHADERS_DIR`。应从构建生成的 `rounded_clip_shaders.hlsl` 用 [FXC](https://learn.microsoft.com/en-us/windows/win32/direct3dtools/dx-graphics-tools-fxc-syntax) 编译八组顶点和像素着色器，分别为 `vs_4_1`、`ps_4_1`。原始 HLSL 缺少生成的圆角裁剪逻辑。Windows 原生构建由依赖自行运行编译器。

桌面验收还应检查混合 DPI、Explorer 重启、自动隐藏、小任务栏、溢出区、锁定与唤醒、原生菜单、单击和键盘、D3D11 圆角与局部纹理更新、代理、通知及登录启动。
