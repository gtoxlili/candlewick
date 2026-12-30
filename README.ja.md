<p align="center">
  <img src="icons/128x128@2x.png" width="105" height="105" alt="Candlewick">
</p>

<h1 align="center">Candlewick</h1>

<p align="center">前に見たときから、いくらまで動いたのだろう。</p>

<p align="center"><a href="README.md">English</a>　·　<a href="README.zh-CN.md">简体中文</a>　·　日本語</p>

Candlewick は、相場と手持ちの資産を macOS のメニューバーや Windows のタスクバーで見守るアプリです。仕事の合間に価格を確かめ、目を離していた間の動きをたどれます。気になる値があれば、その時刻と価格をチャートに持っていけます。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/quick-ja-dark.webp">
    <img width="32%" alt="クイック表示の価格、前回からの推移とウォッチリスト" src="docs/images/quick-ja-light.webp">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/dial-ja-dark.webp">
    <img width="32%" alt="時刻盤で同じ時刻の複数銘柄を比較" src="docs/images/dial-ja-light.webp">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/holdings-ja-dark.webp">
    <img width="32%" alt="資産の構成と銘柄別の評価額" src="docs/images/holdings-ja-light.webp">
  </picture>
</p>

<p align="center">クイック表示　·　時刻盤　·　資産<br>このページの画面は、架空の相場と保有データを使ってアプリで描画しています。</p>

## はじめに

