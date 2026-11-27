<p align="center">
  <img src="icons/128x128@2x.png" width="128" height="128" alt="Candlewick 应用图标：一条发光的实时价格线，末端是一个脉动的圆点">
</p>

<h1 align="center">Candlewick</h1>

<p align="center">在 macOS 菜单栏或 Windows 任务栏里看加密货币和股票的实时价格，带实时行情图、盘口和成交。</p>

<p align="center">
  <a href="https://github.com/gtoxlili/candlewick/releases/latest"><img alt="最新版本" src="https://img.shields.io/github/v/release/gtoxlili/candlewick"></a>
  <img alt="macOS 15 或更高，Apple 芯片" src="https://img.shields.io/badge/macOS-15%2B%20%C2%B7%20Apple%20silicon-black">
  <img alt="Windows 10 或 11" src="https://img.shields.io/badge/Windows-10%20%C2%B7%2011-0078d4">
  <a href="LICENSE"><img alt="许可证：GPL-3.0" src="https://img.shields.io/github/license/gtoxlili/candlewick"></a>
</p>

<p align="center"><a href="README.md">English</a></p>

加密货币用币安、Bybit 或 OKX 的公开行情，不需要账号；只在链上交易的代币来自 DEX Screener 和 GeckoTerminal，同样不需要账号；美股、港股和 A 股来自长桥，需要你自己的 OpenAPI 凭证；A 股、指数、板块和场内基金也可以来自同花顺，只需一个免费的 API Key。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/chart-dark.png">
  <img alt="Candlewick 的行情窗口：实时更新的 BTC/USDT 1 分钟 K 线、24 小时最高最低价和成交量，以及带买卖力量对比的 20 档盘口" src="assets/chart-light.png">
</picture>

## 功能

- 菜单栏或任务栏常驻一个标的或总资产，下拉菜单列出全部自选，最多 30 个
- 工作区窗口：边栏里是持仓和带实时价格的自选，拖动排序、右键编辑，旁边是行情图或持仓；可以同时开多个窗口对照
- 搜索（⌘K / Ctrl+K）同时查所有数据源，任何品种不加自选也能打开看完整行情图
- 加密货币：币安、Bybit、OKX 任选一家，任意现货交易对
- 链上：DEX Screener 收录的任何池子，Solana、Ethereum、Base、BNB Chain 等都有，按美元计价；填上自己的 CoinGecko API Key，K 线就走你的额度，付费套餐刷新更快
- 股票：美股（含盘前、盘后、夜盘）、港股、A 股来自长桥，按代码添加；A 股、指数、同花顺板块和场内基金来自同花顺，按代码或中文名添加
- 行情图随每笔成交跳动，带盘口和最近成交；登记过成本的品种在图上标出持仓成本
- 价格提醒：在行情图上设一个价格，实时价格到达时收到系统通知，只触发一次
- 图上分析：悬停卡片显示每根 K 线的数据，均线和布林带，趋势线、水平线、斐波那契回撤和测量工具，画线跟着品种保存
- 填上交易所的 API Key 自动同步持仓；也可登记其他平台的股票、ETF、基金和黄金，只填数量与成本，程序跟踪行情或公布净值，汇总为 CNY、USD 或 JPY 总资产
- 打开「AI 助手接入」，Claude Code、Codex 和 OpenCode 就能读取你的行情和持仓，并维护本地登记持仓
- 界面有 English、简体中文、日本語，跟随系统或在设置里选
- 红涨绿跌可选，开机启动，自动更新

## 安装

