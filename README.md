<p align="center">
  <img src="icons/128x128@2x.png" width="84" height="84" alt="Candlewick">
</p>

<h1 align="center">Candlewick</h1>

<p align="center">Where prices went while you were working.</p>

<p align="center">English　·　<a href="README.zh-CN.md">简体中文</a>　·　<a href="README.ja.md">日本語</a></p>

<p align="center">
  <a href="https://github.com/gtoxlili/candlewick/releases/latest"><strong>Download latest release</strong></a>　·　macOS 15+ Apple silicon &amp; Windows 10/11 x64　·　Native Rust &amp; GPUI　·　No account required
</p>

<p align="center">
  <a href="showcase/desktop-en.webp">
    <picture>
      <source media="(prefers-reduced-motion: reduce)" srcset="showcase/desktop-en.webp">
      <img src="showcase/headline-en.webp" alt="Candlewick desktop preview showing menu bar mini-candles, Quick view, and the Markets workspace">
    </picture>
  </a>
</p>

<p align="center">Real GPUI interface and native status bar item, sample quotes and holdings, composited desktop with simulated pointer. Click for 4K still.</p>

A single price in your menu bar only tells you where a market ended up. Step away to work, glance back, and a flat number hides a sharp drop and bounce. Candlewick lives in the macOS menu bar and Windows taskbar as a row of live mini-candles. Each body tracks where price stands since you last looked, and each wick keeps the extremes your machine received along the way.

## Between glances

Close Quick view and that instant becomes your baseline. Below, BTC sits at 84,049.95, just +0.016% from 14:21:30, while the +1.23% beside the ticker tracks the rolling 24h move. In the menu bar, a horizontal cap at the tip of the red lower wick flags that price dipped past the ±1% scale while you were away. Open Quick view to read the -1.09% low from your baseline, then drag across the trace into the Time dial to pinpoint 83,118 at 14:30:20 alongside ETH at -1.55% and Shanghai gold at +0.18%, each keeping its actual receipt time.

<p align="center">
  <img width="392" src="showcase/glance-en.webp" alt="Quick view anchored below the menu bar, showing BTC nearly flat since 14:21:30 with a -1.09% observed low">
  <img width="392" src="showcase/moment-en.webp" alt="Time dial turned to 14:30:20 comparing BTC, ETH, SOL, gold, and equities at the same instant">
</p>

<p align="center">Quick view　·　Time dial　·　<a href="https://raw.githubusercontent.com/gtoxlili/candlewick/main/showcase/Candlewick-Glance.mp4">Watch the 37s Glance walkthrough, silent 60 fps MP4 in Chinese UI</a></p>

## Workspace and chart

When a move deserves a closer look, open the workspace. Markets lines up your watchlist on one percentage scale, with a distinct shape for each asset above a 5-second local strip of the past hour. Carry any reading straight into a chart with candlesticks, volume, order book, and live trades as the feed supplies them. Below, an anchored volume-weighted average price starting from the 14:30 sell-off bar reaches 83,533.18 at 14:43.

<p align="center">
  <img src="showcase/chart-en.webp" alt="Light-mode BTC/USDT chart showing the 14:30 dip, anchored VWAP ending at 83,533.18, and the live 20-level order book">
</p>

<p align="center">Chart in light appearance　·　<a href="https://raw.githubusercontent.com/gtoxlili/candlewick/main/showcase/Candlewick-Workspace.mp4">Watch the 34s Workspace walkthrough, silent 60 fps MP4 in Chinese UI</a></p>

## Markets, holdings, and install

Public crypto feeds from Binance, Bybit, and OKX, on-chain pools via DEX Screener and GeckoTerminal, and Eastmoney CNY funds plus Shanghai Au99.99 gold work out of the box. Connect your own Longbridge OpenAPI key for US, Hong Kong, and mainland China stocks, or the official Tonghuashun CLI for China A-shares, indexes, sectors, and listed funds. Add read-only exchange keys or log positions manually to track holdings in USD, CNY, or JPY. Candlewick never places orders, keeps settings and credentials local, and runs in English, 简体中文, and 日本語 in light or dark appearance with green-up or red-up colors.

Download the signed, notarized Apple silicon `.dmg` for macOS 15+ or `x64-setup.exe` for Windows 10/11 x64 from [Releases](https://github.com/gtoxlili/candlewick/releases/latest). The Windows installer is not yet Authenticode signed, so SmartScreen may prompt on first run. Close all windows and Candlewick stays in your menu bar or taskbar.

See the [User guide](docs/guide.md) for controls, price alerts, market hours, [data and accounts](docs/guide.md#data-and-accounts), [running the isolated preview from source](docs/guide.md#running-from-source), and optional local AI agent access. Engineering notes live in [`docs/`](docs/) in Chinese.

---

[GPL-3.0](LICENSE) · Independent of all listed data providers. Quotes and example holdings are for information only.
