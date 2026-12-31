<p align="center">
  <img src="icons/128x128@2x.png" width="84" height="84" alt="Candlewick">
</p>

<h1 align="center">Candlewick</h1>

<p align="center">Markets, charts, and personal holdings in your menu bar and taskbar.</p>

<p align="center">English　·　<a href="README.zh-CN.md">简体中文</a>　·　<a href="README.ja.md">日本語</a></p>

<p align="center">
  <a href="https://github.com/gtoxlili/candlewick/releases/latest"><strong>Download</strong></a>　·　<a href="https://candlewick.gtio.work/">Website</a>　·　macOS 15+ Apple silicon &amp; Windows 10/11 x64　·　Native Rust &amp; GPUI
</p>

<p align="center">
  <a href="showcase/desktop-en.webp">
    <picture>
      <source media="(prefers-reduced-motion: reduce)" srcset="showcase/desktop-en.webp">
      <img src="showcase/headline-en.webp" alt="Candlewick desktop preview showing the menu bar ticker, glass Quick view, and Markets workspace">
    </picture>
  </a>
</p>

<p align="center">Real GPUI interface and native status bar item, sample quotes and holdings, composited desktop with simulated pointer. Click for 4K still.</p>

Click a live quote in your bar to open a glass panel over your work, or pull up the full workspace to see crypto, equities, gold, and funds on one percentage scale. Each asset keeps its own shape, so you spot what moved at a glance.

## Instruments in your bar

Drag across a recent trace to spin the Time dial and compare your watchlist at the exact same moment, each row keeping its real receipt time. Switch to Market hours and turn the base ring to move Shanghai, Hong Kong, New York, and Shanghai Gold sessions and daylight together across time zones.

<p align="center">
  <img width="392" src="showcase/moment-en.webp" alt="Time dial comparing crypto, gold, and equities at the same moment below the macOS menu bar">
  <img width="392" src="showcase/hours-en.webp" alt="Market hours 3D architectural clock showing exchange sessions and time zones below the macOS menu bar">
</p>

<p align="center">Time dial　·　Market hours　·　<a href="https://candlewick.gtio.work/showcase/Candlewick-Glance.mp4">Watch the 37s bar &amp; popover walkthrough, silent 60 fps MP4 in Chinese UI</a></p>

## Charts and order flow

Depending on what the feed supplies, a symbol opens into candlesticks, volume, anchored VWAP, live order book depth, and trades, while mutual funds show published net asset values. Switch timeframes, set price alerts, or work across multiple windows in light or dark appearance.

<p align="center">
  <img src="showcase/chart-en.webp" alt="Light-mode BTC/USDT candlestick chart with volume, anchored VWAP, and a live 20-level order book">
</p>

<p align="center">Chart in light appearance　·　<a href="https://candlewick.gtio.work/showcase/Candlewick-Workspace.mp4">Watch the 34s workspace walkthrough, silent 60 fps MP4 in Chinese UI</a></p>

## Holdings, read-only and local

View your portfolio beside the markets you watch. Point at a slice like ETH and the wedge lifts out of the ring while its row highlights below. Connect read-only API keys for Binance, Bybit, or OKX, or add stocks, ETFs, funds, gold, and on-chain holdings manually, with totals switchable across USD, CNY, and JPY. Candlewick never places orders, and all settings and credentials stay on your machine.

<p align="center">
  <img src="showcase/holdings-en.webp" alt="Holdings workspace with ETH lifted from the allocation ring and highlighted in the asset table below">
</p>

## Markets and install

Public crypto feeds from Binance, Bybit, and OKX, on-chain pools via DEX Screener and GeckoTerminal, and Eastmoney CNY funds plus Shanghai Au99.99 gold work out of the box with no account required. Connect your own Longbridge OpenAPI key for US, Hong Kong, and mainland China stocks, or the official Tonghuashun CLI for China A-shares, indexes, sectors, and listed funds. Available in English, 简体中文, and 日本語, with light and dark themes and green-up or red-up colors.

Get the signed, notarized Apple silicon `.dmg` for macOS 15+ or `x64-setup.exe` for Windows 10/11 x64 from [Releases](https://github.com/gtoxlili/candlewick/releases/latest). The Windows installer is not yet Authenticode signed, so SmartScreen may prompt on first run. Close all windows and Candlewick stays in your menu bar or taskbar.

See the [User guide](docs/guide.md) for controls, price alerts, [data and accounts](docs/guide.md#data-and-accounts), [running from source](docs/guide.md#running-from-source), and optional local AI agent access. Engineering notes live in [`docs/`](docs/) in Chinese.

---

[MITNA-1.0 (MIT + NO ANTHROPIC)](LICENSE) · Independent of all listed data providers. Quotes and example holdings are for information only.
