# Candlewick 使用指南

[Candlewick](../README.zh-CN.md)　·　[English](guide.md)　·　简体中文　·　[日本語](guide.ja.md)

## 第一次使用

从[最新版本](https://github.com/gtoxlili/candlewick/releases/latest)下载安装包。Apple 芯片的 Mac 需要 macOS 15 或更高版本，把应用拖到「应用程序」。Windows 10 / 11 x64 使用 `x64-setup.exe` 安装包。Windows 安装包尚无 Authenticode 签名，首次运行可能出现 SmartScreen 提示。想体验这份源码里的改动，可以直接[运行隔离预览版](#从源码运行)。

安装后第一次启动会打开行情总览。默认自选有 BTC、ETH、SOL 的 USDT 现货对、上金所 Au99.99 和一只场外基金。持仓初始为空。

关闭全部窗口，行情仍留在系统栏。主键打开速览，右键打开原生菜单。语言和外观默认跟随系统，简体中文、English、日本語以及红涨或绿涨都可单独选择。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/quick-zh-dark.webp">
    <img width="32%" alt="速览中的报价、上次查看以来的走势及自选" src="images/quick-zh-light.webp">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/dial-zh-dark.webp">
    <img width="32%" alt="转动时盘查看各项自选在同一时刻的价格" src="images/dial-zh-light.webp">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/holdings-zh-dark.webp">
    <img width="32%" alt="正资产分布与各项持仓的估值" src="images/holdings-zh-light.webp">
  </picture>
</p>

<p align="center">速览　·　时盘　·　持仓<br>本页的界面特写使用模拟行情和示例持仓。</p>

1. **点一下价格，收起速览。** 这一刻的有效价格成为起点。回来看小图，较粗的一笔是现在走了多远，细线留下本机收到过的高点和低点。即使价格已回到起点，仍能看到这次折返。点任意一根，直接选中对应的自选。常驻价格旁的涨跌幅仍按行情来源的基准计算。
2. **其他自选也在同一刻变动吗？** 在速览的走势上横拖一段，转动时盘。每行对准同一时刻，保留实际接收时间。想逐笔看最近一分钟，向下拉大号价格。想看更早的收盘记录，按 D。
3. **回到手头的工作。** 按 F 把一个报价留在桌面，或沿右侧量尺拖出目标价，确认保存[提醒](alerts.md)。提醒只判断运行时实际收到的有效报价，断线或休眠中可能错过短暂越线。

在速览或工作区按一下 **/** 查看当前画面的操作，按住则松手收回。在「设置 → 键盘与手势」按一个键，可以查它在不同画面里的用途。

## 行情总览

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/market-zh-dark.webp">
    <img alt="行情总览中的七项自选共用百分尺，下方是本机接收记录" src="images/market-zh-light.webp">
  </picture>
</p>

每列共用一把百分尺。币对看滚动 24 小时，证券和黄金看前收，场外基金看上次公布的单位净值。报价没有高低区间时，只画已知的价位。形状用来认标的，位置才是读数。见[怎样读图](design.md)。

- 按 **Y** 拖动等幅线，看同一个涨跌幅对应的各个价格。按住 **H** 或 **L**，让所有高点或低点对齐。按住空格看柱形。
- 下方时间带显示本机每五秒留下的最后一笔，最长一小时。横拖选择区间，**B** 找同时变价的标的最多的五秒，**Z** 选覆盖面最广的一段。基金净值按公布日期读，分时记录留空。
- **⌘K / Ctrl+K** 搜索。回车打开，⌥↵ / Alt+Enter 加入自选。用 ⌘J / Ctrl+J 暂存结果，跨搜索选好最多四项后按 ⌘⇧↵ / Ctrl+Shift+Enter 做[价格对照](workspace.md#搜索和对照)。
- 按 **T** 打开[交易时钟](hours.md)。转动外圈时，各市场时间一起走。交易日程与行情连接状态分开显示。

## 打开一个品种

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/chart-zh-dark.webp">
    <img alt="BTC/USDT 分钟图、从选定成交柱开始计算的累计均价和盘口" src="images/chart-zh-light.webp">
  </picture>
</p>

把指针移入图内，查看对应时段的开高低收。沿价格轴拖出一把相对尺，向图内移动可取到蜡烛的端点。按 **L** 切换对数刻度。点击成交柱设置累计均价起点，按 **V** 改用成交额分配横向空间。按 **X** 核对原始数表。各项操作按来源提供的数据出现。

按住 ⌘ / Ctrl 点另一项自选，新开工作区。多个窗口可以[联动量尺、对照时段和共享画线](workspace.md#品种图)。从持仓明细进图时，原始取价和时间仍在，K 线由图表自己的行情源提供。

## 行情和账户

搜 `BTC/USDT`，可以同时把三家交易所的报价加入自选或价格对照。只想看一家时，输入 `bybit:BTC`。也可以用 `dex:SOL` 找链上池。选中行和预览里都会标明报价来源。

| 内容 | 获取方式 |
|---|---|
| 现货、盘口与成交 | 币安、Bybit 和 OKX 的公开行情可以同时显示。搜索 `BTC/ETH` 时，若只有反向市场，会标出倒数 |
| 美股、港股、A 股 | 在「行情数据」中连接[长桥 OpenAPI](https://open.longbridge.com/)，行情深度和交易时段取决于权限 |
| A 股、指数、板块和场内基金 | 另行安装[同花顺官方 CLI](https://fuyao.aicubes.cn/docs/developer-tools/cli/)，在设置中授权 |
| 人民币场外基金、上金所 Au99.99 | 东方财富公开行情。黄金以元每克计，另可核对上金所公开的历史日报 |
| 链上交易池 | DEX Screener、GeckoTerminal，或自己的 CoinGecko 额度 |

普通版在「设置 → 账户」添加交易所只读 API Key。也可以单独登记持仓。按 **⌘0 / Ctrl+0** 查看资产、账户和合约，在 CNY、USD、JPY 之间临时切换。**R** 逐项核对两次估值之差，**S** 试算价格变化对所选持仓的影响。只有已知部分计入估值。价格影响、成本盈亏和两次读数之差各有[计算口径](holdings.md)。应用不下单。

在「设置 → 菜单栏」（Windows 为「设置 → 任务栏」）的「隐藏小额资产」中，可选择不隐藏，或隐藏不足 1、10、100 美元的资产。默认隐藏不足 1 美元的资产，总额和占比不变。点持仓表底部的小额合计可临时展开。

本机记录和估值回看只在本次运行期间保留。设置、登记持仓、提醒和账户凭据在本机配置目录，`credentials.json` 为明文敏感文件，请保护目录权限。可选的[本机助手接入](agent-access.md)默认关闭。开启后，授权助手可以读取行情与持仓、维护登记记录。隐藏界面金额不改变接口权限。

## 从源码运行

使用 Rust 1.98 或更新的稳定版。Mac 安装 Xcode 命令行工具。Windows 使用 MSVC 工具链、Visual Studio C++ 生成工具与 Windows SDK。

```sh
cargo run --locked --release --features preview
```

预览版使用独立身份和配置，以真实公开行情启动，持仓为空。预览版不读取普通版凭据，不连接账户、同花顺和本机助手，也不注册登录启动或自动更新。普通版用 `cargo run --locked --release`。指定 `CANDLEWICK_CONFIG_DIR` 可以另选配置目录，预览版还会进入它的 `preview` 子目录。同花顺 CLI 的系统登录独立于这个目录。

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

[离屏工作室](studio.md)可以用样本数据运行真实界面、模拟输入、逐帧读回、检查布局和测量绘制时间。更多资料见[工作区](workspace.md)、[图形设计](design.md)、[行情来源](market-data-providers.md)、[macOS](macos-tray.md)、[Windows](windows.md)和[发布](release.md)。

[MITNA-1.0](../LICENSE) · Candlewick 独立开发，与所列数据源无隶属关系。行情及试算仅供参考。
