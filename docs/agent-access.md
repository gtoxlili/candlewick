# AI 助手接入

「设置 → 通用」里的 AI 助手访问打开后，应用做两件事：在本机开一个 HTTP 接口，并把一份 skill 写进本机 AI 编程助手的 skill 目录，告诉它们接口怎么用。

skill 只在接口能用时存在：打开开关或开着开关启动应用时，接口和 skill 一起出现；关掉开关、退出应用时一起消失。接口起不来时也会清掉旧的 skill。所以 skill 里不用描述"连不上"的情况。应用崩溃或被强杀时来不及清理，下次启动会按设置重新安装或删除。

代码在 `src/agent/`：`mod.rs` 管开关、`api.rs` 是接口（axum）、`skill.rs` 管安装，接口契约就是 skill 本身 `SKILL.md`（安装时填入本机的地址和令牌路径）。

## 接口

- 只监听 `127.0.0.1`，默认端口 52733，被占用时换一个空闲端口（skill 每次启动都会重写，地址跟着变）。
- 行情、自动同步持仓、自选和搜索可读；`/v1/manual-holdings` 支持 GET / POST，`/v1/manual-holdings/{id}` 支持 GET / PUT / DELETE，用于维护本地登记持仓。写入只改变本地数量和成本，不下单、不划转。
- 可以查任意交易对或股票，不限于自选：K 线、成交和实时流只用到来源和代码。
- 搜索 `BTC/ETH` 时以搜索返回的 ID 为准。若只有反向挂牌，`binance:~BTC-ETH` 等反向报价可直接查询历史、盘口和成交。价格表示每个 BTC 对应的 ETH 数量，数量为 BTC。
- `/v1/portfolio` 先刷新超过 15 秒的交易所持仓（最多等 10 秒），等待条件是每个账户要么数据够新，要么在请求之后完成过一次刷新（`portfolio::Account.checked`，成功失败都算），所以读取失败时不会白等到超时。
- 持仓金额的单位在 `valuation.currency`，跟随设置里的 CNY / USD / JPY。`valuation` 同时给出汇率、日期和刷新错误；`currency` 为实际返回金额的单位，CNY / JPY 无可用汇率时返回 USD 金额，钱包和资产分布保留。仓位的原始价格、数量、`pnl` / `pnlAsset` 保留原单位，`exposure` 为美元口径，`pnlValue`、`exposureValue`、`change` 才使用显示货币。
- `/v1/market` 借用行情图的实时流，拿到第一份统计和盘口就断开；没有盘口的数据源（链上池子和同花顺，`ChartSpec.book` 为 false）只等统计。
- 字段是代码和数字（钱包 `spot`、合约 `usdtPerpetual`、交易时段 `pre`），不随界面语言变；接口自己的拒绝信息是英文。只有来源给出的错误说明是成句的，用界面语言（见 [i18n.md](i18n.md)）。

登记持仓的写入与界面共用 `api.rs`，先持久化再发布；每条记录绑定行情标的，不接收手填价格。`/v1/search` 返回可直接保存的 `instrument`。平台与行情来源分开，券商账户、支付宝账户均可登记。完整字段、单位、净值日期、缺失估值的语义以仓库 `src/agent/SKILL.md` 为契约。

## 安全

- 令牌：每次启动接口时重新生成 32 字节随机数，存在配置目录的 `agent-token`（0600）。skill 里的命令每次用 `$(cat …)` 读取，令牌不进对话，换了也无感；之前流出去的令牌下次启动就作废。比较用 HMAC 校验，耗时与猜对多少无关。它挡的是同一台机器上的其他用户。
- 网页：浏览器请求带 `Origin`，一律拒绝；DNS 重绑定的页面会把自己的域名放进 `Host`，所以 `Host` 只接受 `127.0.0.1:端口` 和 `localhost:端口`。只监听回环地址，Windows 不会弹防火墙提示。

## skill 装在哪

调研于 2026-10-01（Claude Code、Codex 0.159、OpenCode 1.18）。

| 助手 | 读的目录 | 写到哪 |
|---|---|---|
| Claude Code | `~/.claude/skills`（`CLAUDE_CONFIG_DIR`） | 这里 |
| OpenCode | `~/.config/opencode/skills`，也读 `~/.claude/skills` 和 `~/.agents/skills` | 有 Claude Code 时不另写，否则写 `~/.config/opencode/skills` |
| Codex | `$CODEX_HOME/skills`（默认 `~/.codex/skills`）；新文档另有 `~/.agents/skills` | `~/.codex/skills` |

不写 `~/.agents/skills`：OpenCode 也读它，会和 `~/.claude/skills` 里的同名 skill 重复。只写进已经存在的助手目录，不替没装的助手建目录。每份 skill 带一个 `.candlewick` 标记文件，卸载时只删有标记的，用户自己的同名 skill 不会被覆盖或删除。

skill 按 harness 设计原则写：只给事实（接口、字段、单位）和数据语义（估值口径、`change` 怎么算、数据新鲜度），不写投资策略，怎么分析交给助手。
