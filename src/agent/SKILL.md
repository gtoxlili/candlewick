---
name: candlewick
description: Query Candlewick on this computer for Binance, Bybit and OKX balances, positions, PnL, watchlists, quotes, history, trades and order books. Manage local holdings in stocks, ETFs, funds, gold, crypto and DEX pools. 持仓、仓位、盈亏、登记、行情、净值、K 线、盘口、資産、相場
---

# Candlewick

Local API at `{{url}}` while assistant access is on. The port and token belong to this run. Read the Bearer token from `{{token}}` per request. Keep it out of output and logs.

```{{shell}}
{{example}}
```

Use the loopback host and port above. Invalid token → 401. Wrong host or an `Origin` header → 403. Errors carry localized text in `{"error":"…"}`. JSON keys and codes are stable across languages.

Hiding amounts on screen leaves authorized account reads unchanged. Only local holding records are writable. There are no endpoints for credentials, orders, transfers, alerts or settings.

## Requests

| Method and path | Result |
|---|---|
| `GET /v1` | App version, public spot `exchanges`, configured `holdings` and `stocks` sources, history `intervals` in seconds by provider |
| `GET /v1/portfolio` | Account equity, merged assets, open positions and valued local records |
| `GET /v1/watchlist` | Last known quotes by `id` and `provider`. The same pair may appear on multiple venues |
| `GET /v1/search?q=SOL` | `found[]` with `id`, `instrument`, `metadata`, `liquidity`. `manual: true` means the listing is unverified. Check `notes` for lookup gaps |
| `GET /v1/market?id=…` | `metadata`, `chart` capabilities, `stats` and `book` |
| `GET /v1/history?id=…&interval=86400` | `{kind, interval, points}` for OHLC or unit NAV |
| `GET /v1/candles?id=…&interval=3600` | OHLC array. NAV funds return 400 |
| `GET /v1/trades?id=…` | Recent prints or pool swaps |
| `GET`, `POST /v1/manual-holdings` | List records or create one (201) |
| `GET`, `PUT`, `DELETE /v1/manual-holdings/{id}` | Read, replace or delete one record. Missing ID → 404. Deletion → 204, empty body |

### Identity and units

Market queries take a URL-encoded **quote ID** (`source:symbol`) even outside the watchlist. Search spans all venues. Scope a lookup with a prefix such as `q=bybit%3ABTC`, `q=ths%3A600519` or `q=dex%3ASOL`. Match the requested source by ID. Availability, delay and depth depend on the feed and permissions.

- `binance:BTCUSDT`, `bybit:BTCUSDT`, `okx:BTC-USDT` quote the base asset in the second currency. `binance:~BTC-ETH` expresses ETH/BTC in reverse, with prices in ETH per BTC and quantities in BTC, including book and trades.
- Longbridge searches by ticker or code. `longbridge:AAPL.US`, `longbridge:700.HK`, `longbridge:600519.SH` use USD, HKD and CNY respectively. Tonghuashun covers mainland shares, listed funds, indexes and boards such as `ths:510300.SH` and `ths:885525.TI`.
- `dexscreener:<chain>/<pool>` identifies one pool. Price and liquidity use USD. Search requires two or more characters and at least $5,000 in pool liquidity. JSON provider and intervals key use `dexScreener`.
- `eastmoney:150.000216` is fund NAV in CNY per unit. `eastmoney:118.AU9999` is Shanghai gold in CNY per gram.

**Asset identity** (`metadata.assetId`) groups holdings across sources. Exchange coins use `crypto:<base>`, listed securities use `stock:<symbol>`, and pools and Eastmoney use the full quote ID. A pair with unresolved units retains its full ID. **Record IDs** address individual lots within a merged asset.

## Portfolio

One current snapshot. Monetary totals and merged asset rows use `valuation.currency` (USD, CNY or JPY), independent of temporary window selections. `valuation.rate` is units per USD. Cached FX can carry a `date` and an `error`. Missing display FX falls back to USD at 1.