[リリース一覧](https://github.com/gtoxlili/candlewick/releases)からインストーラーを入手できます。Apple シリコン搭載の Mac では macOS 15 以降が必要です。Candlewick を「アプリケーション」にドラッグしてください。Windows 10 / 11 の x64 環境では `x64-setup.exe` を使います。手元のソースで試すには[プレビュー版を起動](#ソースから起動する)してください。

インストール後の初回起動時にワークスペースが開きます。すべてのウインドウを閉じても、バーに価格が残ります。クリックでクイック表示、右クリックでメニューが開きます。日本語・简体中文・English の切り替え、明るい画面と暗い画面、値上がりを表す色を設定できます。

1. **価格をクリックして、クイック表示を閉じます。** このときの有効な価格が次の基準になります。バーの小さなローソク足は、実体で現在までの値動きを、ヒゲで途中の高値と安値を示します。元の価格に戻っていても、途中に受け取った変化がわかります。一本をクリックすると、その銘柄が開きます。
2. **複数の銘柄が同時に動いたか確かめます。** 推移グラフを横にドラッグして時刻盤を回すと、同じ時点の各銘柄の価格と実際の受信時刻を比べられます。大きな価格表示を下へ引くと直近1分の記録、D で過去の終値を確認できます。
3. **作業に戻ります。** F で一つの銘柄をデスクトップに残せます。右側の目盛りをドラッグし、目標価格を確認して[アラート](docs/alerts.md)を設定できます。起動中に受信した有効な価格が判定の対象です。スリープ中や切断中、更新の合間の短い値動きは見逃すことがあります。

クイック表示やワークスペースで **/** を押すと、その画面の操作方法が表示されます。長押しなら、離すと閉じます。「設定 → 操作ガイド」では、キーを押すと使える場面を一覧できます。

## マーケット

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/market-ja-dark.webp">
    <img alt="共通の騰落率目盛りで並べた7銘柄と端末の受信履歴" src="docs/images/market-ja-light.webp">
  </picture>
</p>

各列の騰落率は同じ目盛りで読めます。比較の基準は、現物の通貨ペアなら24時間前、株式と金なら前日終値、投資信託なら前回の基準価額です。形は銘柄の目印で、位置が価格の動きを表します。高値や安値が届いていない場合は、確認できた価格だけを表示します。

- **Y** で騰落率の物差しを動かすと、同じ騰落率にあたる各銘柄の価格がわかります。**H** または **L** の長押しで高値または安値をそろえ、スペースの長押しで棒グラフに切り替えます。
- 下の記録には、5秒ごとに端末で最後に受け取った価格を最長1時間分表示します。ドラッグで期間を選択します。**B** で最も多くの銘柄の価格が変わった5秒間、**Z** で最も多くの銘柄を比較できる期間に移ります。公表日ごとの基準価額は日中の記録に含めません。
- **⌘K / Ctrl+K** で検索します。Enter で開き、Option+Enter / Alt+Enter でウォッチリストに追加します。検索をまたいで ⌘J / Ctrl+J で最大4銘柄を選び、⌘⇧↵ / Ctrl+Shift+Enter で比較できます。
- **T** で[取引時間](docs/hours.md)を確認できます。外周を回すと各市場の時計が一緒に進みます。取引日程と配信状況は別々に表示します。

## チャートで調べる

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/chart-ja-dark.webp">
    <img alt="BTC/USDT の分足、指定した時点からの出来高加重平均価格と板" src="docs/images/chart-ja-light.webp">
  </picture>
</p>

ローソク足にポインターを合わせて四本値を確認できます。価格軸からドラッグして比較の基準を決め、チャート内でローソク足の端を選べます。**L** で対数目盛りに切り替えます。出来高の棒を選ぶと、その時点からの出来高加重平均価格を表示します。**V** で横軸を売買代金に、**X** で数値表に切り替えます。使える機能は配信内容によって異なります。

⌘ / Ctrl を押しながら別の銘柄をクリックすると、新しいワークスペースが開きます。同じ銘柄のチャートでは計測位置を連動させたり、描いた線を共有したりできます。資産の明細から開くと、評価に使った価格とその時刻を残したまま、チャートの履歴と照合できます。

## データと口座

| 対象 | 接続方法 |
|---|---|
| 現物、板、約定 | Binance、Bybit、OKX の公開情報。`BTC/ETH` の検索で逆方向の取引しかないときは、逆数であることを表示 |
| 米国株、香港株、中国本土株 | 設定から [Longbridge OpenAPI](https://open.longbridge.com/) に接続。板の深さや時間外データは契約によります |
| 中国 A 株、指数、業種、上場ファンド | [同花順の公式 CLI](https://fuyao.aicubes.cn/docs/developer-tools/cli/) を別途インストールし、設定から認証 |
| 人民元建て投資信託、上海黄金交易所の Au99.99 | 東方財富の公開情報。金は1グラムあたりの人民元価格。取引所の日報とも照合可能 |
| オンチェーンの流動性プール | DEX Screener、GeckoTerminal。個人の CoinGecko 利用枠にも対応 |

資産は個別に登録できます。通常版では「設定 → 口座」に取引所の読み取り専用 API キーを追加できます。**⌘0 / Ctrl+0** で資産・口座・建玉を開き、CNY、USD、JPY の表示を一時的に切り替えられます。**R** で2回の評価額の差を確認し、**S** で価格が動いた場合の影響を試算できます。小計には評価できた分だけが含まれます。価格変動の影響額、含み損益、評価額の差はそれぞれ[計算方法](docs/holdings.md)が異なります。注文機能はありません。

端末での受信履歴と評価額の記録は終了時に消えます。設定、登録した資産、アラート、認証情報はローカルの設定ディレクトリに保存されます。`credentials.json` は平文のため、アクセス権にご注意ください。[ローカルの AI アシスタント連携](docs/agent-access.md)は初期状態で無効です。有効にすると、許可したアシスタントが相場や資産を読み取り、登録資産を追加・変更・削除できます。画面の金額を隠してもこの権限は変わりません。

## ソースから起動する

Rust 1.98 以降の安定版を使います。Mac では Xcode コマンドラインツール、Windows では MSVC ツールチェーン、Visual Studio C++ ビルドツールと Windows SDK が必要です。

```sh
cargo run --locked --release --features preview
```

プレビュー版は専用の識別子と設定を使います。公開相場のみで起動し、保有資産は空です。通常版の認証情報、口座、同花順、ローカルのアシスタント連携、ログイン時の起動登録、自動更新は使用しません。通常版の起動には `cargo run --locked --release` を使います。設定先は `CANDLEWICK_CONFIG_DIR` で指定できます。プレビュー版はその下の `preview` を使います。同花順 CLI のログインは OS ユーザー単位で管理されます。

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

[オフスクリーンテスト](docs/studio.md)で実際の画面を描画し、入力や連続フレームを確認できます。開発資料は中国語です。[ワークスペース](docs/workspace.md)・[描画](docs/design.md)・[配信元](docs/market-data-providers.md)・[macOS](docs/macos-tray.md)・[Windows](docs/windows.md)・[リリース](docs/release.md)

[GPL-3.0](LICENSE) · Candlewick は各配信元から独立したアプリです。相場と試算は参考情報です。
