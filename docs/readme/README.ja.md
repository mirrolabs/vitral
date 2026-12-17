<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-ja-dark.svg">
    <img src="../assets/readme/banner-ja-light.svg" alt="Vitral — スマホも、タブレットも、ブラウザも、PC のもうひとつの画面に" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <b>日本語</b> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  無料のオープンソース。デバイス側のインストールは不要です。<br>
  <sub>これは<a href="../../README.md">英語の README</a>の翻訳です。内容が異なる場合は英語版が優先されます。</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="ライセンス：AGPL-3.0" height="28"></a>
  <a href="#ダウンロード"><img src="../assets/readme/badge-platforms.svg" alt="PC：Windows と Linux" height="28"></a>
  <a href="#しくみ"><img src="../assets/readme/badge-receiver.svg" alt="画面：あらゆるブラウザ" height="28"></a>
  <a href="https://vitral.sh/ja/"><img src="../assets/readme/badge-languages.svg" alt="18 言語" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/ja/">ウェブサイト</a> ·
  <a href="#ダウンロード">ダウンロード</a> ·
  <a href="../overview.md">ドキュメント</a> ·
  <a href="#vitral-を支援する">支援する</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-ja.svg" alt="コーヒーをおごる" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Linux デスクトップとスマホを並べた様子：ターミナルのウィンドウがモニターから出てスマホに移り、文字はくっきりしたまま" width="880">
  <br><sub>実際の録画：ページを開いたスマホへ、Linux デスクトップからウィンドウが移ります。</sub>
</p>

## Vitral とは

Vitral は、スマホ、タブレット、iPad、古いノート PC、どんなブラウザでも、Windows や Linux の PC のセカンドモニターにする、自由でオープンソースのソフトウェアです。つなぎ方は Wi-Fi か USB-C ケーブル。デバイスには何もインストールせず、QR コードを読み取ってページを開くだけです。各デバイスはデスクトップを拡張することも複製することもでき、複数台を同時に使えます。タッチ、キーボード、サウンドにも対応しています。文字はピクセル単位で届き、動いている部分だけが映像として送られます。接続はエンドツーエンドで暗号化され、アカウントもクラウドも不要です。

## ダウンロード

| PC | パッケージ |
|---|---|
| **Windows** 10 と 11、x86-64 | `.zip`：展開して `vitral.exe` を開く |
| **Linux**（GNOME、KDE Plasma、Sway、Hyprland）、x86-64 | `.tar.gz`：展開して `vitral` を実行 |
| **Raspberry Pi** 4 と 5 | [ガイド（英語）](../raspberry-pi.md) |

