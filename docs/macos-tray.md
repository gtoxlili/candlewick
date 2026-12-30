# macOS 菜单栏

Candlewick 使用 AppKit 的状态项。点主键展开[速览](workspace.md)，再点收起。右键、Control 点击、键盘和辅助功能的按压保留系统菜单。菜单里仍可查看持仓、自选、来源说明，打开行情总览、提醒、搜索或设置。

普通版从 `/Applications` 或 `~/Applications` 首次运行时打开一次工作区，并向系统申请注册登录启动。以后登录时驻留在菜单栏。预览版每次启动都打开工作区，不注册登录项。

## 状态项

[bar.rs](../src/platform/macos/bar.rs)在主线程创建 `NSStatusItem` 和 `BarTarget`。按钮的 target 为弱引用，`Ui` 在状态项存活期间持有它。退出时从系统状态栏移除。原生菜单项由 muda 创建，事件由 `MenuEvent` 交给应用。

主键按下时取事件所在窗口的屏幕和状态项中心，换成该屏幕左上原点的逻辑坐标。GPUI 在屏幕可用区域内放下速览，边缘留 6 点。屏幕已移除时回退到主屏。速览关闭时，若未暂停，记下当时有效的自选价格，持仓未遮蔽时也记录一次估值。

[常驻文字](../src/platform/macos/ticker.rs)用等宽数字。普通单行使用按钮的 attributedTitle 和模板图。开启[自选小图](design.md#自选小图)时使用随外观重绘的前置图像，按按钮单元格的 imageRectForBounds 和实际图片宽度定位烛线。双行按当前外观绘制图像，字号 9 点，行距 3 点，涨跌色混入文字色。状态图形以 18 点为基准，按状态和墨色缓存。关闭图标或名称后，按钮的工具提示和无障碍标签仍说明对象与状态。开启金额遮蔽时，常驻项和菜单都不列出余额。

## 菜单更新

行情与设置进入共享模型后调用 `bar::request_render`。合并一次刷新请求后在主线程读取[系统栏视图](../src/bar.rs)。没收到新的内容不会周期性重绘。菜单关闭时文字、行情状态、价格和子菜单仍可更新。

原生菜单只在执行次要点击时临时装到 `NSStatusItem.menu` 上。AppKit 打开菜单会进入嵌套的事件循环，这段时间持有菜单和动作的独立引用，放开所有 `RefCell` 借用。关闭后清掉属性。刷新时访问 `Ui::menu`，菜单关闭期间不能从状态项取回它。

有持仓时总额在最前。子菜单按 `bar::Holdings::slots` 排列，用 AppKit 的 section header 分区。主菜单和子菜单布局稳定时只更新变化的行，单次布局内列宽只增不减。行数、分区或语言变化时重新建菜单。涨跌色由 `ticker::trend_color` 按系统外观取值，图标和颜色说明见[原生尺寸](design.md#原生尺寸)。

## 其他窗口

[平台窗口](../src/platform/macos/window.rs)保持系统栏运行时的 Accessory 身份。速览、搜索与独立浮窗无需显示 Dock 图标。浮窗采用 NSFloatingWindowLevel，应用退到后台时仍保留。打开工作区或设置改用 Regular。普通窗口的菜单包含编辑、显示和窗口操作。每次语言切换重装菜单后调用 [GPUI Kit 的窗口菜单注册](https://github.com/longbridge/gpui-kit/releases/tag/v1.2.0)，中文和日文也能按当前菜单名找到系统窗口列表。

随 `NSWorkspace` 的辅助显示偏好更新动态效果、透明度和对比度。正式版没有应用日志输出器。开发配置的 `CANDLEWICK_LOG=trace` 可能包含行情和菜单内容。

## 回归检查

```sh
out=$(mktemp -d)
CANDLEWICK_RENDER_DIR="$out" cargo test --locked --features test-support --test macos_bar
```

主线程测试先做离屏渲染，然后短暂创建真实状态项，全程不打开下拉菜单。用临时配置和样本报价验证 Accessory、名称与图标显隐、单行与双行、价格变化、工具提示和无障碍标签、颜色、总资产、子菜单原位刷新及语言重建。检查输出的 `tray-*.png`。只想观察面板与输入时用[离屏工作室](studio.md)。屏幕边缘、真实菜单栏材料、全屏空间、键盘激活与 VoiceOver 朗读需登录桌面核验。
