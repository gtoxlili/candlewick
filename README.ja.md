<p align="center">
  <img src="icons/128x128@2x.png" width="84" height="84" alt="Candlewick">
</p>

<h1 align="center">Candlewick</h1>

<p align="center">目を離していた間、価格はどこまで動いたのだろう。</p>

<p align="center"><a href="README.md">English</a>　·　<a href="README.zh-CN.md">简体中文</a>　·　日本語</p>

<p align="center">
  <a href="https://github.com/gtoxlili/candlewick/releases/latest"><strong>最新リリースをダウンロード</strong></a>　·　macOS 15 以降 Apple シリコン / Windows 10・11 x64　·　Rust と GPUI のネイティブアプリ　·　アカウント不要
</p>

<p align="center">
  <a href="showcase/desktop-ja.webp">
    <picture>
      <source media="(prefers-reduced-motion: reduce)" srcset="showcase/desktop-ja.webp">
      <img src="showcase/headline-ja.webp" alt="Candlewick のデスクトップ全体デモ。メニューバーの小さなローソク足、クイック表示、マーケット画面">
    </picture>
  </a>
</p>

<p align="center">画面はすべて実際の GPUI とネイティブのステータスバー描画です。サンプルの相場と資産を使い、デスクトップ背景とポインターを合成しています。クリックで 4K 静止画を開けます。</p>

バーに現在値だけを表示していても、作業中に起きた急落や反発までは見えません。目を戻したときには元の価格に戻っていることがよくあります。Candlewick は macOS のメニューバーと Windows のタスクバーに小さなローソク足を並べます。実体で前回確認時からの変化を、ヒゲでその間に端末が受け取った高値と安値を残します。

## 目を離してから、もう一度見るまで

クイック表示を閉じると、その時点の有効な価格が基準になります。下の画面では BTC が 84,049.95 に戻っており、14:21:30 の基準からは +0.016% です。バーの現在値に添えた +1.23% はローリング 24 時間の変化を示します。メニューバー左端の小さな足では、赤い下ヒゲの先に短い横線が付き、離席中に ±1% の目盛りを下抜けたことを知らせます。クイック表示を開けば基準比 -1.09% の観測安値がわかり、推移グラフを横にドラッグして時刻盤を回すと、14:30:20 の 83,118 と同じ瞬間の ETH -1.55%、上海の金 +0.18% まで実際の受信時刻つきで確かめられます。

<p align="center">
  <img width="392" src="showcase/glance-ja.webp" alt="メニューバー直下のクイック表示。14:21:30 基準で +0.016%、観測安値は -1.09%">
  <img width="392" src="showcase/moment-ja.webp" alt="14:30:20 に合わせた時刻盤。BTC、ETH、SOL、金、株式を同じ時点で比較">
</p>

<p align="center">クイック表示　·　時刻盤　·　<a href="https://raw.githubusercontent.com/gtoxlili/candlewick/main/showcase/Candlewick-Glance.mp4">37 秒の操作動画を見る、60fps 無音 MP4・中国語 UI</a></p>

## ワークスペースとチャート

詳しく確かめたくなったらワークスペースを開きます。マーケット画面ではウォッチリストの全銘柄が同じ騰落率目盛りに並び、銘柄ごとの形と直近 1 時間・5 秒ごとの受信履歴を一覧できます。クイック表示や時刻盤、マーケットで気になった値はそのままチャートへ持ち込め、ローソク足や出来高に加えて配信元が対応していれば板情報と約定履歴も確認できます。下のライト画面では、14:30 の出来高柱から引いた出来高加重平均価格の金線が 14:43 に 83,533.18 を示しています。

<p align="center">
  <img src="showcase/chart-ja.webp" alt="ライト外観の BTC/USDT 分足チャート。14:30 の押し目、14:43 時点の VWAP 83,533.18、20 本の板情報">
</p>

<p align="center">ライト外観のチャート　·　<a href="https://raw.githubusercontent.com/gtoxlili/candlewick/main/showcase/Candlewick-Workspace.mp4">34 秒のワークスペース動画を見る、60fps 無音 MP4・中国語 UI</a></p>

## 対応マーケット、資産、インストール

Binance、Bybit、OKX の公開現物、DEX Screener と GeckoTerminal のオンチェーンプール、東方財富の人民元建て投信と上海 Au99.99 金は設定不要でそのまま使えます。米国株、香港株、中国本土株は Longbridge OpenAPI で、中国 A 株、指数、業種、上場ファンドは同花順の公式 CLI で追加できます。取引所の読み取り専用 API キー連携や個別登録で保有資産も USD、CNY、JPY 建てで表示でき、注文機能はありません。設定と認証情報はすべて手元の端末にとどまり、日本語・English・简体中文、ライトとダーク外観、値上がり色を選べます。

[最新リリース](https://github.com/gtoxlili/candlewick/releases/latest)から入手してください。macOS は Apple シリコン搭載の macOS 15 以降に対応し、署名・公証済みの `.dmg` から「アプリケーション」へドラッグします。Windows 10 / 11 x64 は `x64-setup.exe` を実行します。Windows 版は現在 Authenticode 未署名のため、初回起動時に SmartScreen の確認が出る場合があります。ウインドウをすべて閉じてもバーに常駐します。

ショートカット操作、価格アラート、取引時間、[データと口座](docs/guide.ja.md#データと口座)、[ソースからのプレビュー起動](docs/guide.ja.md#ソースから起動する)、ローカル AI アシスタント連携は[ユーザーガイド](docs/guide.ja.md)をご覧ください。設計・実装資料は [`docs/`](docs/) に中国語で収録しています。

---

[GPL-3.0](LICENSE) · Candlewick は各配信元から独立したアプリです。相場とサンプル資産は参考情報です。
