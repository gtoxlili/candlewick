---
name: candlewick
description: The user's synced and registered holdings and live market data from Candlewick, a desktop app running on this machine. Holdings across Binance, Bybit and OKX (spot, funding, earn, futures positions with PnL), registered stocks, ETFs, funds and gold held on other platforms, the user's watchlist with live quotes, and source-supported price history, recent trades and order books for any crypto pair, any on-chain DEX pool, US, Hong Kong and China A-share stock, or China index, Tonghuashun sector board, exchange-traded fund, CNY fund NAV or Au99.99 gold. Use when the user asks about their portfolio, positions, PnL or exposure, or about a market, or wants to weigh a trade with real numbers (持仓、仓位、盈亏、资产、登记、基金、黄金、ETF、行情、K 线、盘口、链上、池子).
---

# Candlewick

While it runs, Candlewick answers local HTTP requests at `{{url}}`. Read the token from `{{token}}` with each request. Keep it out of replies and logs.

```{{shell}}
{{example}}
```

Responses are JSON. Failures are `{"error": "…"}` with a 4xx or 5xx status. Field names and enum codes are stable across languages. Error descriptions can use the app's language.

The API reads market and account data and maintains local records of holdings on other platforms. Registration, edits and deletion affect only local portfolio records. No endpoint places orders or moves funds. The user supplies quantity and cost. The selected market source supplies prices. Hiding balances on the desktop leaves the authorized API unchanged.

## Endpoints

| Request | Returns |
|---|---|
| `GET /v1` | Version, the exchange the quotes come from, the exchanges whose holdings are read, the stock sources set up (`stocks`), registered-holdings support (`manualHoldings: true`), and each source's history intervals |
| `GET /v1/portfolio` | Synced exchange holdings and valued registered holdings |
| `GET /v1/manual-holdings` | All registered source records |
| `GET /v1/manual-holdings/{id}` | One registered source record |
| `POST /v1/manual-holdings` | Register a quantity and return its record with HTTP 201 |
| `PUT /v1/manual-holdings/{id}` | Replace a registered record and return the saved record |
| `DELETE /v1/manual-holdings/{id}` | Delete a local record. HTTP 204 |
| `GET /v1/watchlist` | The user's watchlist with live quotes |
| `GET /v1/search?q=SOL` | `{found: [{id, instrument, metadata, liquidity}], notes}`. `instrument` can be used in a registered holding |
| `GET /v1/history?id=…&interval=86400&limit=500&end=…` | `{kind, interval, points}`, oldest first. NAV values or OHLC according to the instrument |
| `GET /v1/candles?id=…&interval=3600&limit=500&end=…` | OHLC candles, oldest first. NAV instruments return HTTP 400 |
| `GET /v1/trades?id=…&limit=100` | Recent trades, oldest first |
| `GET /v1/market?id=…` | Instrument chart capabilities, source statistics and up to 20 order book levels per side |

Use the `source:symbol` id returned by search. A watchlist entry is optional. Stock sources require a connection in Settings → Market data.

| Source | Examples and units |
|---|---|
| Binance, Bybit, OKX | `binance:BTCUSDT`, `bybit:BTCUSDT`, `okx:BTC-USDT`. Each price is quote units per base unit. |
| Longbridge | `longbridge:AAPL.US`, `longbridge:700.HK`, `longbridge:600519.SH`. Coverage and depth depend on the account. |
| Tonghuashun | `ths:600519.SH`, `ths:000001.SH`, `ths:885525.TI`, `ths:510300.SH`. Mainland stocks, indexes, sector boards, ETFs and LOFs through the hithink-finance CLI. Search by name or code. |
| DEX Screener | `dexscreener:<chain>/<pool address>`. Use the pool's id. Search by symbol, name or address. The quote is USD irrespective of the pool's other token. Use `venue` and USD `liquidity` to distinguish pools. |
| Eastmoney | `eastmoney:150.000216` for CNY unit NAV, `eastmoney:118.AU9999` for exchange gold in CNY per gram. |

