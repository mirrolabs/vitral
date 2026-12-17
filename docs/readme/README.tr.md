<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-tr-dark.svg">
    <img src="../assets/readme/banner-tr-light.svg" alt="Vitral — Her telefon, tablet veya tarayıcı bilgisayarınız için bir ekran daha olur" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <b>Türkçe</b> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  Özgür ve açık kaynak. Cihaza hiçbir şey kurulmaz.<br>
  <sub>Bu, <a href="../../README.md">İngilizce README</a> dosyasının çevirisidir; aralarında fark varsa İngilizcesi geçerlidir.</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="Lisans: AGPL-3.0" height="28"></a>
  <a href="#vitrali-indirin"><img src="../assets/readme/badge-platforms.svg" alt="Bilgisayar: Windows ve Linux" height="28"></a>
  <a href="#nasıl-çalışır"><img src="../assets/readme/badge-receiver.svg" alt="Ekran: her tarayıcı" height="28"></a>
  <a href="https://vitral.sh/tr/"><img src="../assets/readme/badge-languages.svg" alt="18 dil" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/tr/">Web sitesi</a> ·
  <a href="#vitrali-indirin">İndir</a> ·
  <a href="../overview.md">Belgeler</a> ·
  <a href="#vitrali-destekleyin">Destek olun</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-tr.svg" alt="Bize bir kahve ısmarlayın" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Yan yana bir Linux masaüstü ve bir telefon: bir terminal penceresi monitörden sürüklenip telefona geçiyor, yazısı net" width="880">
  <br><sub>Gerçek bir kayıt: bir pencere, Linux masaüstünden bir sayfa açmış telefona geçiyor.</sub>
</p>

## Nedir

Vitral; bir telefonu, tableti, iPad’i, eski bir dizüstü bilgisayarı ya da herhangi bir
tarayıcıyı Windows veya Linux bir bilgisayar için ikinci monitöre dönüştüren özgür ve açık
kaynaklı bir yazılımdır; Wi-Fi veya USB-C kablosuyla çalışır. Cihaza hiçbir şey kurulmaz:
cihaz bir QR kodu tarar ve bir sayfa açar. Her cihaz masaüstünü genişletebilir veya
yansıtabilir; aynı anda birkaç cihaz kullanılabilir, dokunma, klavye
ve sesle birlikte. Metin piksel piksel ulaşır, yalnızca hareket eden kısımlar video olarak
gider ve bağlantı uçtan uca şifrelidir; hesap da bulut da yoktur.

## Vitral'i indirin

| Bilgisayar | Paket |
|---|---|
| **Windows** 10 ve 11, x86-64 | `.zip`: arşivden çıkarın ve `vitral.exe` dosyasını açın |
| GNOME, KDE Plasma, Sway veya Hyprland’li **Linux**, x86-64 | `.tar.gz`: arşivden çıkarın ve `vitral` komutunu çalıştırın |
| **Raspberry Pi** 4 ve 5 | [Kılavuz (İngilizce)](../raspberry-pi.md) |

