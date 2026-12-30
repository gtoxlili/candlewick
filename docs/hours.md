# 交易时钟

在速览或工作区按 T。四条时间带的竖线穿过同一刻。比如在上海的 2026 年 12 月 31 日中午，沪深市场正在午休，香港刚进入半日市的收市竞价，上海金还在日盘，当晚没有夜盘。按 Z 把横轴切成所选市场的本地时间，再按一次看 UTC。竖线指向的时刻不变。

- 拖动时间带，或用 ← / → 前后移动 15 分钟。按住 Shift 时每次走一分钟。[ 和 ] 翻一天，↑ / ↓ 切换市场。
- N 去下一次开闭市或时段切换。H 去下一个例外日，Shift H 向前找。连续假期只停一次，普通周末跳过。纽约还会停在夏令时切换的一刻。
- 拖动建筑可以转动和俯仰，0 复位。速览按回车，把同一市场、时间和时区送到工作区。大窗口中回车与 N 相同。
- 空格回到当前分钟。Esc 先放开手动定位，再返回。T 直接返回。

时钟只读公开日程。盘中也可能停牌、断流或没有成交，盘后仍会收到迟到的数据。查看具体价格要看品种页上记录的来源、交易时段和时间。日程不能证明一笔交易可以执行，也不决定行情订阅、价格提醒和资产的估值日。

## 采用的时段与日历

时间均为交易所当地时间。左闭右开，整点切到下一状态。可用年份按市场独立维护。超出范围标出未知，也不再推算下次开市。表中未包含临时停市、单一证券安排或跨境通道的不同假期。

### 上海与深圳

A 股开盘集合竞价 09:15–09:25，连续竞价 09:30–11:30、13:00–14:57，收盘集合竞价 14:57–15:00。自 2026 年 7 月 6 日起，共同时段覆盖 ETF，列出适用证券的盘后固定价格交易 15:05–15:30。此前仅列 A 股共同时段，部分板块先行的盘后交易未纳入。参见[上交所交易规则](https://www.sse.com.cn/lawandrules/sselawsrules2025/stocks/exchange/c/c_20260424_10816482.shtml)、[修订说明](https://www.sse.com.cn/aboutus/mediacenter/hotandd/c/c_20260424_10816474.shtml)、[基金交易](https://one.sse.com.cn/onething/jjtz/)及[深交所交易规则](https://docs.static.szse.cn/www/lawrules/rule/trade/current/W020260424690713155663.pdf#page=20)。

休市按两地公告分别核对。周末调休上班不改变交易周。上交所 [2026](https://www.sse.com.cn/disclosure/announcement/general/c/c_20251222_10802507.shtml)、[2027](https://www.sse.com.cn/disclosure/announcement/general/c/c_20261223_10841920.shtml)，深交所 [2026](https://www.szse.cn/disclosure/notice/t20251222_618087.html)、[2027](https://www.szse.cn/disclosure/notice/general/t20261223_624535.html)。

### 香港

普通股票开市前时段 09:00–09:30，早市 09:30–12:00，午市 13:00–16:00。参与收市竞价的证券在 16:08–16:10 之间随机收市，半日市改在 12:08–12:10。时钟用最晚时刻画边界，最后两分钟单独提示撮合存在不确定性。不含延续早市。见港交所[证券市场交易时间](https://www.hkex.com.hk/Services/Trading-hours-and-Severe-Weather-Arrangements/Trading-Hours/Securities-Market?sc_lang=en)及 [2026 年](https://www.hkex.com.hk/-/media/HKEX-Market/Services/Circulars-and-Notices/Participant-and-Members-Circulars/SEHK/2025/cc_SEHK_CT_075_2025.pdf)、[2027 年](https://www.hkex.com.hk/-/media/HKEX-Market/Services/Circulars-and-Notices/Participant-and-Members-Circulars/SEHK/2026/cc_SEHK_CT_077_2026.pdf)交易日历。

### 上海黄金交易所

[Au99.99](https://www.sge.com.cn/cpfw/Au9999) 日盘 09:00–15:30，夜盘 20:00–次日 02:30。周五夜盘正常跨到周六。日程以开盘的自然日记夜盘，不能据此推算结算日。单列放假前没有夜盘的日期，含 2026 年 12 月 31 日。2027 年 12 月 31 日的夜盘等待下一年度公告。见 [2026 年休市安排](https://www.sge.com.cn/jjsnotice/10007108)和 [2027 年休市安排](https://www.sge.com.cn/jjsnotice/10007722)。

### 纽约

采用[纽交所核心交易时段](https://www.nyse.com/trade/hours-calendars) 09:30–16:00，美东时间。提前收市日 13:00 结束。盘前、盘后和隔夜交易按各自来源单列。节假日与提前收市以 NYSE Group [2026–2028 年公告](https://ir.theice.com/press/news-details/2025/NYSE-Group-Announces-2026-2027-and-2028-Holiday-and-Early-Closings-Calendar/)与 [2027–2029 年公告](https://ir.theice.com/press/news-details/2026/NYSE-Group-Announces-2027-2028-and-2029-Holiday-and-Early-Closings-Calendar/default.aspx)为准。两份公告对 2028 年独立日的安排一致，7 月 3 日提前收市、4 日休市、5 日正常。

## 时间和日光

[时轴](../src/market/hours/axis.rs)从所选时区的本地零点铺到次日零点，按实际经过的秒数映射位置。按[美国国家标准与技术研究院的夏令时规则](https://www.nist.gov/pml/time-and-frequency-division/popular-links/daylight-saving-time-dst)，美东时区三月第二个周日少一小时，十一月第一个周日多一小时。重复的两段 01:30 有不同的 UTC 偏移，可以分别拖到。翻日尽量保留墙上钟表的读数，跳过的时间落在缺口之后的第一分钟。

[光照模型](../src/market/hours/daylight.rs)用城市中心的近似经纬度与 [NOAA 的太阳位置近似式](https://gml.noaa.gov/grad/solcalc/solareqns.PDF)求太阳高度和方向。没有定位、气象服务或大气折射。转动建筑不会改变时间。停在过去或将来时可以比较不同季节同一时刻的光线。

## 更新日程

核对各交易所下一年度公告，先在 [dates.rs](../src/market/hours/dates.rs) 补齐普通休市、提前收市和无夜盘的例外，再延长对应市场的覆盖范围。核查上一年跨年夜、上一天跨零点的尾段和下一次开市。相邻年度若有交易规则调整，用生效日分段。运行 `cargo test --locked --lib market::hours` 和[工作室](studio.md)的 `hours` 场景，检查可用范围之外、跨年、半日、夜盘、周末和夏令时两侧。
