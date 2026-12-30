# 本机 AI 助手接入

「设置 → 通用 → AI 助手访问」开启后，Candlewick 在本机提供 HTTP 接口，并为已安装且目录可用的 Claude Code、Codex 和 OpenCode 写入使用说明。没有检测到助手时，接口仍在运行。预览构建不会启动接口或安装、清除助手文件。

接口可读持仓、自选和行情，可新增、修改、删除登记持仓。没有下单、划转、读取凭据或修改提醒的接口。「隐藏持仓金额」只影响桌面展示，不改变接口权限。需要停止访问时关闭该开关或退出应用。

## 接口契约

完整请求、字段与单位见[随应用安装的说明](../src/agent/SKILL.md)。模板中的地址、令牌路径和命令在安装时填入。[路由](../src/agent/api.rs)保留 v1 的 JSON 格式。

| 端点 | 口径 |
|---|---|
| `GET /v1` | 版本、已连接来源与可查周期 |
| `GET /v1/portfolio` | 默认显示单位跟随设置。检查 `valuation.currency`、`partial`、各账户 `updated` 与 `error`。窗口内临时切换不影响此处 |
| `/v1/manual-holdings` | 集合可 GET、POST，单项可 GET、PUT、DELETE。与界面共用登记、持久化和订阅逻辑。行情从标的读取 |
| `GET /v1/search` 和 `GET /v1/watchlist` | 搜索的 `instrument` 可以用于登记。自选保留上次收到的价格，读取时留意来源和收到时间 |
| `GET /v1/history` 和 `GET /v1/candles` | 前者区分净值与 OHLC，后者拒绝净值。行情来源连接故障时可返回上金所的 Au99.99 档案日线。此时响应头有 `X-Candlewick-History-Source: sge` |
| `GET /v1/trades` | v1 的 `sell` 是布尔值。长桥的下行映射为 true，上行和中性均映射为 false。不能由此还原股票主动买卖量 |
| `GET /v1/market` | 获得第一份统计和盘口后即结束，最多等待 8 秒。没有盘口能力时只等统计。长桥普通时段的高低和成交统计可与延长时段的最新价并列 |

持仓接口请求刷新上次成功读取已满 15 秒的账户，最多等待 10 秒。请求后完成过检查的账户无论成功或失败都能结束等待。独立读取的钱包可能沿用不同时刻的结果。持仓价格变动只汇总已知部分，估值完整也不保证所有参考价齐全。合约盈亏的原始结算币与显示货币字段分开，见[持仓与估值](holdings.md)。

## 运行范围

[服务](../src/agent/mod.rs)只绑定 IPv4 回环地址，首选端口 52733，被占用时改用可用端口。请求必须持有本次启动时随机生成的令牌。只接受与监听端口一致的 `127.0.0.1` 或 `localhost` Host，拒绝带 Origin 的请求。目录中的 `agent-token` 按私有文件写入，说明文件只包含其路径。能以同一用户身份读取此文件的本机进程也有访问能力。

[安装器](../src/agent/skill.rs)读取以下目录，仅在已经存在的助手目录下安装。

| 目录 | 处理 |
|---|---|
| `$CLAUDE_CONFIG_DIR` 或 `~/.claude` | 写入 `skills/candlewick`。与 OpenCode 共用时只写一份 |
| `~/.config/opencode` | 没有 Claude Code 目录时写入自己的 `skills/candlewick` |
| `$CODEX_HOME` 或 `~/.codex` | 写入 `skills/candlewick` |

应用只维护带 `.candlewick` 标记的同名目录。关闭接口、正常退出或下次启动清理旧状态时，用户自己创建的无标记目录保留。接口启动失败会清理旧说明，写入说明失败的错误会显示在设置内。用 `cargo test --locked --lib agent::` 在临时目录里验证路由与安装行为。
