// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const ja: GuidesCopy = {
  kicker: 'ガイド',
  title: 'ステップごとのガイド。',
  steps: '手順',
  faq: 'よくある質問',
  more: 'ほかのガイド',
  download: 'Vitral をダウンロード',
  home: 'Vitral',
  windows: {
    nav: 'Windows のサブモニター',
    title: 'タブレットを Windows 10/11 のサブモニターに — Vitral',
    description: 'タブレット、スマホ、iPad を Windows 10・11 のサブモニターにする方法。Vitral をインストールし、QR コードを読み取り、Wi-Fi か USB-C で画面を拡張します。',
    h1: 'Windows でタブレットやスマホをサブモニターにする',
    lead: 'Vitral は、タブレット、スマホ、iPad、ノートパソコンを Windows 10 または 11 の PC にもう一台のモニターとして追加します。接続は Wi-Fi か USB-C ケーブルです。端末に必要なのはブラウザーだけで、何もインストールしません。',
    steps: [
      { title: 'PC に Vitral をインストール', text: 'PowerShell でワンコマンドのインストーラーを実行するか、.zip をダウンロードして展開し、vitral.exe を開きます。管理者権限は不要です。画面の拡張とファイアウォールの許可には、一度だけ管理者権限が必要です。' },
      { title: 'Windows の警告が出たら許可', text: 'このベータ版はまだ署名されていません。「Windows によって PC が保護されました」と表示されたら、「詳細情報」、次に「実行」をクリックします。' },
      { title: '端末をつなぐ', text: 'タブレットやスマホを PC と同じ Wi-Fi につなぐか、USB-C ケーブルで接続します。' },
      { title: 'QR コードを読み取る', text: 'Vitral でデスクトップの拡張かミラーリングを選び、端末で QR コードを読み取ります。画面が端末のブラウザーで開きます。' },
      { title: 'モニターとして使う', text: 'Windows からはモニターが一台増えて見えます。ウィンドウをドラッグし、端末でタップや入力ができます。同じ手順で、さらに端末を追加できます。' },
    ],
    faq: [
      { q: 'Windows 10 でも使えますか？', a: '使えます。Vitral は x86-64 の PC の Windows 10 と Windows 11 で動作し、どちらでもタブレットやスマホをサブモニターにできます。' },
      { q: 'Windows ではモニターを何台追加できますか？', a: 'Vitral では、1 台の Windows PC に複数の端末を同時にモニターとして追加でき、それぞれが独立した画面になります。何台まで滑らかに動くかは、PC と Wi-Fi によります。' },
      { q: 'Vitral を開くと Windows が警告するのはなぜですか？', a: 'Vitral のこのベータ版はまだ署名されていないため、Windows が発行元を認識できません。コードは公開されており、各ダウンロードは公開されている SHA-256 で確認できます。' },
    ],
  },
  linux: {
    nav: 'Linux のサブモニター',
    title: 'Linux のサブモニター：GNOME・KDE Plasma・Sway・Hyprland — Vitral',
    description: 'GNOME、KDE Plasma、Sway、Hyprland の Linux で、タブレット、スマホ、ノートパソコンを Wi-Fi か USB-C でサブモニターにする方法。無料・オープンソース、root 不要。',
    h1: 'Linux でタブレットやスマホをサブモニターにする',
    lead: 'Vitral は、タブレット、スマホ、ノートパソコンを GNOME、KDE Plasma、Sway、Hyprland、Raspberry Pi OS の Linux デスクトップにもう一台のモニターとして追加します。ユーザー空間で動作し、カーネルモジュールも root も不要です。',
    steps: [
      { title: 'Vitral をインストール', text: 'ターミナルでワンコマンドのインストーラーを実行するか、.tar.gz をダウンロードして展開し、vitral を実行します。自分のユーザーにだけインストールされます。' },
      { title: 'デスクトップ環境を確認', text: 'x86-64 の PC の GNOME、KDE Plasma、Sway、Hyprland と、Raspberry Pi 4・5 の Raspberry Pi OS に対応しています。' },
      { title: '端末をつなぐ', text: 'タブレットやスマホをコンピューターと同じ Wi-Fi につなぐか、USB-C ケーブルで接続します。' },
      { title: 'QR コードを読み取る', text: 'Vitral を開き、拡張かミラーリングを選んで、端末で QR コードを読み取ります。画面が端末のブラウザーで開きます。' },
      { title: 'ウィンドウを移す', text: '端末はデスクトップのモニターの一台になります。ほかのモニターと同じようにウィンドウを移し、タップや入力ができます。' },
    ],
    faq: [
      { q: 'Vitral は Wayland で動きますか？', a: '動きます。Vitral は Wayland の GNOME、KDE Plasma、Sway、Hyprland で動作します。GNOME では PipeWire、Sway と Hyprland では screencopy で画面を取り込みます。' },
      { q: 'root やカーネルモジュールは必要ですか？', a: '不要です。Vitral はユーザー空間だけで動作し、カーネルモジュールも root も使いません。インストーラーは自分のユーザーのフォルダーに配置します。' },
      { q: 'Raspberry Pi をコンピューターや画面にできますか？', a: 'どちらもできます。Raspberry Pi OS の Raspberry Pi 4・5 は Vitral で自分のデスクトップを共有でき、Chromium の入った Raspberry Pi はほかのコンピューターの画面になれます。' },
    ],
  },
  wireless: {
    nav: 'ワイヤレス サブディスプレイ',
    title: 'Wi-Fi・USB-C でワイヤレス サブディスプレイ — Vitral',
    description: 'PC の画面を Wi-Fi でケーブルなしにタブレットやスマホへ拡張・ミラーリング。より安定した接続には USB-C。暗号化、無料、インストール不要。',
    h1: 'Wi-Fi でワイヤレスのサブディスプレイ',
    lead: 'Vitral は、Windows または Linux の PC の画面をローカルの Wi-Fi 経由でタブレット、スマホ、ノートパソコンに拡張またはミラーリングします。ケーブルは不要で、端末には何もインストールしません。より安定した接続には USB-C ケーブルも使えます。',
    steps: [
      { title: 'PC に Vitral をインストール', text: 'Windows 10・11、または GNOME、KDE Plasma、Sway、Hyprland の Linux に、ワンコマンドのインストーラーかダウンロードでインストールします。' },
      { title: '同じ Wi-Fi につなぐ', text: 'PC と端末を同じローカルネットワークにつなぎます。画面は暗号化されて両者の間を直接流れ、サーバーは経由しません。' },
      { title: 'QR コードを読み取る', text: 'Vitral が表示する QR コードを端末で読み取ります。ブラウザーで画面が開き、拡張かミラーリングで表示されます。' },
      { title: '音を聞き、タッチで操作', text: 'PC の音が端末で鳴り、端末でタップ、スクロール、入力ができます。' },
      { title: 'または USB-C ケーブル', text: 'より安定した接続には、端末を USB-C ケーブルでつなぎ、端末の USB テザリングをオンにします。Vitral は Wi-Fi の代わりにケーブルを使います。' },
    ],
    faq: [
      { q: 'ワイヤレス接続は安全ですか？', a: '安全です。Vitral は ML-KEM-768 と X25519 で通信をエンドツーエンド暗号化し、端末は接続前にペアリングします。暗号化しないモードはありません。' },
      { q: 'Wi-Fi ではなく USB-C ケーブルを使う理由は？', a: 'USB-C ケーブルは Wi-Fi より速く安定しています。ほかの端末と共有せず、データが失われません。Vitral はケーブルを自動で認識し、専用ドライバーも不要です。' },
      { q: '画面を拡張せずにミラーリングできますか？', a: 'できます。Vitral では端末ごとに、デスクトップを拡張する独立した画面か、PC にある画面のコピーを選べます。' },
    ],
  },
};

export default ja;