- **Coverage.** `total` sums priced equity. Zero is measured. `null` means unavailable. `partial` flags missing valuations or an unreadable register (`manualError`). Equity can be complete with missing position details. Trading and futures equity already includes unrealized PnL.
- **Freshness.** `accounts[].updated` and `error` describe the primary balance read. After 15s a portfolio request asks for a refresh and waits up to 10s. Funding and earn refresh at most every five minutes. Other wallets and positions can retain older data even with `partial: false`.
- **Assets.** `held[]` splits quantities by exchange and wallet or by `manualId` and platform. A partial row sums priced lots only. Combined unit `cost` is quantity weighted. Cost and `pnl` each require that field on every lot.
- **Price effect.** `change` applies each reference move to current quantities at current FX. It excludes flows and FX moves. References span rolling 24h for crypto, source closing prices for securities and gold, and prior published NAV for funds. Account and portfolio sums include only known moves, even with fully priced equity. Missing references leave merged asset change unknown. `changePct` is in percent.
- **Positions.** `sizeUnit: null` means contracts. `entry`, `mark` and `liquidation` retain contract prices. `pnl` uses `pnlAsset`. `exposure` is signed USD notional (negative for shorts). `pnlValue`, `exposureValue` and `change` use display currency. Only `isolated: true` confirms isolated margin. False includes unknown modes.

Synced balances use the venue's USDT pair or its reported USD value, with USD and USDT at parity. Local records also treat USDC, FDUSD, USD1, TUSD and BUSD quotes at parity. CNY, HKD and JPY use daily reference rates. Other crypto quotes use `metadata.usdConversion`. The `stable` flag groups assets for display, including EURC.

## Local holding records

`platform` names the custodian. The `instrument` object from search selects the price feed. POST and PUT take a complete body with `Content-Type: application/json`.

```json
{
  "platform": "Alipay",
  "instrument": {"provider":"eastmoney", "symbol":"150.000216", "base":"000216", "quote":"CNY"},
  "amount": 1000,
  "cost": 2.8
}
```

`platform` takes 1–80 trimmed characters without controls. `amount` is positive in `metadata.quantityUnit` (e.g. fund units or grams). Optional `cost` is a nonnegative average per unit in `instrument.quote`. Amount, cost and their product must be finite. The feed supplies price. Unknown top-level fields, including `price`, return 400. Index and sector points (`assetClass: index`) are ineligible for new lots. An existing index lot accepts edits with its original instrument.

Each successful POST creates a record, including retries. Registering a synced holding duplicates its value. PUT replaces the record by ID without a revision check. Omitting cost clears it. Candlewick assigns `id` and edit time `updated`. Writes persist before publication. Capacity is 500 records. Unreadable storage blocks writes (HTTP 500).

In `manualHoldings`, `price`, `reference` and `cost` retain the quote unit. `value`, `change` and `pnl` use display currency. Missing quotes or conversion rates leave value null. Cached quotes, cached crypto conversions and valuation errors set `stale`. A stale record can still have a value.

## Market data

Timestamps are epoch milliseconds **except history and candles**, which use seconds. `priceUpdated` and `stats.sourceTime` are source times where available. `received` is local receipt time. Watchlist quotes can survive a pause. `pinned` is false on all rows when holdings occupy the bar.

History and candles run oldest first. `interval` is required in seconds. Optional `end` excludes its timestamp. `limit` defaults to 500 and clamps to 1–1000. Short pages can reflect source caps. `ohlc` rows carry `time, open, high, low, close`. The final bar can be forming. `nav` rows carry `time, value`.

- Crypto and pool days start at 00:00 UTC. OKX returns at most 300 candles per page.
- Longbridge daily and weekly candles cover regular sessions with forward adjustment. US intraday includes extended hours without adjustment. In snapshots, latest price and change use the active session, while highs, lows, volume and turnover use the regular session.
- Tonghuashun offers daily and weekly bars (Monday in Shanghai). Shares are forward-adjusted. Indexes and ETFs reach back five years. LOFs return empty history.
- Eastmoney funds publish unit NAV without reinvested distributions, up to 20 points per page. Timestamps encode the valuation date at Shanghai midnight (`metadata.priceKind.utcOffset` in seconds). Polling runs every 15 minutes.
- Gold uses the Shanghai trading day including night trading. The header `X-Candlewick-History-Source: sge` identifies archived daily bars used only for history. Live gold polls every 15s and can use the last traded minute with unknown daily range.

`/v1/market` waits up to 8s. `chart.book` and `chart.trades` describe capabilities. `stats` or `book` can be null. Bids and asks are best first. Volume counts base units where supplied. Turnover uses quote currency. Pool `onchain` values use USD and 24h swap counts.

Trades run oldest first. Optional `limit` defaults to 100 (1–1000). Caps include Bybit 60, OKX 500 and up to 300 pool swaps in 24h. `sell` indicates taker sales for crypto and token sales for pools. On Longbridge it encodes tick direction only, true for down and false for up or neutral. `extended` marks US trades outside regular hours.