For BTC priced in ETH, search for `BTC/ETH` and use the returned id. When only ETH/BTC is listed, `binance:~BTC-ETH` (likewise Bybit and OKX) is its inverse. The chart, book, trades, changes and alerts are in the requested direction. Quantities are BTC and prices are ETH per BTC. The link opens the underlying ETH/BTC market.

Eastmoney polls a six-digit fund code every 15 minutes for its latest published unit NAV and preceding NAV where available. Interpret `priceUpdated` as a date at Shanghai midnight (UTC+8), even when received later. An income-per-10,000-share money market series or a foreign-currency share class is unsupported. Gold is polled every 15 seconds. If the quote transport is unavailable, the last valid traded minute from the same source can supply a price and a source update time. Daily highs and lows remain null in this case. The daily archive never supplies the current price. The detail window refreshes gold history every 30 seconds. Both instruments lack trade and order book feeds. Discovery alone does not establish price availability.

Search, watchlist, market and valued registered holdings share `metadata` with `{assetId, assetClass, quantityUnit, priceKind, usdConversion}`. Supported classes are `crypto` for exchange pairs, `token` for pool tokens, `stock`, `listedFund` for ETFs and LOFs, `index` for indexes and sector boards, `fund` for published unit NAVs and `gold`. An index cannot be registered as a holding. Units are `tokens`, `shares`, `fundUnits`, `grams` or `units`. The price kind is `{kind: "market"}` or `{kind: "nav", utcOffset: seconds east of UTC}`. The offset identifies the fund's date convention. `usdConversion` gives an additional market used to convert a crypto quote currency, or null.

## Registered holdings

A platform describes where a holding sits. The instrument identifies its price source. An ETF held at a broker can use Tonghuashun quotes. A fund held in Alipay can use Eastmoney NAVs. Neither a synced account nor a watchlist entry is required.

`POST` and `PUT` accept the complete body below. `instrument` is the object returned by search, including its provider, symbol, base, quote and available name/decimals/venue. `PUT` replaces the whole record. IDs and timestamps are assigned by Candlewick. Missing records return 404, invalid bodies return 400, storage failures return 500. Writes persist before appearing in the portfolio. At most 500 records are supported.

```json
{
  "platform": "Alipay",
  "instrument": {
    "provider": "eastmoney",
    "symbol": "150.000216",
    "base": "000216",
    "quote": "CNY",
    "name": "华安黄金ETF联接A"
  },
  "amount": 1000,
  "cost": 2.8
}
```

`amount` is a finite positive quantity. `cost` is the optional average cost per unit in `instrument.quote`, or null. Stock/ETF quantities are shares or fund units. Ordinary funds use fund shares. `eastmoney:118.AU9999` uses grams. There is no price input. Gold funds and gram-based gold products have different units and instruments. Registering the same holding as a synced account counts it twice.

`GET /v1/manual-holdings` returns `[{id, platform, instrument, amount, cost, updated}]`. `updated` is the last quantity/cost edit in epoch ms, independent of market data freshness. Records persist locally across restarts. Exchange account refreshes leave them intact.

## Portfolio

`{valuation, accounts, total, change, assets, positions, manualHoldings, manualError, partial}`. Monetary values use `valuation.currency`, one of `CNY`, `USD` or `JPY` selected in Candlewick.

- `valuation` has `{currency, rate, date, error}`. The rate is currency units per USD. USD uses rate 1 and null date and error. CNY and JPY use daily reference rates with the indicated date. A failed refresh may leave a cached rate with an error. Without a rate, returned amounts use USD at rate 1. Check `currency` on every response. Temporary workspace currency changes do not affect the API.

