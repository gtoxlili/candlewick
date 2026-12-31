<p align="center">
  <img src="icons/128x128@2x.png" width="84" height="84" alt="Candlewick">
</p>

<h1 align="center">Candlewick</h1>

<p align="center">macOS のメニューバーと Windows のタスクバーから開く、相場・チャート・資産アプリ。</p>

<p align="center"><a href="README.md">English</a>　·　<a href="README.zh-CN.md">简体中文</a>　·　日本語</p>

<p align="center">
  <a href="https://github.com/gtoxlili/candlewick/releases/latest"><strong>最新リリースをダウンロード</strong></a>　·　<a href="https://candlewick.gtio.work/">公式サイト</a>　·　macOS 15 以降 Apple シリコン / Windows 10・11 x64　·　Rust と GPUI のネイティブアプリ
</p>

<p align="center">
  <a href="showcase/desktop-ja.webp">
    <picture>
      <source media="(prefers-reduced-motion: reduce)" srcset="showcase/desktop-ja.webp">
      <img src="showcase/headline-ja.webp" alt="Candlewick のデスクトップ全体デモ。メニューバー表示、ガラス質感のクイック表示、マーケットワークスペース">
    </picture>
  </a>
</p>

<p align="center">画面はすべて実際の GPUI とネイティブのステータスバー描画です。サンプルの相場と資産を使い、デスクトップ背景とポインターを合成しています。クリックで 4K 静止画を開けます。</p>

バーの価格をクリックすると、作業中の画面にガラス質感のパネルが重なります。全体を見渡したいときはワークスペースを開き、暗号資産、株式、金、投資信託をひとつの騰落率目盛りで並べて確認できます。銘柄ごとに形が異なるため、動いたものをひと目で見分けられます。

## バーからすぐ開ける計器

推移グラフを横にドラッグして時刻盤を回すと、実際の受信時刻を保ったままウォッチリストを同じ時点で比べられます。取引時間では建物の台座を回すだけで、上海、香港、ニューヨーク、上海黄金交易所の取引時間帯と日照が一緒に進みます。

<p align="center">
  <img width="392" src="showcase/moment-ja.webp" alt="メニューバー直下の時刻盤。暗号資産、金、株式を同じ時点で比較">
  <img width="392" src="showcase/hours-ja.webp" alt="メニューバー直下の取引時間。立体建築とタイムゾーン帯で各市場の取引時間帯を表示">
</p>

<p align="center">時刻盤　·　取引時間　·　<a href="https://candlewick.gtio.work/showcase/Candlewick-Glance.mp4">37 秒のバーとクイック表示動画、60fps 無音 MP4・中国語 UI</a></p>

## チャートと板を深く見る

銘柄ページは配信元が提供するデータに応じて広がります。対応する市場ではローソク足、出来高、アンカー付き VWAP、リアルタイムの板情報と約定履歴まで確認でき、投資信託は公表された基準価額を表示します。時間足の切り替え、価格アラート、複数ウインドウの並列表示に対応し、ライトとダーク両方の外観で使えます。

<p align="center">
  <img src="showcase/chart-ja.webp" alt="ライト外観の BTC/USDT チャート。ローソク足、出来高、アンカー付き VWAP、20 本の板情報">
</p>

<p align="center">ライト外観のチャート　·　<a href="https://candlewick.gtio.work/showcase/Candlewick-Workspace.mp4">34 秒のワークスペース動画、60fps 無音 MP4・中国語 UI</a></p>

## 保有資産も読み取り専用で手元に

手持ちの資産もウォッチリストと同じ画面で管理できます。円盤の ETH にポインターを合わせると紫色の区画が浮き上がり、下の明細行も連動して際立ちます。Binance、Bybit、OKX の読み取り専用 API キー連携に加え、株式、ETF、投資信託、金、オンチェーン資産の個別登録にも対応し、USD、CNY、JPY で評価額を切り替えられます。注文機能はなく、設定と認証情報はすべて手元の端末にとどまります。

<p align="center">
  <img src="showcase/holdings-ja.webp" alt="資産ワークスペース。ETH の区画が円盤から浮き上がり、下の明細行が連動して強調表示されている">
</p>

## 対応マーケットとインストール

Binance、Bybit、OKX の公開現物、DEX Screener と GeckoTerminal のオンチェーンプール、東方財富の人民元建て投信と上海 Au99.99 金はアカウント不要ですぐ使えます。米国株、香港株、中国本土株は Longbridge OpenAPI で、中国 A 株、指数、業種、上場ファンドは同花順の公式 CLI で追加できます。日本語、English、简体中文、ライトとダーク外観、値上がり色の切り替えに対応しています。

[最新リリース](https://github.com/gtoxlili/candlewick/releases/latest)からインストーラーを入手してください。macOS は Apple シリコン搭載の macOS 15 以降に対応し、署名・公証済みの `.dmg` から「アプリケーション」へドラッグします。Windows 10 / 11 x64 は `x64-setup.exe` を実行します。Windows 版は現在 Authenticode 未署名のため、初回起動時に SmartScreen の確認が出る場合があります。ウインドウをすべて閉じてもバーに常駐します。

ショートカット操作、価格アラート、[データと口座](docs/guide.ja.md#データと口座)、[ソースからのプレビュー起動](docs/guide.ja.md#ソースから起動する)、ローカル AI アシスタント連携は[ユーザーガイド](docs/guide.ja.md)をご覧ください。設計・実装資料は [`docs/`](docs/) に中国語で収録しています。

---

[MITNA-1.0 (MIT + NO ANTHROPIC)](LICENSE) · Candlewick は各配信元から独立したアプリです。相場とサンプル資産は参考情報です。
