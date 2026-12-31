<p align="center">
  <img src="icons/128x128@2x.png" width="84" height="84" alt="Candlewick">
</p>

<h1 align="center">Candlewick</h1>

<p align="center">常驻 macOS 菜单栏与 Windows 任务栏的行情、图表与个人持仓应用。</p>

<p align="center"><a href="README.md">English</a>　·　简体中文　·　<a href="README.ja.md">日本語</a></p>

<p align="center">
  <a href="https://github.com/gtoxlili/candlewick/releases/latest"><strong>下载最新版本</strong></a>　·　<a href="https://candlewick.gtio.work/">官网</a>　·　macOS 15+ Apple 芯片 / Windows 10・11 x64　·　Rust 与 GPUI 原生构建
</p>

<p align="center">
  <a href="showcase/desktop-zh.webp">
    <picture>
      <source media="(prefers-reduced-motion: reduce)" srcset="showcase/desktop-zh.webp">
      <img src="showcase/headline-zh.webp" alt="Candlewick 完整桌面演示：菜单栏状态项、玻璃速览与行情总览工作区">
    </picture>
  </a>
</p>

<p align="center">画面均为真实 GPUI 界面与原生系统栏状态项，采用样本报价与示例持仓，桌面背景与指针为合成演示。点击查看 4K 静图。</p>

在系统栏点一下报价，玻璃速览就浮在手头窗口上方。需要看全局时，工作区把加密货币、股票、黄金和基金摆在同一把百分比刻度上，每种资产都有自己的形状，扫一眼就能认出谁在动。

## 系统栏里的随手工具

在走势上横拖拉出时盘，转动表盘就能把所有自选对准同一时刻，同时保留各自的真实接收时间。切到交易时钟，拨动建筑底座的圆环，上海、香港、纽约与上海黄金交易所的交易时段和日照会一起随时间走动。

<p align="center">
  <img width="392" src="showcase/moment-zh.webp" alt="菜单栏下展开的时盘，在同一时刻对照加密货币、黄金与股票价格">
  <img width="392" src="showcase/hours-zh.webp" alt="菜单栏下展开的交易时钟，立体建筑与时区带显示各市场交易时段">
</p>

<p align="center">时盘　·　交易时钟　·　<a href="https://candlewick.gtio.work/showcase/Candlewick-Glance.mp4">观看 37 秒系统栏与速览演示，60fps 无声 MP4</a></p>

## 完整图表与盘口

品种页按行情源提供的数据展开。支持处可看 K 线、成交量、锚定均价、实时盘口与逐笔成交，场外基金则按公布净值查看。支持多周期切换、价格提醒与多窗口并排对照，浅色与深色外观同样清晰。

<p align="center">
  <img src="showcase/chart-zh.webp" alt="浅色外观下的 BTC/USDT 品种图，包含 K 线、成交量、锚定均价与 20 档盘口">
</p>

<p align="center">浅色品种图　·　<a href="https://candlewick.gtio.work/showcase/Candlewick-Workspace.mp4">观看 34 秒工作区演示，60fps 无声 MP4</a></p>

## 只读持仓，留在本地

手头资产和自选行情同处一窗。指针移到 ETH 上，紫色扇区从圆盘里浮起，下方的持仓明细也同步亮起。支持连接币安、Bybit、OKX 只读 API Key 或手动登记股票、ETF、场外基金、黄金与链上仓位，随时切换 USD、CNY、JPY 估值。应用不下单，所有设置与凭据都留在本机。

<p align="center">
  <img src="showcase/holdings-zh.webp" alt="持仓工作区，指针指向 ETH 时紫色扇区浮起，下方明细行同步高亮">
</p>

## 市场范围与安装

币安、Bybit、OKX 公开行情，DEX Screener 与 GeckoTerminal 链上池，以及东方财富人民币基金和上金所 Au99.99 黄金无需注册、开箱即用。美股、港股与 A 股可按需接入长桥 OpenAPI，中国内地的 A 股、指数、板块与场内基金也可接入同花顺官方 CLI。支持简体中文、English、日本語，浅色与深色外观及红涨绿跌均可自选。

从 [Releases](https://github.com/gtoxlili/candlewick/releases/latest) 获取安装包。macOS 需 Apple 芯片与 macOS 15 及以上系统，打开已签名并公证的 `.dmg` 拖入「应用程序」。Windows 10 / 11 x64 运行 `x64-setup.exe`，安装包暂未接入 Authenticode 签名，首次运行可能弹出 SmartScreen 提示。关闭全部窗口后，行情仍常驻系统栏。

快捷键、价格提醒、[行情来源与账户](docs/guide.zh-CN.md#行情和账户)、[从源码运行隔离预览版](docs/guide.zh-CN.md#从源码运行)及可选的本机 AI 助手接入见[使用指南](docs/guide.zh-CN.md)。架构与实现文档在 [`docs/`](docs/)。

---

[MITNA-1.0 (MIT + NO ANTHROPIC)](LICENSE) · Candlewick 独立开发，与所列数据源无隶属关系。行情与示例持仓仅供参考。