- `accounts` contains one `{exchange, total, change, wallets: [{wallet, value}], updated, error}` per exchange with a key. Wallet codes are `spot`, `trading` (unified trading equity on Bybit or OKX), `funding`, `earn`, `usdFutures` and `coinFutures` (Binance USDⓈ-M and COIN-M wallets). A confirmed empty account can have a zero total. Without any priced balance, a nonempty account has a null total. Positions and wallet balances can refresh independently.
- `assets` groups by identity, most valuable first. Each row has `{id, asset, amount, price, value, partial, change, changePct, stable, held, cost, pnl}`. Entries of `held` contain either `{exchange, wallet, amount}` or `{manualId, platform, amount}`. Identity is `crypto:<base>` for exchange coins, `stock:<symbol>` for stocks and ETFs, and the source instrument ID for other assets. Synced balances use each exchange's USDT pair, valuing USDT and USD 1:1. Where a pair is missing, an exchange USD figure can supply the value. Otherwise `value` is null. An asset's `partial` means only priced quantities contribute and its combined price can be null. `stable` groups dollar stablecoins for display.
- Trading and futures accounts count at equity, including unrealized PnL. Adding `positions[].pnlValue` to `total` would count it twice.
- `manualHoldings` contains the source records plus `{metadata, price, reference, priceUpdated, received, value, change, pnl, stale, error}`. `price`, `reference` and the record's `cost` retain `instrument.quote`. `value`, `change` and `pnl` use `valuation.currency`. `priceUpdated` is the source timestamp where available, and `received` is when Candlewick received the quote, both epoch ms. `stale` covers problems with the quote, conversion or valuation. A cached quote can still have a number. Missing quotes or required FX rates produce null values and an error. They are excluded from the total, never treated as zero or as USD.
- `partial` marks a total missing one or more valuations, including an unreadable registered-holdings file (`manualError`). An unavailable wallet differs from a successful empty response. Registered CNY, HKD and JPY quotes use daily USD reference rates. Registered USD, USDT, USDC, FDUSD, USD1, TUSD and BUSD quotes use a 1:1 dollar convention. Other supported crypto quotes use the quote coin's USDT feed.
- `change` is the price move applied to the quantity held now. Crypto uses the 24h reference, stocks/ETFs the source's previous close, and funds the previous published NAV. The combined figure mixes those reference periods and excludes FX movements and changes in quantities. The portfolio and account totals of `change` can sum a subset of known moves, even when equity is fully valued. A merged asset with an unknown component move has null `change` and `changePct`. Keep unavailable values distinct from a measured zero. Dividing a partial move by the full account value can give a misleading percentage.
- `asset.cost` is the quantity-weighted average cost where all merged holdings have a cost, otherwise null. `asset.pnl` combines available unrealized cost PnL only when all merged parts report it. Registered costs use the instrument's quote currency and are converted for the asset row. Synced cost data comes from OKX.
- A position has `exchange`, `symbol`, `kind`, `long`, `size` in `sizeUnit` (a base asset, or null for a number of contracts), `entry`, `mark`, `liquidation`, `leverage`, `isolated`, optional `exposure` in USD at the mark (negative when short), and `pnl` in `pnlAsset`. `pnlValue`, `exposureValue` and `change` use `valuation.currency`. Each is null if its source cannot be valued. Contract prices (`entry`, `mark`, `liquidation`), `size`, native `pnl` retain the contract's units. `exposure` retains the dollar valuation convention. `isolated` is true only for reported isolated margin. A false value alone cannot identify the margin mode. Linear contract changes depend on base size and price difference. Inverse changes depend on face value and reciprocal prices, with conversion from the settlement asset. Missing contract terms, marks or rates can leave derived fields null. Positions sort by absolute valued PnL. The `kind` codes are `usdtPerpetual`, `usdtFutures`, `usdcPerpetual`, `usdcFutures`, `coinPerpetual`, `coinFutures` (coin-margined, inverse), `option`, `margin` (OKX spot margin) or `other`.
- `updated` (epoch ms) is the last successful primary balance read. A portfolio request asks to refresh accounts older than 15 seconds and waits up to 10 seconds. Parts of one account can have different ages. A failed component may retain an earlier value. Check `error` and `partial` before reporting equity. Missing position details alone need not make equity partial.

## Watchlist

`[{id, metadata, symbol, base, quote, name, venue, pinned, last, reference, priceUpdated, received, changePct, session}]`

- `reference` is the price 24 hours ago for crypto and pools, the last regular close for stocks, and the prior published NAV for funds. `changePct` is measured against it.
- `session` is `pre`, `post` or `overnight` for US stocks outside regular hours, null otherwise.
- `priceUpdated` is the optional source timestamp and `received` the quote receipt time, in epoch ms. `last` is null until the first quote arrives. `pinned` marks the selected instrument even if the system bar currently displays holdings. A last known value can survive a pause. Check the receipt time before describing it as fresh.

