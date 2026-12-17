<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-pl-dark.svg">
    <img src="../assets/readme/banner-pl-light.svg" alt="Vitral — Każdy telefon, tablet czy przeglądarka staje się kolejnym ekranem twojego komputera" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <b>Polski</b> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  Wolne i otwarte oprogramowanie. Nic do instalowania na urządzeniu.<br>
  <sub>To tłumaczenie <a href="../../README.md">angielskiego README</a>; w razie różnic obowiązuje wersja angielska.</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="Licencja: AGPL-3.0" height="28"></a>
  <a href="#pobieranie"><img src="../assets/readme/badge-platforms.svg" alt="Komputer: Windows i Linux" height="28"></a>
  <a href="#jak-to-działa"><img src="../assets/readme/badge-receiver.svg" alt="Ekran: dowolna przeglądarka" height="28"></a>
  <a href="https://vitral.sh/pl/"><img src="../assets/readme/badge-languages.svg" alt="18 języków" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/pl/">Strona</a> ·
  <a href="#pobieranie">Pobierz</a> ·
  <a href="../overview.md">Dokumentacja</a> ·
  <a href="#wesprzyj-vitral">Wesprzyj</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-pl.svg" alt="Postaw nam kawę" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Pulpit Linuksa i telefon obok siebie: okno terminala zostaje przeciągnięte poza monitor i ląduje na telefonie, z ostrym tekstem" width="880">
  <br><sub>Prawdziwe nagranie: okno przechodzi z pulpitu Linuksa na telefon, który otworzył stronę.</sub>
</p>

## Czym jest

Vitral to wolne i otwarte oprogramowanie, które zamienia telefon, tablet, iPada, stary
laptop lub dowolną przeglądarkę w drugi monitor komputera z Windows lub Linuksem, przez
Wi-Fi albo kabel USB-C. Urządzenie niczego nie instaluje: skanuje kod QR i otwiera stronę.
Każde urządzenie może rozszerzać pulpit albo go powielać, kilka naraz, z
dotykiem, klawiaturą i dźwiękiem. Tekst dociera piksel po pikselu, jako wideo idzie tylko
to, co się rusza, a połączenie jest szyfrowane end-to-end, bez kont i bez chmury.

## Pobieranie

| Komputer | Pakiet |
|---|---|
| **Windows** 10 i 11, x86-64 | `.zip`: rozpakuj i otwórz `vitral.exe` |
| **Linux** z GNOME, KDE Plasma, Sway lub Hyprland, x86-64 | `.tar.gz`: rozpakuj i uruchom `vitral` |
| **Raspberry Pi** 4 i 5 | [Poradnik (po angielsku)](../raspberry-pi.md) |

