<p align="center">
  <img src="icons/128x128@2x.png" width="84" height="84" alt="Candlewick">
</p>

<h1 align="center">Candlewick</h1>

<p align="center">离开行情的这段时间，价格去过哪里？</p>

<p align="center"><a href="README.md">English</a>　·　简体中文　·　<a href="README.ja.md">日本語</a></p>

<p align="center">
  <a href="https://github.com/gtoxlili/candlewick/releases/latest"><strong>下载最新版本</strong></a>　·　macOS 15+ Apple 芯片 / Windows 10・11 x64　·　Rust 与 GPUI 原生构建　·　无需注册
</p>

<p align="center">
  <a href="showcase/desktop-zh.webp">
    <picture>
      <source media="(prefers-reduced-motion: reduce)" srcset="showcase/desktop-zh.webp">
      <img src="showcase/headline-zh.webp" alt="Candlewick 完整桌面演示：菜单栏自选小蜡烛、速览与行情总览工作区">
    </picture>
  </a>
</p>

<p align="center">画面均为真实 GPUI 界面与原生系统栏状态项，采用样本报价与示例持仓，桌面背景与指针为合成演示。点击查看 4K 静图。</p>

菜单栏和任务栏里只挂一个现价，常常漏掉真正重要的波动。专心工作一段再抬头，价格也许已经落回原地，中间那次急跌和拉回却没了踪影。Candlewick 在 macOS 菜单栏和 Windows 任务栏画出一排实时小蜡烛，粗线表示上次看后至今的涨跌，细线留住你离开期间本机收到过的高点和低点。

## 离开，再回来

收起速览的那一刻，当前有效报价就成为起点。下面这组画面里，BTC 现价 84,049.95，距 14:21:30 仅变动 +0.016%，系统栏现价旁的 +1.23% 仍按滚动 24 小时计算。菜单栏第一根小蜡烛的红色下影线带着底端短横，提示你离开期间低点跌出了 ±1% 量程。

点开速览，能看到所见低点较上次查看跌了 1.09%。在下方走势上横拖打开时盘，即可定到 14:30:20 的 83,118，同一时刻 ETH 跌 1.55%、上海黄金涨 0.18%，每行都保留真实接收时间。

<p align="center">
  <img width="392" src="showcase/glance-zh.webp" alt="菜单栏下展开的速览：BTC 距 14:21:30 仅 +0.016%，所见低点为 -1.09%">
  <img width="392" src="showcase/moment-zh.webp" alt="时盘转到 14:30:20，对照同一时刻的 BTC、ETH、黄金与股票价格">
</p>

<p align="center">速览　·　时盘　·　<a href="https://raw.githubusercontent.com/gtoxlili/candlewick/main/showcase/Candlewick-Glance.mp4">观看 37 秒系统栏与速览流程，60fps 无声 MP4</a></p>

## 工作区与品种图

想看得更细，随时打开工作区。行情总览把全部自选放进同一把百分比刻度，加密货币、股票、黄金和基金各有专属形状，下方时间带按每五秒记录最近一小时的本机报价。速览、时盘或总览里留意到的读数都可以直接带进原生品种图，查看 K 线、成交量，以及数据源提供的盘口与逐笔成交。下图是浅色外观下的分钟图，金线从 14:30 的放量柱起算，至 14:43 落在成交量加权均价 83,533.18。

<p align="center">
  <img src="showcase/chart-zh.webp" alt="浅色外观下的 BTC/USDT 分钟图，展示 14:30 低点、至 14:43 的成交量加权均价 83,533.18 与 20 档盘口">
</p>

<p align="center">浅色品种图　·　<a href="https://raw.githubusercontent.com/gtoxlili/candlewick/main/showcase/Candlewick-Workspace.mp4">观看 34 秒工作区流程，60fps 无声 MP4</a></p>

## 市场、持仓与安装

币安、Bybit、OKX 公开行情，DEX Screener 与 GeckoTerminal 链上池，以及东方财富人民币基金和上金所 Au99.99 黄金均开箱即用。美股、港股与 A 股可按需接入长桥 OpenAPI，中国内地的 A 股、指数、板块与场内基金也可接入同花顺官方 CLI。

持仓支持交易所只读 API Key 同步与手动登记，可随时切换 USD、CNY、JPY 估值。Candlewick 不提供下单功能，设置与凭据只留在本机，支持简体中文、English、日本語，浅色与深色外观及红涨绿跌均可自选。

从 [Releases](https://github.com/gtoxlili/candlewick/releases/latest) 下载安装包。macOS 需 Apple 芯片与 macOS 15 及以上系统，打开已签名并公证的 `.dmg` 拖入「应用程序」。Windows 10 / 11 x64 运行 `x64-setup.exe`，安装包暂未接入 Authenticode 签名，首次运行可能弹出 SmartScreen 提示。关闭全部窗口后，行情仍常驻系统栏。

快捷键、价格提醒、交易时钟、[行情来源与账户](docs/guide.zh-CN.md#行情和账户)、[从源码运行隔离预览版](docs/guide.zh-CN.md#从源码运行)及可选的本机 AI 助手接入见[使用指南](docs/guide.zh-CN.md)。架构与实现文档在 [`docs/`](docs/)。

---

[GPL-3.0](LICENSE) · Candlewick 独立开发，与所列数据源无隶属关系。行情与示例持仓仅供参考。
