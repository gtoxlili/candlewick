# 离屏工作室

macOS 使用 Core Text 和 Metal，Windows 使用 DirectWrite 和 Direct3D 11。窗口使用正式版的 GPUI 组件、字体、着色器与行情模型。测试平台提供私有剪贴板、输入和帧时钟。每个独立测试进程在启动渲染器之前分配临时配置目录，正常退出或展开错误时移除。

GPUI Kit 1.2 的测试接口支持按标识、无障碍名称或角色查询控件。文字通过 [GPUI Fast 的 current_text_system](https://github.com/longbridge/gpui-fast/blob/v0.1.25/crates/gpui_platform/src/gpui_platform.rs) 单独实例化。在 Windows 上，默认无头平台的文字系统不会进行实际排版。离屏窗口复用[同一个 D3D11 渲染器](../src/ui/testing/d3d.rs)，与普通工作区共用设备的行为一致。每窗各建一个设备会让后建窗口的纹理引用第一台设备的资源。

## 先看一帧

```sh
out=$(mktemp -d)
CANDLEWICK_RENDER_DIR="$out" CANDLEWICK_STUDIO=glance CANDLEWICK_DESKTOP=cobalt \
  cargo test --locked --features test-support --test studio
printf '%s\n' "$out"
```

Windows PowerShell 也可以这样运行。开发机需要 Windows SDK 的 FXC 及可用的 D3D11 硬件或软件适配器，见 [Windows 构建](windows.md#构建和验证)。

```powershell
$env:CANDLEWICK_RENDER_DIR = Join-Path $env:TEMP ([guid]::NewGuid().ToString())
$env:CANDLEWICK_STUDIO = "texture,glance,stream"
$env:CANDLEWICK_SCALE = "1.5"
cargo test --locked --features test-support --test studio --test asset_ui
cargo test --locked --features test-support --lib taskbar_frames
Write-Output $env:CANDLEWICK_RENDER_DIR
```

直接查看输出的 PNG。默认按 2× 渲染，`CANDLEWICK_SCALE=1` 适合检查实际大小。想只跑输入与状态断言，可以不设 `CANDLEWICK_RENDER_DIR`。不要把包含个人账户数据的截图放进仓库。

```sh
CANDLEWICK_STUDIO=list cargo test --locked --features test-support --test studio
CANDLEWICK_RENDER_DIR="$out" CANDLEWICK_STUDIO=horizon,exposure,sheet \
  CANDLEWICK_FRAMES=1 CANDLEWICK_DESKTOP=horizon \
  cargo test --locked --features test-support --test studio
```

普通离线场景各自从 Unix 毫秒 `1793947482000` 开始，按需调整模拟行情时间。帧时钟单独前进，屏幕上的本地时刻仍遵循运行环境的时区。不指定场景时会跑完整的离线检查。多个名字用逗号分隔，执行顺序由 `src/ui/testing/studio.rs` 中的 `SCENES` 固定。名字拼错会报错。联网的 `public`、`public-venues`、`settlement` 各自单独运行，离线检查不会顺便访问行情服务。

| 想看什么 | 场景 |
|---|---|
| 从系统栏传入选中项，经过速览、搜索、对照和持仓，再从价格图返回 | `journey` |
| 第一次启动、分批到达的报价、空状态、查找与恢复数据权限 | `arrival`、`debut`、`finder`、`access` |
| 同币对跨交易所搜索、加入自选、置顶、对照与提醒，链上池和同股双来源共存 | `venues` |
| 快看、浮窗、报价脉冲、拉开最近一分钟、历史回看与快速折返 | `glance`、`desktop`、`pulse`、`minute`、`dial`、`rack`、`rewind`、`index` |
| 行情总览、同步对时、两次查看之间、对照与交易时钟 | `breadth`、`level`、`sweep`、`board`、`recap`、`study`、`hours` |
| 品种图、等差与对数坐标、盘口、黄金、加载失败、联动量尺 | `chart`、`axis`、`ink`、`gold`、`faults`、`ruler`、`bookmark` |
| 主图成交柱与累计均价、成交额轴、区间涨跌、逐格复制、报价与成交的时间差 | `volume`、`turnover`、`horizon`、`sheet`、`exposure` |
| 持仓、登记回执、资产变化、价格试算与提醒 | `holdings`、`ledger`、`precision`、`micro`、`receipt`、`register`、`changes`、`trial`、`alerts`、`aim` |
| 设置、遮蔽余额、键盘与快捷键 | `prefs`、`cover`、`deck`、`keys` |
| 满载接收、系统栏读数、反复打开与释放速览 | `resident` |
| 材质、显示偏好、边界值与连续纹理上传 | `material`、`display`、`edge`、`texture`、`stream` |

`cargo test --locked --lib spot_venues_together -- --ignored --nocapture` 单独联网查找 BTC/USDT，并发检查三家现货交易所的目录、K 线、盘口和逐笔成交。固定使用公开标的，无需账户。

`ink` 在两个尺寸不同的图表窗口编辑同一品种，跨窗口撤销和重做，检查草稿与拖动中的位置不会被提前保存。最后核对隔离目录中写出的偏好和画线。

`axis` 用一组跨度超过五个数量级的模拟价格和一组窄幅价格检查主图。每帧反算图上的已知价格，按 0 固定比较价，再从右侧刻度跨进图中取最高价。加 `CANDLEWICK_FRAMES=1` 看切换对数轴、展开百分尺和连续拖拽。

`rack` 从速览自选小图上拉，停在同一时刻，注入同毫秒修订，再确认起点和当时的定格价没有变化。用 3、7、30 项自选，覆盖折返、松手、刷新、整段末端和缺样本。配合 `CANDLEWICK_FRAMES=1` 查看上下拖动时刻度和读数的变化。

`dial` 通过实际输入左右拖选、转动时盘、捏合、滚动、键盘切换品种，核对图表带入的记录和回到速览的固定价。`minute` 另测同一毫秒有两次修订时，在逐次报价、时盘与速览之间往返能否保留具体的那一笔。

`level` 直接操作行情总览上的百分比刻度，核对达线分类、刻度位置、定格时的行情更新和提醒保存。它检查切换前后的零轴和指针命中点是否一致，连续改变窗口高度，检查价格面能否平稳扩展。`register` 从未加入自选的图表核对登记，模拟另一窗口写入，再验证冲突、重新编辑与草稿保留。用 `ledger` 检查整行排版、滚到中间换显示器、再用键盘接手。用 `micro` 核对极小池价的系统栏读数、图表、数据表和复制精度。用 `precision` 检查日元估值、负债、稳定币偏离、极小数量与单项几乎占满整个分布时的显示。用 `aim` 从速览的竖尺按下，跨过模拟行情变化，松手、微调、取消，再在确认前反转报价。测试核对真实写入隔离目录的目标和方向。

## 自己编排一次操作

`play` 可以从标准输入或 `CANDLEWICK_PLAY` 指定的本地 JSON 文件读一个场景。下面这段先在窄速览上拖出时盘，查看最高点，再换成日文浅色、改变显示比例，返回后送来一笔新价。两个时钟分开推进，便于在同一笔报价上细看任意一帧。

```sh
out=$(mktemp -d)
CANDLEWICK_RENDER_DIR="$out" CANDLEWICK_STUDIO=play CANDLEWICK_DESKTOP=cobalt \
  CANDLEWICK_INSPECT=1 GPUI_A11Y_ACTIVE=1 \
  cargo test --locked --features test-support --test studio <<'JSON'
{
  "view": "glance", "size": [414, 562], "language": "zh-CN",
  "steps": [
    {"frame":800}, {"shot":"home"},
    {"drag":{"from":{"id":"quick-timeline","at":[0.23,0.5]},
             "to":{"id":"quick-timeline","at":[0.75,0.5]},
             "frames":18,"ms":16,"name":"sweep"}},
    {"frame":700}, {"expect":{"id":"dial-face","visible":true}},
    {"shot":"watch"}, {"scroll":{"at":"dial-face","pixels":[24,0]}},
    {"pinch":{"at":"dial-face","delta":1}}, {"key":"h"}, {"shot":"peak"},
    {"scale":1.25}, {"appearance":{"dark":false,"language":"ja"}},
    {"frame":18}, {"shot":"day"}, {"key":"g"}, {"clock":1000},
    {"quote":{"index":0,"last":85000.12}},
    {"film":{"name":"reopen","frames":8,"ms":64}}, {"shot":"bye"}
  ]
}
JSON
printf '%s\n' "$out"
```

在 Windows 上，把 JSON 存为 UTF-8 文件，设 `$env:CANDLEWICK_STUDIO = "play"` 与 `$env:CANDLEWICK_PLAY = "C:\temp\scene.json"`，用相同参数启动测试。用完清除这两个变量。

| 设置 | 取值与含义 |
|---|---|
| `view` | `glance`、`desktop`、`market`、`chart`、`holdings`、`alerts`、`comparison`、`hours`、`recap`、`settings`、`search` |
| `fixture` | 默认 `mixed` 用七个标的和持仓样本。`first` 是只含三个币对的精简样本。`waiting` 从空报价开始。`empty` 也清空自选。浮窗和图表需要初始价格，用前两种。 |
| `index`、`size` | 标的序号从 0 开始。宽高、坐标和滚动距离都用逻辑像素。 |
| `language`、`dark`、`red_up`、`cover` | `zh-CN`、`en` 或 `ja`。默认中文深色、上涨用绿、可见金额。 |
| `display` | `{"solid":true,"contrast":true,"reduce_motion":true}`。未指定的偏好为关。 |
| `epoch_ms`、`gap` | 设定初始 Unix 毫秒时间，默认 1793947482000。图表的 `gap` 在历史样本中留出七个空周期。 |

`steps` 的每项只写一个操作。完整字段由 [play.rs](../src/ui/testing/studio/play.rs) 定义。未知字段会报错。

- `frame` 推进 GPUI 模拟时钟并绘制。`clock` 单独推进应用读取的墙钟。两者的单位都是毫秒。`shot` 输出一帧。`film` 逐帧推进并保存，从 `000` 开始。
- `key`、`hold`、`release` 操作按键，`input` 输入文本。`click`、`right`、`hover`、`drag`、`scroll`、`pinch` 通过 GPUI 分发事件。目标可用控件 ID、`{"id":"asset","index":0,"at":[0.5,0.5]}`、`{"label":"持仓"}` 或 `[x,y]`。定位用当前帧，`at` 是控件内的宽高比例。拖动前解析两端，若给出 `name`，每一步按住时保存画面，从 `001` 开始。想看松手后的画面，接一个 `shot` 或 `film`。
- `{"resize":[884,540]}` 改变当前窗口并通知布局监听器。`scale` 模拟移至另一显示器。`appearance` 同时设定语言、明暗。`display` 替换材质与动效偏好。
- `{"quote":{"index":0,"last":84049.95,"reference":83025.45,"range":[82095.56,84536.51]}}` 通过自选与本机记录模型更新报价，当前品种图也会收到事件。可选 `source_ms` 表示报价来源时间，`gap:true` 标出这笔之前的断流。新标的没给 `reference` 时保留未知基准，后续省略时沿用。基金按公布日期读取。这个脚本不会构造成交量、账户同步或外部通知。
- `{"expect":{"id":"capital-assets","visible":true,"selected":true}}` 按实际组件断言。可选 `index`、`label`、`value`、`selected`。检查窗口遮蔽时可以组合按住与松开 V、断言 `brief-total` 的可见性。

### 观察与筛选

用 `CANDLEWICK_SHOT='home,sweep-00*,day'` 只读回匹配的帧。每个名字或末尾带星号的前缀都要匹配。筛选不会跳过交互、帧推进和断言。

`CANDLEWICK_INSPECT=1` 在每张图旁写同名 JSON。记录窗口和位图尺寸、比例、已注册组件路径与矩形、控件状态、Kit 登记的文本、画布实际排版后的字串、字号、裁剪区域和可见性。滚动区边缘的部分可见行也会标记为裁剪。普通字符串不一定在 Kit 的文本表中。按窗口坐标定位后仍要看图。

`GPUI_A11Y_ACTIVE=1` 让 [GPUI Fast 的测试平台](https://github.com/longbridge/gpui-fast/blob/v0.1.25/crates/gpui/src/fast/a11y.rs) 按有辅助技术客户端连接的方式绘制。和 `CANDLEWICK_INSPECT` 一起用时，JSON 还包含本帧的 AccessKit 树。调试构建附带控件来源。使用 `cover,holdings,breadth` 可核对金额遮蔽、币种、占比依据、最多 30 个合成子节点及其顺序。读屏软件实际朗读、焦点导航和系统合成仍需单独体验。

## 一次完整的时间对照检查

`sweep` 把同一采样格的各路接收时间依次错开 660 毫秒，主动留出一次断流，保留一项不动的价格和一项按日公布的净值。按 Z 后，将指针移入第一列并锁定。脚本独立计算每列此刻的样本序号和价格，逐一核对。再移动指针、按住空格、用 [ 和 ] 步进、对齐高点、解锁并返回。四组窗口涵盖极小变动、窄窗口和多来源行情。`breadth` 另测 30 列和拖动选择区间。

用 `index` 可以验证自选小图中一笔短于采样周期的折返能否直接定位到第 28 个标的。用 `prefs` 切换量程并核对三种语言的实际预览。在 `debut` 中，`endpoints` 使用全新配置中的五个品种。它先检查只有两次净值或缺少高低价的分时报价，再让相邻报价分别落在采样格的开始和末尾。看 `receive-2`、`receive-12` 和 `receive-cut` 检查采样格、拖动边界与逐笔时刻。

接着用 `board` 打开逐列读数表，核对排序前后选中的仍是同一标的，复制并检查剪贴板。用 `bookmark` 从其他视图进入图表，检查接收时刻、收盘边界和交易日期如何对应 K 线。同一时刻的收盘价和刚收到的报价可能分属相邻两根 K 线。

`stream` 连续向 3、7、30 列输入单项更新和整批报价。局部更新后的画面必须与全幅重新绘制逐像素相等。`texture` 另测上一帧尚未完成时连续提交纹理、异尺寸窗口交替提交、同一图案换窗口、模拟纹理丢失后的全幅恢复。丢失测试只移除测试图案的上传句柄，不操作系统显卡。

### 跨窗口路径

```sh
CANDLEWICK_RENDER_DIR="$out" GPUI_A11Y_ACTIVE=1 CANDLEWICK_INSPECT=1 \
  CANDLEWICK_STUDIO=journey cargo test --locked --features test-support --test studio
```

`journey` 在 GPUI 测试平台内连接应用的主线程队列、窗口登记和路由。它从系统栏命中的标的 ID 开始，检查速览收起时刻、带入图表的价格、前进后退、浮窗复用和搜索跨查询暂存。最后从持仓进入另一个交易所的现货图，检查缓存价与本机接收时间，返回后核对临时币种、滚动位置及自选未变。它不创建原生状态项，也不接入账户。其他离线场景结束并关闭窗口后才会运行这一项。

## 验证动效与性能

- 设置 `CANDLEWICK_FRAMES=1`，带有连续帧脚本的场景会多保存一组按序号排列的图片。检查手势的起势、中段、反向和松手后的落点。首尾帧一致也可能发生中途跳动。
- `CANDLEWICK_DESKTOP` 提供 `white`、`black`、`cobalt`、`apricot`、`horizon` 五种背景。指定背景会启用透明材质测试，即使测试机本身只支持纯色底板。`black` 直接沿用离屏渲染器的黑底，让 GPUI Kit 的窗口底色参与合成。其余背景会在模拟光场上重画这层底色。`material` 比较速览、工作区和侧栏在黑白底上的像素差，并在 2× 下检查涨跌数字、提示和控件的对比度。降低透明度或增强对比度时，两张图应完全相同。系统模糊效果仍需实机检查。
- `CANDLEWICK_MEASURE=1` 在有计时脚本的场景打印样本量和延迟。比较前后用相同的缩放、窗口、负载和构建模式。记录的是脚本驱动输入与绘制的墙钟时间，屏幕呈现、截图回读和网络等待另计。不要从这些数字推算电池续航。

```sh
CANDLEWICK_STUDIO=glance,breadth,stream,sweep,horizon,exposure,ruler,resident CANDLEWICK_MEASURE=1 \
  cargo test --release --locked --features test-support --test studio
CANDLEWICK_MEASURE=1 cargo test --release --locked --features test-support \
  --lib live_indicator_history -- --nocapture
```

单独运行 `resident` 时，30 项自选每秒接收 10 批模拟报价，每秒读取一次系统栏模型。默认模拟 3 分钟，打开速览 15 次。设 `CANDLEWICK_MEASURE=1` 后加速走过 6 小时行情，每 5 分钟打开速览一次。每次检查逐次报价上限、近一小时采样、最近 12 段回看、动画收敛和窗口对象释放。计时分为生成并写入 10 批报价、一次系统栏模型读取、创建速览到首次推进帧。此处使用内存行情和离屏窗口，未包含网络解码、原生系统栏绘制和桌面合成。

原有的组件与系统栏检查仍可单独运行。`asset_ui` 只做界面测试。`macos_bar` 在两端跑共用组件检查，仅在 macOS 上还会在主线程创建并移除真实状态项，验证关闭菜单时的刷新。Windows 的 `taskbar_frames` 在内存中使用[Direct2D 设备上下文](https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nn-d2d1-id2d1dcrendertarget)和 DirectWrite，导出 60 张实际行情条位图，不创建 Explorer 子窗口。`portable::glyph` 在 Mac 上也可验证 Windows 位图的尺寸、透明度和明暗适配。

```sh
CANDLEWICK_RENDER_DIR="$out" cargo test --locked --features test-support \
  --test macos_bar --test asset_ui
CANDLEWICK_RENDER_DIR="$out" cargo test --locked --lib portable::glyph
```

## 公开行情

下面的命令会联网。品种写在测试里，通过生产协议读取公开数据。不会初始化已安装应用的账户、凭据或本地 API。`public-venues` 在空自选里查找 BTC/USDT，通过键盘逐个加入三家交易所，再检查速览和常驻订阅能否同时收到三路新报价。`settlement` 同时打开两个独立的 BTC/USDT 一秒图，检查两窗是否共享同一订阅，能否在 35 秒内观察到同一周期从未确认变成量额相同，并核对均价是否在高低之间。供应商频控、交易日、地域和连接状况都会影响结果。遇到失败先看各来源的单独结果。

```sh
CANDLEWICK_RENDER_DIR="$out" CANDLEWICK_STUDIO=public \
  cargo test --locked --features test-support --test studio
CANDLEWICK_RENDER_DIR="$out" CANDLEWICK_STUDIO=public-venues \
  cargo test --locked --features test-support --test studio
CANDLEWICK_RENDER_DIR="$out" CANDLEWICK_STUDIO=settlement \
  cargo test --locked --features test-support --test studio
cargo test --locked --lib public_market_protocols -- --ignored --nocapture
```

## 复现使用指南插图

[使用指南](guide.zh-CN.md)的中、英、日文版共用同一批离线数据。默认样本时钟在上海时间 2026 年 11 月 6 日下午，基金净值取前一交易日。使用同一平台、字体、时区和缩放比较渲染结果。跨平台时核对布局与刻度，各自的字体栅格化会有差别。

```sh
out=$(mktemp -d)
CANDLEWICK_RENDER_DIR="$out" CANDLEWICK_STUDIO=holdings,volume,glance,dial,breadth \
  CANDLEWICK_SHOT='quick-*,dial-wide-*,pocket-*,breadth-seven-*,volume-watch-spot-*' \
  CANDLEWICK_INSPECT=1 GPUI_A11Y_ACTIVE=1 CANDLEWICK_SCALE=1.25 CANDLEWICK_DESKTOP=horizon \
  cargo test --locked --features test-support --test studio
```

`docs/images` 中的 quick、dial、holdings、market、chart 分别对应以上五个前缀。取带语言和外观后缀的 PNG，使用 `cwebp -z 8 -exact input.png -o output.webp` 无损编码。

## README 的桌面演示

[展示素材](../showcase/)使用独立的模拟行情与持仓。中、英、日三种语言各有一套 WebP，文件名末尾分别是 `zh`、`en`、`ja`。

| 文件前缀 | 画面 |
|---|---|
| `desktop`、`headline` | 4K 桌面全景和循环演示。左侧为多市场行情，右侧依次演示速览、持仓和交易时钟 |
| `glance`、`moment`、`hours` | 菜单栏下的速览、时盘和交易时钟 |
| `chart`、`holdings` | 浅色品种图与深色持仓工作区 |

两部无声 MP4 使用中文界面，以每秒 60 帧演示系统栏与工作区。

应用窗口取自 macOS 版 GPUI 离屏渲染，行情状态项由应用的 AppKit 绘制路径输出。鼠标按下、移动和松开送入测试窗口，再逐帧读回。桌面壁纸、系统菜单栏环境、窗口边缘与指针在画面合成时添加。上述测试命令只输出组件画面。

检查同一时刻的不同视图时，核对菜单栏报价、速览总额与工作区的分项估值。切换观测基准时，常驻价格旁的百分比仍使用市场口径。时盘定格后，系统栏继续接收模拟报价。

## 添加自己的观察点

1. 在 `src/ui/testing/studio/` 给 `Studio` 添加一个方法。用 `populate` 放入场景数据，或在构造 `ChartModel` 前应用指定的行情事件。用 `open`、`surface` 或 `instrument` 指定窗口尺寸与路由。
2. 在 `SCENES` 注册名字。先 `frame`，再通过 `find` 查到真实控件的边界。鼠标位置尽量由控件几何推导。给交互入口加稳定的 `.id(...).test_support()`。多窗口下缓存的子树未必在每一帧注册后代，必要时先对目标窗口调用 `render_frame`。
3. 用 `press`、`key_down`、`key_up`、`pointer_down`、`pointer_move`、`pointer_up` 操作它。用 `frame` 推进指定毫秒，断言数据、焦点、几何或剩余帧请求。用 `shoot` 读回当前帧，`matrix` 检查三种语言与两种外观，最后 `close`。
4. 涉及本地时区、系统字体和网络实况的画面可能在不同环境下变化。金融断言应比较原始值、时间和状态。需要验证并行绘制或数值投影时，在 `src/prism` 加纯绘制测试，可精确比较每个像素。