Do pobrania na **[vitral.sh](https://vitral.sh/pl/#download)** lub na
[stronie wydań](https://github.com/mirrolabs/vitral/releases). Mac działa jako ekran, w swojej
przeglądarce.

## Trzy kroki

1. **Otwórz Vitral** na komputerze.
2. **Zeskanuj kod QR**, który pokazuje, telefonem lub tabletem. Strona otworzy się w przeglądarce.
3. **Gotowe.** To kolejny ekran: przeciągaj na niego okna, stukaj i pisz.

## Funkcje

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-pl-still.svg">
    <img src="../assets/readme/features-pl.svg" alt="12 funkcji Vitral, jedna po drugiej: Kilka ekranów naraz; Tekst co do piksela; Wideo tylko tam, gdzie coś się rusza; Rozszerzanie lub klonowanie; Dotyk i klawiatura; Dźwięk; Wi-Fi lub USB-C; Szyfrowanie postkwantowe; Bez kont, bez chmury; 18 języków; Windows i Linux; Dowolna przeglądarka" width="640">
  </picture>
</p>

<details>
<summary>Wszystkie 12 funkcji</summary>

- **Kilka ekranów naraz**: Telefon, tablet i laptop, każdy jako osobny monitor.
- **Tekst co do piksela**: Bezstratnie, piksel po pikselu.
- **Wideo tylko tam, gdzie coś się rusza**: Na GPU; reszta dokładna.
- **Rozszerzanie lub klonowanie**: Własny ekran albo kopia.
- **Dotyk i klawiatura**: Stukaj, przewijaj i pisz.
- **Dźwięk**: Dźwięk z PC na urządzeniu.
- **Wi-Fi lub USB-C**: Albo kabel, dla stabilności.
- **Szyfrowanie postkwantowe**: Noise, ML-KEM-768 + X25519. Parowanie; zawsze szyfrowane.
- **Bez kont, bez chmury**: Prosto z PC na urządzenie.
- **18 języków**: Mówią twoim językiem.
- **Windows i Linux**: Windows 10 i 11 oraz główne środowiska Linux.
- **Dowolna przeglądarka**: Android, iOS, laptopy i TV.

</details>

## Jak to działa

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-pl-still.svg">
    <img src="../assets/readme/how-pl.svg" alt="Przechwytywanie ekranu (na komputerze) → Co się zmieniło? nic: Nic nie jest wysyłane; tekst, nieruchome obszary: Dokładne kafelki (bezstratnie); ruchome obszary: Kafelki wideo (kodek systemu) → Szyfrowane połączenie (WebTransport · WebSocket) → Wi-Fi lub USB-C → Odbiornik w przeglądarce (WebAssembly) → Canvas (na urządzeniu)" width="440">
  </picture>
</p>

Komputer nagrywa swój ekran i dzieli go na kafelki 32 na 32 piksele. Kafelki, które ciągle
się zmieniają, idą jako wideo przez kodeki samego systemu; cała reszta jest wysyłana
dokładnie i przechowywana na urządzeniu, więc przesuwane okno jest tam kopiowane, a nie
wysyłane ponownie. Połączenie jest szyfrowane end-to-end, a odbiornik to Rust skompilowany
do WebAssembly, rysujący na canvasie.

Połączenie używa Noise z hybrydową, postkwantową wymianą kluczy (ML-KEM-768 + X25519),
więc klucze zależą od obu. To chroni wymianę kluczy przed atakami „harvest now, decrypt
later”: ruchu nagranego dziś nie odszyfruje później komputer kwantowy, który złamie tylko
X25519. Szczegóły w [SECURITY.md](../../SECURITY.md#how-vitral-protects-you).

Protokół jest otwarty i opisany w [`spec/`](../../spec/protocol-v0.md): każdy może napisać
własny nadajnik lub odbiornik.

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="Okno przesuwa się po siatce kafelków 32 na 32 piksele: kafelki, nad którymi przechodzi, zapalają się jako wideo, a gdy się zatrzyma, znów stają się dokładne" width="880">
</p>

Vitral to także silnik do osadzenia: [`vitral-engine`](../../crates/vitral-engine),
[`vitral-proto`](../../crates/vitral-proto) i [`vitral-web`](../../crates/vitral-web), z
otwartym protokołem opisanym w [`spec/`](../../spec).

Więcej (po angielsku): [przegląd](../overview.md) · [architektura](../architecture.md) ·
[wideo](../video.md) · [dźwięk](../audio.md) · [USB](../usb.md) ·
[bezpieczeństwo](../security.md) · [protokół](../../spec/protocol-v0.md)

<details>
<summary><b>Budowanie ze źródeł</b></summary>

<br>

Potrzebujesz aktualnego stabilnego toolchainu Rusta. W Linuksie także `libxkbcommon-dev`,
`libpipewire-0.3-dev`, `clang`, `libgstreamer1.0-dev`,
`libgstreamer-plugins-base1.0-dev`, `libasound2-dev`, `libgbm-dev`,
`libwayland-dev` i `libxcb1-dev`.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

Każda część osobno, z terminala: [docs/overview.md](../overview.md#running-from-source).
Testy, fuzzing i testy między maszynami: [docs/testing.md](../testing.md).

</details>

<details>
<summary><b>Pytania</b></summary>

<br>

**Czy muszę coś instalować na telefonie lub tablecie?**
Nie. Vitral działa tylko na komputerze; urządzenie otwiera stronę po zeskanowaniu kodu QR.

**Które komputery mogą udostępniać ekran?**
Windows 10 i 11 oraz Linux z GNOME, KDE Plasma, Sway, Hyprland lub Raspberry Pi OS. Mac działa jako
ekran, w swojej przeglądarce.

**Czy mój ekran przechodzi przez serwer?**
Nie. Jest przesyłany zaszyfrowany, prosto przez sieć lokalną lub kabel USB.

**Czy potrzebna jest zaślepka HDMI (dummy plug)?**
Nie. W Windows ekrany dodaje własny sterownik ekranu Vitral; w Linuksie dodaje je
środowisko graficzne (GNOME, KDE Plasma 6, Sway lub Hyprland, w sesji Wayland).

**A mały tablet obok monitora o wysokiej rozdzielczości?**
Ekran każdego urządzenia ma własne skalowanie: domyślnie 175 % na tablecie i 150 % na
telefonie, od 100 do 250 % w aplikacji, tam gdzie środowisko na to pozwala.

**Czy to jest darmowe?**
Tak. Vitral to otwarte oprogramowanie na licencji AGPL-3.0, a dla zamkniętych produktów są
licencje komercyjne.

</details>

## Dla programistów i agentów AI

Vitral to zdalny ekran o niskich opóźnieniach dla przeglądarki, napisany w Ruście: obraz
trafia przez WebTransport lub WebSocket do odbiornika w WebAssembly albo do własnego
programu. Tekst dociera co do piksela, czytelny dla ludzi i modeli wizyjnych; wysyłane są
tylko zmienione obszary, a wideo tylko tam, gdzie coś się rusza. Wejście (wskaźnik,
klawiatura, dotyk) wraca i jest wstrzykiwane do pulpitu, a protokół jest otwarty
([`spec/`](../../spec)). Nadaje się dla agentów computer use, którzy oglądają i obsługują
pulpit, sandboxów, pulpitów w chmurze, kiosków i urządzeń OEM. Crate’y, przykład headless i
konfiguracja sandboxa są w [docs/embedding.md](../embedding.md) (po angielsku).

## Wesprzyj Vitral

Vitral jest darmowy, bez reklam, kont i śledzenia. Jeśli ci pomaga, możesz postawić nam kawę.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-pl.svg" alt="Postaw nam kawę" height="52"></a>
</p>

## Współtworzenie

Wkład jest mile widziany. Najpierw przeczytaj [CONTRIBUTING.md](../../CONTRIBUTING.md) (po
angielsku): opisuje sposób pracy, standardy kodu i zasady pochodzenia materiałów. Wkład
wymaga jednorazowej akceptacji [Contributor License Agreement](../../CLA.md) (po angielsku),
komentarzem w pierwszym pull requeście. Problemy z bezpieczeństwem zgłaszaj przez
[SECURITY.md](../../SECURITY.md), nie w publicznych issues.

## Licencja

Kod jest wolnym oprogramowaniem na licencji
[AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt); specyfikacja i dokumentacja są na
licencji [CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt). „Vitral” i jego logo są znakami
towarowymi Mirrolabs ([TRADEMARKS.md](../../TRADEMARKS.md)).

## Licencja komercyjna

Vitral jest darmowy na licencji AGPL-3.0. Firmy, które chcą używać jego silnika,
implementacji protokołu lub odbiornika w przeglądarce w produktach zamkniętych, usługach
SaaS lub chmurowych, platformach agentów AI i computer use albo urządzeniach OEM, bez
obowiązków AGPL, mogą uzyskać licencję komercyjną. Szczegóły w
[LICENSING.md](../../LICENSING.md#commercial-licensing) (po angielsku); kontakt:
[hola@mirrolabs.com](mailto:hola@mirrolabs.com).
