# Candlewick user guide

[Candlewick](../README.md)　·　English　·　[简体中文](guide.zh-CN.md)　·　[日本語](guide.ja.md)

## Getting started

Get an installer from [Releases](https://github.com/gtoxlili/candlewick/releases/latest). On an Apple silicon Mac running macOS 15 or later, drag Candlewick into Applications. On Windows 10 or 11 x64, use the `x64-setup.exe` installer. The Windows installer has no Authenticode signature yet, so SmartScreen may show a warning. To try this checkout, [run the isolated preview](#running-from-source).

On first launch, the installed app opens Markets. Your watchlist starts with BTC, ETH and SOL against USDT, Shanghai Au99.99 gold and a Chinese mutual fund. Holdings start empty.

Close all windows and the ticker stays in the menu bar or taskbar. Click to open Quick view. Right-click for the system menu. Choose English, 简体中文 or 日本語, light or dark appearance, and the color for rising prices.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/quick-en-dark.webp">
    <img width="32%" alt="Latest BTC price, the path since the previous look and the watchlist" src="images/quick-en-light.webp">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/dial-en-dark.webp">
    <img width="32%" alt="The time dial compares the same instant across symbols" src="images/dial-en-light.webp">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/holdings-en-dark.webp">
    <img width="32%" alt="Positive asset allocation and individual valuations" src="images/holdings-en-light.webp">
  </picture>
</p>

<p align="center">Quick view　·　Time dial　·　Holdings<br>These close-ups use simulated quotes and sample holdings.</p>

1. **Click the price, then dismiss Quick view.** Each eligible quote becomes a reference. When you return, each small candle shows the move since then. The body ends at the latest reading. The wick remembers the extremes received along the way, even if the price has come all the way back. Click a candle to inspect that symbol. The percentage next to the ticker price still uses the market’s own reference period.
2. **Did they move together?** Drag across the trace to open the time dial. Turn it to compare the same moment across symbols. Each row keeps its actual receipt time. Pull down on the large price to inspect the last minute of quotes. Press D for earlier closes.
3. **Keep working.** Press F to keep one quote on the desktop, or drag the vertical scale to a target and confirm a [price alert](alerts.md). Alerts evaluate valid quotes received while the app is running. Sleep, outages or a gap between polls can hide a brief crossing.

Tap **/** in Quick view or in a workspace to see the controls for that screen. Hold it for a peek. In Settings → Controls, press a key to find where it works.

## Markets

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/market-en-dark.webp">
    <img alt="Seven instruments on a common percentage scale, above locally received quotes" src="images/market-en-light.webp">
  </picture>
</p>

The columns share a percentage scale. Their reference periods can differ. Spot pairs use a rolling 24 hours, stocks and gold use the previous close, and funds use the previous published net asset value. The shape identifies the asset. Its position carries the reading. If the source supplies no high or low, the view draws only the known prices.

- Press **Y** and drag the % ruler to read the prices corresponding to a common move. Hold **H** or **L** to align highs or lows. Hold Space for bars.
- The strip below records the last quote received in each completed five-second interval, for up to an hour. Drag to compare two times. **B** finds the interval where the most symbols changed price. **Z** finds a span with the broadest coverage. Dated NAVs leave this intraday strip blank.
- Search with **⌘K / Ctrl+K**. Enter opens a result. Option+Enter / Alt+Enter adds it to the watchlist. Use ⌘J / Ctrl+J to stage up to four symbols across searches, then ⌘⇧↵ / Ctrl+Shift+Enter to compare them.
- Press **T** for [market hours](hours.md). Turn the rim to move all markets through time together. The schedule is independent of feed availability.

## Study a price

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="images/chart-en-dark.webp">
    <img alt="BTC/USDT candles with an anchored volume-weighted average price and the order book" src="images/chart-en-light.webp">
  </picture>
</p>

Hover over a candle for its open, high, low and close. Drag from the price axis to set a reference and move into the chart to pick a candle endpoint. Press **L** for a logarithmic scale. Choose a volume bar to anchor the volume-weighted average price. **V** maps horizontal distance to turnover. **X** opens a table of readings. The available tools depend on the feed.

Hold ⌘ / Ctrl and click another watchlist entry for a separate workspace. You can link measurements between charts of the same symbol and share drawings. Open a chart from a holding to keep the original quote and time in view alongside independently loaded market history.

## Data and accounts

Search `BTC/USDT` to watch or compare the same pair on all three exchanges. Try `bybit:BTC` for one venue or `dex:SOL` for on-chain pools. Check the venue on the highlighted result before pressing Enter.

| Coverage | Connection |
|---|---|
| Spot, order book and trades | Watch public Binance, Bybit and OKX quotes side by side. Search `BTC/ETH` to see a reciprocal quote when only the reverse market is listed |
| US, Hong Kong and mainland Chinese equities | Connect [Longbridge OpenAPI](https://open.longbridge.com/) under Market data. Depth and sessions depend on entitlements |
| A-shares, indexes, sectors and listed funds | Install the [official Tonghuashun CLI](https://fuyao.aicubes.cn/docs/developer-tools/cli/) separately and connect it in Settings |
| CNY fund NAVs and Shanghai Au99.99 | Public Eastmoney data. Gold is priced in CNY per gram, with historical reports from the Shanghai Gold Exchange |
| On-chain pools | DEX Screener, GeckoTerminal and an optional personal CoinGecko quota |

Enter holdings manually or add read-only exchange keys under Settings → Accounts in the standard build. Press **⌘0 / Ctrl+0** to inspect assets, accounts and contracts. Switch between CNY, USD and JPY for one workspace. Press **R** to reconcile two valuations or **S** to test a price change on selected holdings. A subtotal only includes priced holdings. Price impact, unrealized P&L and the difference between valuations have [separate definitions](holdings.md). Candlewick places no orders.

Under Settings → Menu bar (Taskbar on Windows), use **Hide small assets** to show all assets or hide balances under US$1, US$10 or US$100. The default is US$1. Totals and weights stay the same. Click the small asset subtotal at the bottom of the Holdings table to expand those rows temporarily.

Local quote history and valuation snapshots last for this session. Settings, registered holdings, alerts and account credentials stay in the local configuration directory. Protect this directory. `credentials.json` holds sensitive data in plain text. Optional [local agent access](agent-access.md) is off by default. Once authorized, agents can read market and portfolio data and maintain registered holdings. Hiding balances in the UI leaves those permissions in effect.

## Running from source

Use stable Rust 1.98 or newer. Install Xcode Command Line Tools on Mac, or the MSVC toolchain, Visual Studio C++ build tools and Windows SDK on Windows.

```sh
cargo run --locked --release --features preview
```

Preview has a separate identity and profile. It starts with public markets and no positions. It skips account credentials, Tonghuashun, local agents, login registration and automatic updates. For the standard build use `cargo run --locked --release`. Set `CANDLEWICK_CONFIG_DIR` to choose another profile directory. Preview uses its `preview` subdirectory. The Tonghuashun CLI session belongs to the OS user independently of this setting.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

The [offscreen studio](studio.md) drives the application with fixtures, simulated input, frame capture, layout inspection and timings. Engineering notes in Chinese cover the [workspace](workspace.md), [graphics](design.md), [market feeds](market-data-providers.md), [macOS](macos-tray.md), [Windows](windows.md) and [releases](release.md).

[MITNA-1.0](../LICENSE) · Candlewick is independent of the listed providers. Quotes and scenarios are for information only.
