<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-id-dark.svg">
    <img src="../assets/readme/banner-id-light.svg" alt="Vitral — Ponsel, tablet, atau browser apa pun menjadi layar tambahan untuk PC Anda" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <b>Bahasa Indonesia</b> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  Bebas dan sumber terbuka. Tidak ada yang perlu dipasang di perangkat.<br>
  <sub>Ini terjemahan dari <a href="../../README.md">README berbahasa Inggris</a>; jika berbeda, yang berlaku versi bahasa Inggris.</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="Lisensi: AGPL-3.0" height="28"></a>
  <a href="#unduh"><img src="../assets/readme/badge-platforms.svg" alt="PC: Windows dan Linux" height="28"></a>
  <a href="#cara-kerja"><img src="../assets/readme/badge-receiver.svg" alt="Layar: browser apa pun" height="28"></a>
  <a href="https://vitral.sh/id/"><img src="../assets/readme/badge-languages.svg" alt="18 bahasa" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/id/">Situs web</a> ·
  <a href="#unduh">Unduh</a> ·
  <a href="../overview.md">Dokumentasi</a> ·
  <a href="#dukung-vitral">Dukung</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-id.svg" alt="Traktir kami kopi" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Desktop Linux dan ponsel berdampingan: jendela terminal diseret keluar dari monitor dan mendarat di ponsel, teksnya tetap tajam" width="880">
  <br><sub>Rekaman nyata: sebuah jendela berpindah dari desktop Linux ke ponsel yang membuka sebuah halaman.</sub>
</p>

## Apa itu Vitral

Vitral adalah perangkat lunak bebas dan sumber terbuka yang mengubah ponsel, tablet, iPad,
laptop lama, atau browser apa pun menjadi monitor kedua untuk PC Windows atau Linux, lewat
Wi-Fi atau kabel USB-C. Perangkat tidak memasang apa pun: cukup memindai kode QR dan membuka
sebuah halaman. Setiap perangkat bisa memperluas desktop atau menduplikatnya, beberapa
sekaligus, dengan sentuhan, keyboard, dan suara. Teks tiba piksel demi
piksel, hanya bagian yang bergerak yang dikirim sebagai video, dan koneksinya terenkripsi
ujung ke ujung, tanpa akun dan tanpa cloud.

## Unduh

| Komputer | Paket |
|---|---|
| **Windows** 10 dan 11, x86-64 | `.zip`: ekstrak lalu buka `vitral.exe` |
| **Linux** dengan GNOME, KDE Plasma, Sway, atau Hyprland, x86-64 | `.tar.gz`: ekstrak lalu jalankan `vitral` |
| **Raspberry Pi** 4 dan 5 | [Panduan (bahasa Inggris)](../raspberry-pi.md) |