## Price history

`GET /v1/history` returns `{kind, interval, points}`. For published fund NAVs, `kind` is `nav` and each point is `{time, value}`. `time` is the valuation date at Shanghai midnight in epoch seconds, and `value` is CNY per fund unit. The curve measures unit NAV changes without reinvesting distributions. There are no intraday observations or OHLC fields. Fund history returns at most 20 observations per call. Passing the oldest `time` as `end` fetches earlier observations.

For market prices, `kind` is `ohlc` and points have `{time, open, high, low, close}`. Au99.99 prices are CNY per gram, with daily bars dated by the Shanghai trading day, including its night session. At most 1000 gold bars are returned per call. The Eastmoney v1 history endpoints provide daily bars only. On a transport failure a gold history page may come from the Shanghai Gold Exchange daily archive. Those pages carry the HTTP header `X-Candlewick-History-Source: sge` and the same OHLC fields. A published close can lag the current quote.

`GET /v1/candles` reads OHLC history directly and rejects NAV instruments. Both history endpoints use an exclusive `end` cursor. An empty page marks the end of available history.

## Candles

Each row of `[{time, open, high, low, close}]` carries a start time in epoch seconds or the source's trading date for daily bars. The last bar may still be forming.

- `interval` is in seconds and must be one of the source's intervals listed by `GET /v1`.
- The default `limit` is 500. Allowed bounds are 1–1000. Individual sources may return fewer records, including at most 300 per OKX page. For earlier observations set the exclusive `end` to the oldest `time` returned.
- Crypto and pool days open at 00:00 UTC. Stock candles follow the exchange's sessions and days.
- `ths` has daily and weekly candles only, weeks opening on Monday. Its indexes and ETFs reach back five years, and LOFs have no candles (an empty list). Its shares are forward-adjusted the way Tonghuashun does it, by taking dividends off the price, so early prices run low. Days whose adjusted price would be zero or below are left out.
- Pool candles and swaps use GeckoTerminal's public quota or a connected CoinGecko plan. Throttled requests may include a retry delay.

## Trades

Rows have `{id, price, qty, time, sell, extended}`. Time is in epoch milliseconds. For crypto exchange trades, `sell` identifies taker sales. Pool swaps cover up to 300 recent swaps over 24 hours, with `qty` in tokens and `sell` indicating a sale of the token. For Longbridge, v1 represents the venue's down direction as true and both up and neutral as false. Do not infer stock aggressor side or buy volume from that boolean. `extended` marks a US stock trade outside regular hours. Tonghuashun and Eastmoney have no recent trade feed.

## Market

`{metadata, chart, stats, book}`. `stats` and `book` are null if they did not arrive in time.

- `chart.presentation` is `trading`, `netAssetValue` or `commodity`. The `book` and `trades` flags describe capabilities. See `intervals[].secs` for resolutions, `refreshSecs` for the history refresh interval, and `statsSpan` for the reference period (`rolling24h`, `today` or `publication`).
- `stats` has `{last, high, low, volume, turnover, sourceTime, change, changePct, onchain}`. Volume counts base units and turnover uses the quote currency. The source may omit highs, lows, volume or turnover. `sourceTime` is optional, in epoch milliseconds. For NAVs it encodes the Shanghai valuation date. Unknown references leave `change` and `changePct` null. Crypto and pool stats cover 24 hours. For Longbridge, `last` and its reference can belong to extended hours while high, low, volume and turnover are regular-session statistics. A pool's `onchain` gives `{liquidity, marketCap, fdv, buys, sells}` in USD and swap counts, with optional market cap and fully diluted valuation. Other sources have null `onchain`.
- `book` has `{bids, asks}` ordered best first, each with `{price, qty}`. It is null for pools, `ths` and Eastmoney. A single level is a best quote only.
- `ths` stats come from a snapshot that Candlewick reads every few seconds while Shanghai trades. `volume` is in shares, fund units for funds and the members' shares for an index. `sourceTime` is the latest upstream time in the snapshot batch.
- This read waits up to eight seconds for stats and, when supported, the first available book.