**macOS**：下载[最新版本](https://github.com/gtoxlili/candlewick/releases/latest)里的 `Candlewick_<版本>_aarch64.dmg`，把 Candlewick 拖进「应用程序」。需要 macOS 15 或更高、Apple 芯片。它只在菜单栏里，没有 Dock 图标。

**Windows**：下载并运行 `Candlewick_<版本>_x64-setup.exe`，需要 Windows 10 或 11。SmartScreen 拦下时，点「更多信息」再点「仍要运行」。价格显示在任务栏时钟旁边。

## 看股票

1. 从任一数据源取得凭证，也可以两个都用：
   - 长桥，美股、港股和 A 股：在 [open.longbridge.com](https://open.longbridge.com/) 的用户中心复制 App Key、App Secret 和 Access Token。
   - 同花顺，A 股、指数、板块和场内基金，不需要证券账户：用同花顺账号登录 [fuyao.aicubes.cn](https://fuyao.aicubes.cn/admin)，创建一个 API Key。
2. 粘贴到「设置 → 行情数据」里的长桥或同花顺。
3. 在工作区的搜索里输入代码，比如 AAPL、700、600519；用同花顺还可以输入中文名，比如茅台。⌥↵ 加入自选，↵ 直接打开。

同花顺的报价在交易时段每几秒刷新一次，行情图只有日线和周线。再在那里的同花顺一栏用同花顺 App 扫码登录，你在同花顺里的自选和分组也会出现在下拉菜单和工作区边栏里（只读）。

## 看持仓

1. 在交易所创建 API Key，只需要读取权限；OKX 还要设一个 Passphrase。
2. 粘贴到「设置 → 账户」。
3. 下拉菜单最上面就是「总资产」和 24h 涨跌；它的二级菜单里有当日盈亏、各账户、最大的几项资产和合约仓位，点任一行在工作区里打开持仓，持仓显示时总资产随行情跳动。
4. 「设置 → 菜单栏 → 菜单栏显示」选「总资产」，菜单栏 / 任务栏就显示总资产而不是某个币的价格。

## 常见问题

**访问不了交易所的网站也能用吗？** 能。它走系统代理，主地址不通时会自动换备用地址。

**占用多少资源？** 没有窗口时它只维持行情连接，收到新报价才重绘菜单栏。

**会收集数据吗？** 不会。它只连你用到的交易所、DEX Screener、GeckoTerminal、长桥和同花顺，以及 GitHub（检查更新，可在设置里关掉）。凭证和 Key 只保存在本机，Candlewick 从不下单。打开「AI 助手接入」后，本机的 AI 助手能读取数据，别的电脑和网页都读不到。

**有 Intel 版本吗？** 暂时没有。

## 从源码构建

需要一个 Rust 工具链，1.98 或更高。Windows 上要用 MSVC 工具链，并装上 Visual Studio 的 C++ 生成工具；Mac 上需要 macOS 15 或更高、Apple 芯片。

```sh
cargo run              # 从源码运行
cargo build --release  # 可执行文件在 target/release/
```

第一次构建会按哈希校验，把同花顺账号登录用的 thsdk 运行组件下载到 `thsdk/`。从源码直接运行时，应用在 macOS 上从 `target/Frameworks/` 加载它，Windows 上从可执行文件旁边加载，所以把 `thsdk/hq.dylib` 拷到那里（Windows 上是把 `hq.dll` 放到可执行文件旁边）；打包后它在 `Contents/Frameworks` 里。把 `CANDLEWICK_CONFIG_DIR` 指向一个自己的目录，开发时的运行就不会碰你真正的设置和 Key。

Windows 版见 [docs/windows.md](docs/windows.md)，发布流程见 [docs/release.md](docs/release.md)。

## 代码结构

- `src/main.rs`：启动应用；GPUI 画窗口和跑事件循环，网络 I/O 在 tokio 运行时里
- `src/window.rs`：工作区和设置窗口的登记、打开与路由
- `src/ui/`：GPUI 视图：工作区（`workspace/`，边栏和搜索）、行情图（`chart/`）、持仓（`holdings/`）、设置（`settings/`），配色在 `theme.rs`；见 [docs/workspace.md](docs/workspace.md)
- `src/api.rs`：窗口读写设置、Key、行情和持仓时调用的函数
- `src/platform/`：macOS 菜单栏和 Windows 任务栏，以及两个系统之间其余不同的部分
- `src/market/`：行情与持仓，各数据源的实现。接入说明见 [docs/market-data-providers.md](docs/market-data-providers.md)
- `src/portfolio.rs`：持仓估值
- `src/alerts.rs`：价格提醒，见 [docs/alerts.md](docs/alerts.md)
- `src/agent/`：AI 助手接入，本机行情与持仓接口和 skill，见 [docs/agent-access.md](docs/agent-access.md)
- `locales/`：全部文字，英文、中文、日文各一份，按界面分文件，见 [docs/i18n.md](docs/i18n.md)

基于 Rust 和 GPUI 构建，用的是 [gpui-fast](https://github.com/longbridge/gpui-fast) 与 [GPUI Kit](https://github.com/longbridge/gpui-kit)。

## 许可

[GPL-3.0](LICENSE)。本项目与币安、Bybit、OKX、DEX Screener、CoinGecko、长桥、同花顺均无关联，价格仅供参考，不构成投资建议。同花顺账号登录使用 [thsdk](https://pypi.org/project/thsdk/)（MIT）的运行组件，应用附带它的许可证。