**[vitral.sh](https://vitral.sh/tr/#download)** adresinden veya
[sürümler sayfasından](https://github.com/mirrolabs/vitral/releases) indirebilirsiniz. Bir Mac,
tarayıcısında ekran olarak çalışır.

## Üç adımda kullanın

1. Bilgisayarınızda **Vitral’i açın**.
2. Gösterdiği **QR kodu** telefon veya tabletle **tarayın**. Sayfa cihazın tarayıcısında açılır.
3. **Hazır.** Artık bir ekranınız daha var: pencereleri üzerine sürükleyin, dokunun ve yazın.

## Özellikler

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-tr-still.svg">
    <img src="../assets/readme/features-tr.svg" alt="Vitral’in 12 özelliği, birbiri ardına: Aynı anda birden çok ekran; Piksel piksel birebir metin; Yalnızca hareket eden yerde video; Genişletme veya kopyalama; Dokunma ve klavye; Ses; Wi-Fi veya USB-C; Kuantum sonrası şifreleme; Hesap yok, bulut yok; 18 dil; Windows ve Linux; Her tarayıcı" width="640">
  </picture>
</p>

<details>
<summary>12 özelliğin tümü</summary>

- **Aynı anda birden çok ekran**: Telefon, tablet ve dizüstü, her biri ayrı bir monitör.
- **Piksel piksel birebir metin**: Kayıpsız, piksel piksel.
- **Yalnızca hareket eden yerde video**: GPU’da; gerisi birebir kalır.
- **Genişletme veya kopyalama**: Kendi ekranı ya da kopyası.
- **Dokunma ve klavye**: Dokunun, kaydırın ve yazın.
- **Ses**: Bilgisayarınızın sesi cihazda.
- **Wi-Fi veya USB-C**: Ya da kablo, daha kararlı.
- **Kuantum sonrası şifreleme**: Noise, ML-KEM-768 + X25519. Önce eşleşme; her zaman şifreli.
- **Hesap yok, bulut yok**: Doğrudan bilgisayardan cihaza.
- **18 dil**: Sizin dilinizi konuşurlar.
- **Windows ve Linux**: Windows 10 ve 11 ile başlıca Linux masaüstleri.
- **Her tarayıcı**: Android, iOS, dizüstü, TV.

</details>

## Nasıl çalışır

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-tr-still.svg">
    <img src="../assets/readme/how-tr.svg" alt="Ekran yakalama (bilgisayarda) → Ne değişti? hiçbir şey: Hiçbir şey gönderilmez; metin, duran alanlar: Birebir karolar (kayıpsız); hareketli alanlar: Video karoları (sistem kodeki) → Şifreli bağlantı (WebTransport · WebSocket) → Wi-Fi veya USB-C → Tarayıcıdaki alıcı (WebAssembly) → Canvas (cihazda)" width="440">
  </picture>
</p>

Bilgisayar ekranını kaydeder ve 32’ye 32 piksellik karolara böler. Sürekli değişen karolar
sistemin kendi kodekleriyle video olarak gider; geri kalan her şey birebir gönderilir ve
cihazda saklanır, böylece taşınan bir pencere yeniden gönderilmek yerine orada kopyalanır.
Bağlantı uçtan uca şifrelidir ve alıcı, WebAssembly’ye derlenmiş, bir canvas üzerine çizen
Rust kodudur.

Bağlantı, hibrit kuantum sonrası anahtar değişimiyle (ML-KEM-768 + X25519) Noise kullanır;
anahtarlar ikisine birden bağlıdır. Bu, anahtar değişimini “şimdi topla, sonra çöz”
saldırılarına karşı korur: bugün kaydedilen trafik, ileride yalnızca X25519’u kıran bir
kuantum bilgisayarla çözülemez. Ayrıntılar: [SECURITY.md](../../SECURITY.md#how-vitral-protects-you).

Protokol açıktır ve [`spec/`](../../spec/protocol-v0.md) içinde belgelenmiştir: herkes kendi
göndericisini veya alıcısını yazabilir.

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="Bir pencere 32’ye 32 piksellik karolardan oluşan bir ızgara üzerinde hareket ediyor: üzerinden geçtiği karolar video olarak yanıyor ve durduğunda yeniden birebir oluyor" width="880">
</p>

Vitral aynı zamanda gömülebilir bir motordur: [`vitral-engine`](../../crates/vitral-engine),
[`vitral-proto`](../../crates/vitral-proto) ve [`vitral-web`](../../crates/vitral-web); açık
protokol [`spec/`](../../spec) içinde belgelenmiştir.

Daha fazlası (İngilizce): [genel bakış](../overview.md) · [mimari](../architecture.md) ·
[video](../video.md) · [ses](../audio.md) · [USB](../usb.md) ·
[güvenlik](../security.md) · [protokol](../../spec/protocol-v0.md)

<details>
<summary><b>Kaynak koddan derleme</b></summary>

<br>

Güncel, kararlı bir Rust araç zinciri gerekir. Linux’ta ayrıca `libxkbcommon-dev`,
`libpipewire-0.3-dev`, `clang`, `libgstreamer1.0-dev`,
`libgstreamer-plugins-base1.0-dev`, `libasound2-dev`, `libgbm-dev`,
`libwayland-dev` ve `libxcb1-dev`.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

Her parça ayrı ayrı, terminalden: [docs/overview.md](../overview.md#running-from-source).
Testler, fuzzing ve makineler arası testler: [docs/testing.md](../testing.md).

</details>

<details>
<summary><b>Sorular</b></summary>

<br>

**Telefona veya tablete bir şey kurmam gerekiyor mu?**
Hayır. Vitral’i yalnızca bilgisayar çalıştırır; cihaz QR kodu taradığında bir sayfa açar.

**Hangi bilgisayarlar ekranını paylaşabilir?**
Windows 10 ve 11 ile GNOME, KDE Plasma, Sway, Hyprland veya Raspberry Pi OS’lu Linux. Bir Mac,
tarayıcısında ekran olarak çalışır.

**Ekranım bir sunucudan geçiyor mu?**
Hayır. Şifreli olarak, doğrudan yerel ağınız veya bir USB kablosu üzerinden gider.

**Sahte HDMI fişi (dummy plug) gerekir mi?**
Hayır. Windows’ta ekranları Vitral’in kendi ekran sürücüsü ekler; Linux’ta masaüstü ekler
(bir Wayland oturumunda GNOME, KDE Plasma 6, Sway veya Hyprland).

**Yüksek çözünürlüklü bir monitörün yanında küçük bir tablet ne olacak?**
Her cihazın ekranının kendi ölçeği vardır: varsayılan olarak tablette %175, telefonda %150;
masaüstünün izin verdiği yerde uygulamada %100 ile %250 arası.

**Ücretsiz mi?**
Evet. Vitral AGPL-3.0 altında açık kaynaktır ve kapalı ürünler için ticari lisanslar vardır.

</details>

## Geliştiriciler ve yapay zekâ ajanları için

Vitral, Rust ile yazılmış, tarayıcı için düşük gecikmeli bir uzak ekrandır: görüntü
WebTransport veya WebSocket üzerinden bir WebAssembly alıcısına ya da kendi programınıza
gider. Metin piksel piksel birebir ulaşır; hem insanlar hem görü modelleri okuyabilir.
Yalnızca değişen bölgeler gönderilir, video yalnızca hareket eden yerde kullanılır. Girdi
(işaretçi, klavye, dokunma) geri gider ve masaüstüne aktarılır; protokol açıktır
([`spec/`](../../spec)). Bir masaüstünü izleyip yöneten computer-use ajanlarına,
sandbox’lara, bulut masaüstlerine, kiosklara ve OEM cihazlara uygundur. Crate’ler, headless
bir örnek ve sandbox kurulumu [docs/embedding.md](../embedding.md) içindedir (İngilizce).

## Vitral'i destekleyin

Vitral ücretsizdir; reklam, hesap veya takip yoktur. İşinize yarıyorsa bize bir kahve ısmarlayabilirsiniz.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-tr.svg" alt="Bize bir kahve ısmarlayın" height="52"></a>
</p>

## Katkıda bulunma

Katkılarınızı bekliyoruz. Önce [CONTRIBUTING.md](../../CONTRIBUTING.md) dosyasını
(İngilizce) okuyun: çalışma akışını, kod standartlarını ve köken kurallarını anlatır.
Katkıda bulunmak için [Contributor License Agreement](../../CLA.md) metnini (İngilizce) bir
kez, ilk pull request’inize yazacağınız bir yorumla kabul etmeniz gerekir. Güvenlik
sorunları herkese açık issue’lara değil, [SECURITY.md](../../SECURITY.md) üzerinden
bildirilir.

## Lisans

Kod, [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt) altında özgür yazılımdır; şartname ve
belgeler [CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt) altındadır. “Vitral” ve logosu
Mirrolabs’in ticari markalarıdır ([TRADEMARKS.md](../../TRADEMARKS.md)).

## Ticari lisans

Vitral, AGPL-3.0 altında ücretsizdir. Motorunu, protokol uygulamasını veya tarayıcı
alıcısını tescilli ürünlerde, SaaS ya da bulut hizmetlerinde, yapay zekâ ajanı ve computer
use platformlarında veya OEM cihazlarda AGPL’nin yükümlülükleri olmadan kullanmak isteyen
şirketler ticari lisans alabilir. Ayrıntılar
[LICENSING.md](../../LICENSING.md#commercial-licensing) dosyasındadır (İngilizce); iletişim:
[hola@mirrolabs.com](mailto:hola@mirrolabs.com).