**[vitral.sh](https://vitral.sh/ja/#download)** または [リリースページ](https://github.com/mirrolabs/vitral/releases)から入手できます。Mac はブラウザで画面として使えます。

## 3 ステップで使う

1. PC で **Vitral を開きます**。
2. 表示された **QR コードを**スマホやタブレットで**読み取ります**。ブラウザでページが開きます。
3. **完了。** 画面がひとつ増えました。ウィンドウをドラッグして移し、タップや入力もできます。

## 機能

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-ja-still.svg">
    <img src="../assets/readme/features-ja.svg" alt="Vitral の 12 の機能を順番に: 複数の画面を同時に; ピクセル単位で正確な文字; 映像は動くところだけ; 拡張またはミラー; タッチとキーボード; サウンド; Wi-Fi または USB-C; 耐量子暗号; アカウント不要、クラウドなし; 18 言語; Windows と Linux; あらゆるブラウザ" width="640">
  </picture>
</p>

<details>
<summary>12 の機能すべて</summary>

- **複数の画面を同時に**：スマホ、タブレット、ノート PC をそれぞれ独立したモニターに。
- **ピクセル単位で正確な文字**：ロスレス、ピクセル単位で正確。
- **映像は動くところだけ**：GPU で映像化、他は正確。
- **拡張またはミラー**：専用の画面か、そのコピー。
- **タッチとキーボード**：タップ、スクロール、入力。
- **サウンド**：PC の音をデバイスで再生。
- **Wi-Fi または USB-C**：安定させるならケーブルで。
- **耐量子暗号**：Noise と ML-KEM-768 + X25519。最初にペアリング。常に暗号化。
- **アカウント不要、クラウドなし**：PC からデバイスへ直接。
- **18 言語**：あなたの言語で表示。
- **Windows と Linux**：Windows 10 と 11、主要な Linux デスクトップ。
- **あらゆるブラウザ**：Android、iOS、PC、テレビ。

</details>

## しくみ

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-ja-still.svg">
    <img src="../assets/readme/how-ja.svg" alt="画面キャプチャ (PC の) → 何が変わった？ 変化なし: 何も送らない; 文字・静止部分: 正確なタイル (ロスレス); 動いている部分: 映像タイル (システムのコーデック) → 暗号化された接続 (WebTransport · WebSocket) → Wi-Fi または USB-C → ブラウザのレシーバー (WebAssembly) → Canvas (デバイスの)" width="440">
  </picture>
</p>

PC は画面を録画し、32×32 ピクセルのタイルに分けます。変化し続けるタイルはシステム標準のコーデックで映像として送られ、それ以外は正確なまま送られてデバイスに保持されます。そのため、動いたウィンドウは送り直さずにデバイス上でコピーされます。接続はエンドツーエンドで暗号化され、レシーバーは WebAssembly にコンパイルされた Rust で、canvas に描画します。

接続には Noise を使い、ML-KEM-768 と X25519 を組み合わせたハイブリッドな耐量子鍵交換で、鍵は両方に依存します。これにより鍵交換は「今収集して後で解読する」攻撃から守られます。今日記録された通信は、X25519 だけを破る量子コンピューターが将来現れても解読できません。詳しくは [SECURITY.md](../../SECURITY.md#how-vitral-protects-you) をご覧ください。

プロトコルはオープンで、[`spec/`](../../spec/protocol-v0.md) に仕様があります。誰でも独自の送信側や受信側を作れます。

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="32×32 ピクセルのタイルの上をウィンドウが動きます。通過したタイルは映像として光り、止まると正確な表示に戻ります" width="880">
</p>

Vitral は組み込んで使えるエンジンでもあります：[`vitral-engine`](../../crates/vitral-engine)、[`vitral-proto`](../../crates/vitral-proto)、[`vitral-web`](../../crates/vitral-web)。オープンなプロトコルは [`spec/`](../../spec) に文書化されています。

詳しくは（英語）: [概要](../overview.md) ·
[アーキテクチャ](../architecture.md) ·
[映像](../video.md) ·
[音声](../audio.md) ·
[USB](../usb.md) ·
[セキュリティ](../security.md) ·
[プロトコル](../../spec/protocol-v0.md)

<details>
<summary><b>ソースからビルド</b></summary>

<br>

最近の安定版 Rust ツールチェーンが必要です。Linux ではさらに `libxkbcommon-dev`、 `libpipewire-0.3-dev`、`clang`、`libgstreamer1.0-dev`、 `libgstreamer-plugins-base1.0-dev`、`libasound2-dev`、`libgbm-dev`、`libwayland-dev`、`libxcb1-dev` が必要です。

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

各部分をターミナルから個別に動かす方法：[docs/overview.md](../overview.md#running-from-source)。テスト、ファジング、複数マシンでのテスト：[docs/testing.md](../testing.md)。

</details>

<details>
<summary><b>よくある質問</b></summary>

<br>

**スマホやタブレットに何かインストールする必要はありますか？** いいえ。Vitral を動かすのは PC だけです。デバイスは QR コードを読み取るとページを開きます。

**画面を共有できるパソコンは？** Windows 10 と 11、そして GNOME、KDE Plasma、Sway、Hyprland、Raspberry Pi OS の Linux です。Mac はブラウザで画面として使えます。

**画面はサーバーを経由しますか？** いいえ。暗号化されたまま、ローカルネットワークか USB ケーブルで直接届きます。

**ダミー HDMI プラグは必要ですか？** いいえ。Windows では Vitral 独自のディスプレイドライバーが画面を追加し、Linux ではデスクトップが追加します（Wayland セッションの GNOME、KDE Plasma 6、Sway、Hyprland）。

**高解像度モニターの横に小さなタブレットを置く場合は？** 各デバイスの画面には個別の拡大率があります。既定ではタブレットで 175 %、スマホで 150 %、アプリで 100〜250 % に変更できます（デスクトップが対応している場合）。

**無料ですか？** はい。Vitral は AGPL-3.0 のオープンソースで、クローズドな製品向けには商用ライセンスがあります。

</details>

## 開発者と AI エージェントのために

Vitral は、Rust で書かれたブラウザ向けの低遅延リモートディスプレイです。画面は WebTransport か WebSocket で、WebAssembly のレシーバーか自作のプログラムに届きます。文字はピクセル単位で正確に届き、人にもビジョンモデルにも読めます。送るのは変化した領域だけで、映像を使うのは動いている部分だけです。入力（ポインター、キーボード、タッチ）は逆向きに送られてデスクトップに注入され、プロトコルはオープンです（[`spec/`](../../spec)）。デスクトップを見て操作する computer-use エージェント、サンドボックス、クラウドデスクトップ、キオスク、OEM デバイスに向いています。crate、headless の例、サンドボックスの構成は [docs/embedding.md](../embedding.md)（英語）にあります。

## Vitral を支援する

Vitral は無料で、広告もアカウントもトラッキングもありません。役に立ったら、コーヒー 1 杯で応援していただけます。

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-ja.svg" alt="コーヒーをおごる" height="52"></a>
</p>

## コントリビュート

コントリビューションを歓迎します。まず [CONTRIBUTING.md](../../CONTRIBUTING.md)（英語）を読んでください。作業の流れ、コーディング規約、出所に関するルールを説明しています。コントリビュートには[コントリビューターライセンス契約](../../CLA.md)（英語）への同意が必要で、最初のプルリクエストにコメントを 1 回書くだけで済みます。セキュリティの問題は公開 issue ではなく [SECURITY.md](../../SECURITY.md) の手順で報告してください。

## ライセンス

コードは [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt) のフリーソフトウェアで、仕様とドキュメントは [CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt) です。「Vitral」とそのロゴは Mirrolabs の商標です（[TRADEMARKS.md](../../TRADEMARKS.md)）。

## 商用ライセンス

Vitral は AGPL-3.0 のもとで無料です。エンジン、プロトコル実装、ブラウザ用レシーバーを、プロプライエタリ製品、SaaS やクラウドサービス、AI エージェントや computer use のプラットフォーム、OEM デバイスで AGPL の義務なしに使いたい企業は、商用ライセンスを取得できます。詳しくは [LICENSING.md](../../LICENSING.md#commercial-licensing)（英語）を、連絡先は [hola@mirrolabs.com](mailto:hola@mirrolabs.com) です。