Tersedia di **[vitral.sh](https://vitral.sh/id/#download)** atau di
[halaman rilis](https://github.com/mirrolabs/vitral/releases). Mac bisa menjadi layar, lewat
browsernya.

## Tiga langkah

1. **Buka Vitral** di PC Anda.
2. **Pindai kode QR** yang ditampilkannya dengan ponsel atau tablet. Halaman terbuka di browsernya.
3. **Selesai.** Satu layar lagi: seret jendela ke sana, ketuk dan ketik di sana.

## Fitur

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-id-still.svg">
    <img src="../assets/readme/features-id.svg" alt="12 fitur Vitral, satu per satu: Beberapa layar sekaligus; Teks persis per piksel; Video hanya di bagian yang bergerak; Perluas atau duplikat; Sentuh dan keyboard; Suara; Wi-Fi atau USB-C; Enkripsi pascakuantum; Tanpa akun, tanpa cloud; 18 bahasa; Windows dan Linux; Browser apa pun" width="640">
  </picture>
</p>

<details>
<summary>Semua 12 fitur</summary>

- **Beberapa layar sekaligus**: Ponsel, tablet, dan laptop, masing-masing monitor tersendiri.
- **Teks persis per piksel**: Lossless, piksel demi piksel.
- **Video hanya di bagian yang bergerak**: Pakai GPU; sisanya persis.
- **Perluas atau duplikat**: Layar sendiri atau salinannya.
- **Sentuh dan keyboard**: Ketuk, gulir, dan ketik.
- **Suara**: Audio PC di perangkat.
- **Wi-Fi atau USB-C**: Atau kabel, agar lebih stabil.
- **Enkripsi pascakuantum**: Noise, ML-KEM-768 + X25519. Berpasangan; selalu terenkripsi.
- **Tanpa akun, tanpa cloud**: Langsung dari PC ke perangkat.
- **18 bahasa**: Memakai bahasa Anda.
- **Windows dan Linux**: Windows 10 dan 11, serta desktop Linux utama.
- **Browser apa pun**: Android, iOS, laptop, dan TV.

</details>

## Cara kerja

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-id-still.svg">
    <img src="../assets/readme/how-id.svg" alt="Tangkapan layar (di PC) → Apa yang berubah? tidak ada: Tidak ada yang dikirim; teks, area diam: Ubin persis (tanpa kehilangan); area bergerak: Ubin video (codec sistem) → Koneksi terenkripsi (WebTransport · WebSocket) → Wi-Fi atau USB-C → Penerima di browser (WebAssembly) → Canvas (di perangkat)" width="440">
  </picture>
</p>

PC merekam layarnya dan memotongnya menjadi ubin berukuran 32 kali 32 piksel. Ubin yang terus
berubah dikirim sebagai video melalui codec milik sistem itu sendiri; semua yang lain dikirim
persis dan disimpan di perangkat, sehingga jendela yang dipindah cukup disalin di sana, tidak
dikirim ulang. Koneksinya terenkripsi ujung ke ujung, dan penerimanya adalah Rust yang
dikompilasi ke WebAssembly, menggambar di sebuah canvas.

Koneksinya memakai Noise dengan pertukaran kunci hibrida pascakuantum (ML-KEM-768 + X25519),
sehingga kuncinya bergantung pada keduanya. Ini melindungi pertukaran kunci dari serangan
“kumpulkan sekarang, dekripsi nanti”: lalu lintas yang direkam hari ini tidak dapat didekripsi
kelak oleh komputer kuantum yang hanya membobol X25519. Detail di [SECURITY.md](../../SECURITY.md#how-vitral-protects-you).

Protokolnya terbuka dan didokumentasikan di [`spec/`](../../spec/protocol-v0.md): siapa pun
bisa menulis pengirim atau penerima sendiri.

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="Sebuah jendela bergerak di atas kisi ubin 32 kali 32 piksel: ubin yang dilewatinya menyala sebagai video, dan setelah jendela berhenti, ubin kembali persis" width="880">
</p>

Vitral juga merupakan mesin yang bisa disematkan:
[`vitral-engine`](../../crates/vitral-engine), [`vitral-proto`](../../crates/vitral-proto),
dan [`vitral-web`](../../crates/vitral-web), dengan protokol terbuka yang didokumentasikan
di [`spec/`](../../spec).

Selengkapnya (bahasa Inggris): [ikhtisar](../overview.md) · [arsitektur](../architecture.md) ·
[video](../video.md) · [audio](../audio.md) · [USB](../usb.md) ·
[keamanan](../security.md) · [protokol](../../spec/protocol-v0.md)

<details>
<summary><b>Membangun dari kode sumber</b></summary>

<br>

Anda memerlukan toolchain Rust stabil yang baru. Di Linux, juga `libxkbcommon-dev`,
`libpipewire-0.3-dev`, `clang`, `libgstreamer1.0-dev`,
`libgstreamer-plugins-base1.0-dev`, `libasound2-dev`, `libgbm-dev`,
`libwayland-dev`, dan `libxcb1-dev`.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

Setiap bagian sendiri-sendiri, dari terminal: [docs/overview.md](../overview.md#running-from-source).
Pengujian, fuzzing, dan pengujian antarmesin: [docs/testing.md](../testing.md).

</details>

<details>
<summary><b>Pertanyaan</b></summary>

<br>

**Apakah saya perlu memasang sesuatu di ponsel atau tablet?**
Tidak. Hanya PC yang menjalankan Vitral; perangkat membuka sebuah halaman saat memindai kode QR.

**Komputer apa saja yang bisa berbagi layarnya?**
Windows 10 dan 11, serta Linux dengan GNOME, KDE Plasma, Sway, Hyprland, atau Raspberry Pi OS. Mac bisa
menjadi layar, lewat browsernya.

**Apakah layar saya lewat server?**
Tidak. Layar dikirim terenkripsi, langsung lewat jaringan lokal Anda atau kabel USB.

**Apakah perlu colokan HDMI dummy?**
Tidak. Di Windows, driver layar milik Vitral sendiri yang menambahkan layar; di Linux,
desktop yang menambahkannya (GNOME, KDE Plasma 6, Sway, atau Hyprland, dalam sesi Wayland).

**Bagaimana dengan tablet kecil di samping monitor beresolusi tinggi?**
Layar setiap perangkat punya skalanya sendiri: bawaannya 175 % di tablet dan 150 % di
ponsel, dari 100 hingga 250 % di aplikasi, jika desktop mengizinkannya.

**Apakah gratis?**
Ya. Vitral bersumber terbuka di bawah AGPL-3.0, dan tersedia lisensi komersial untuk produk
tertutup.

</details>

## Untuk pengembang dan agen AI

Vitral adalah layar jarak jauh berlatensi rendah untuk browser, ditulis dalam Rust: gambar
dikirim lewat WebTransport atau WebSocket ke penerima WebAssembly, atau ke program Anda
sendiri. Teks tiba persis per piksel, bisa dibaca manusia maupun model visi; hanya area yang
berubah yang dikirim, dan video hanya di bagian yang bergerak. Input (penunjuk, keyboard,
sentuhan) dikirim balik dan disuntikkan ke desktop, dan protokolnya terbuka
([`spec/`](../../spec)). Cocok untuk agen computer use yang melihat dan mengendalikan
desktop, sandbox, desktop cloud, kios, dan perangkat OEM. Crate, contoh headless, dan
penyiapan sandbox ada di [docs/embedding.md](../embedding.md) (bahasa Inggris).

## Dukung Vitral

Vitral gratis, tanpa iklan, akun, atau pelacakan. Jika bermanfaat bagi Anda, Anda bisa mentraktir kami kopi.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-id.svg" alt="Traktir kami kopi" height="52"></a>
</p>

## Berkontribusi

Kontribusi dipersilakan. Baca dulu [CONTRIBUTING.md](../../CONTRIBUTING.md) (bahasa
Inggris): isinya alur kerja, standar kode, dan aturan asal-usul. Berkontribusi berarti
menerima [Contributor License Agreement](../../CLA.md) (bahasa Inggris), cukup sekali,
dengan sebuah komentar di pull request pertama Anda. Masalah keamanan dilaporkan lewat
[SECURITY.md](../../SECURITY.md), bukan lewat issue publik.

## Lisensi

Kodenya adalah perangkat lunak bebas di bawah
[AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt); spesifikasi dan dokumentasinya di bawah
[CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt). "Vitral" dan logonya adalah merek dagang
Mirrolabs ([TRADEMARKS.md](../../TRADEMARKS.md)).

## Lisensi komersial

Vitral gratis di bawah AGPL-3.0. Perusahaan yang ingin memakai mesin, implementasi protokol,
atau penerima browsernya dalam produk proprietary, layanan SaaS atau cloud, platform agen AI
dan computer use, atau perangkat OEM, tanpa kewajiban AGPL, bisa mendapatkan lisensi
komersial. Rinciannya di [LICENSING.md](../../LICENSING.md#commercial-licensing) (bahasa
Inggris); kontak: [hola@mirrolabs.com](mailto:hola@mirrolabs.com).
