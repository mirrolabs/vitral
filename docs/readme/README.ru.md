<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-ru-dark.svg">
    <img src="../assets/readme/banner-ru-light.svg" alt="Vitral — Любой телефон, планшет или браузер станет ещё одним экраном для вашего ПК" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <b>Русский</b><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  Свободный и открытый код. На устройство ничего не нужно устанавливать.<br>
  <sub>Это перевод <a href="../../README.md">README на английском</a>; если они расходятся, действует английский.</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="Лицензия: AGPL-3.0" height="28"></a>
  <a href="#скачать"><img src="../assets/readme/badge-platforms.svg" alt="ПК: Windows и Linux" height="28"></a>
  <a href="#как-это-работает"><img src="../assets/readme/badge-receiver.svg" alt="Экран: любой браузер" height="28"></a>
  <a href="https://vitral.sh/ru/"><img src="../assets/readme/badge-languages.svg" alt="18 языков" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/ru/">Сайт</a> ·
  <a href="#скачать">Скачать</a> ·
  <a href="../overview.md">Документация</a> ·
  <a href="#поддержать-vitral">Поддержать</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-ru.svg" alt="Угостите нас кофе" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Рабочий стол Linux и телефон рядом: окно терминала уходит с монитора на телефон, текст остаётся чётким" width="880">
  <br><sub>Настоящая запись: окно переходит с рабочего стола Linux на телефон, открывший страницу.</sub>
</p>

## Что это

Vitral — свободная программа с открытым кодом, которая превращает телефон, планшет, iPad,
старый ноутбук или любой браузер во второй монитор для ПК с Windows или Linux, по Wi-Fi или
кабелю USB-C. На устройство ничего не устанавливается: оно сканирует QR-код и открывает
страницу. Каждое устройство может расширять рабочий стол или дублировать его, несколько
одновременно, с сенсорным вводом, клавиатурой и звуком. Текст приходит
пиксель в пиксель, как видео передаётся только то, что движется, а соединение зашифровано
сквозным шифрованием, без аккаунтов и облака.

## Скачать

| Компьютер | Пакет |
|---|---|
| **Windows** 10 и 11, x86-64 | `.zip`: распакуйте и откройте `vitral.exe` |
| **Linux** с GNOME, KDE Plasma, Sway или Hyprland, x86-64 | `.tar.gz`: распакуйте и запустите `vitral` |
| **Raspberry Pi** 4 и 5 | [Руководство (на английском)](../raspberry-pi.md) |

Скачать можно на **[vitral.sh](https://vitral.sh/ru/#download)** или на
[странице релизов](https://github.com/mirrolabs/vitral/releases). Mac работает как экран — в
браузере.

## Три шага

1. **Откройте Vitral** на ПК.
2. **Отсканируйте QR-код**, который он покажет, телефоном или планшетом. Страница откроется в браузере.
3. **Готово.** У вас ещё один экран: перетаскивайте на него окна, нажимайте и печатайте прямо на нём.

## Возможности

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-ru-still.svg">
    <img src="../assets/readme/features-ru.svg" alt="12 возможностей Vitral, одна за другой: Несколько экранов сразу; Точный текст; Видео только там, где движение; Расширить или дублировать; Касания и клавиатура; Звук; Wi-Fi или USB-C; Постквантовое шифрование; Без аккаунтов и облака; 18 языков; Windows и Linux; Любой браузер" width="640">
  </picture>
</p>

<details>
<summary>Все 12 возможностей</summary>

- **Несколько экранов сразу**: Телефон, планшет и ноутбук — каждый как отдельный монитор.
- **Точный текст**: Без потерь, пиксель в пиксель.
- **Видео только там, где движение**: На GPU; остальное — точно.
- **Расширить или дублировать**: Свой экран или копия.
- **Касания и клавиатура**: Касайтесь, листайте, пишите.
- **Звук**: Звук ПК на устройстве.
- **Wi-Fi или USB-C**: Или кабель — стабильнее.
- **Постквантовое шифрование**: Noise, ML-KEM-768 + X25519. Сопряжение; всегда шифруется.
- **Без аккаунтов и облака**: Напрямую с ПК на устройство.
- **18 языков**: Говорят на вашем языке.
- **Windows и Linux**: Windows 10 и 11 и основные рабочие столы Linux.
- **Любой браузер**: Android, iOS, ноутбуки, ТВ.

</details>

## Как это работает

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-ru-still.svg">
    <img src="../assets/readme/how-ru.svg" alt="Захват экрана (на ПК) → Что изменилось? ничего: Ничего не отправляется; текст, неподвижные области: Точные плитки (без потерь); движущиеся области: Видеоплитки (системный кодек) → Зашифрованный канал (WebTransport · WebSocket) → Wi-Fi или USB-C → Приёмник в браузере (WebAssembly) → Canvas (на устройстве)" width="440">
  </picture>
</p>

ПК записывает экран и делит его на плитки 32 на 32 пикселя. Плитки, которые постоянно
меняются, передаются как видео через системные кодеки; всё остальное отправляется точно и
хранится на устройстве, поэтому перемещённое окно копируется прямо там, а не передаётся заново.
Канал защищён сквозным шифрованием, а приёмник — это Rust, скомпилированный в WebAssembly,
который рисует на canvas.

Канал использует Noise с гибридным постквантовым обменом ключами (ML-KEM-768 + X25519):
ключи зависят от обоих. Это защищает обмен ключами от атак «собери сейчас, расшифруй потом»:
трафик, записанный сегодня, не удастся позже расшифровать квантовым компьютером, который
взломает только X25519. Подробнее — в [SECURITY.md](../../SECURITY.md#how-vitral-protects-you).

Протокол открыт и описан в [`spec/`](../../spec/protocol-v0.md): любой может написать свой отправитель или
приёмник.

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="Окно движется по сетке плиток 32 на 32 пикселя: плитки, через которые оно проходит, загораются как видео, а когда оно останавливается, снова становятся точными" width="880">
</p>

Vitral — это ещё и встраиваемый движок: [`vitral-engine`](../../crates/vitral-engine),
[`vitral-proto`](../../crates/vitral-proto) и [`vitral-web`](../../crates/vitral-web), а
открытый протокол описан в [`spec/`](../../spec).

Подробнее (на английском): [обзор](../overview.md) ·
[архитектура](../architecture.md) ·
[видео](../video.md) ·
[звук](../audio.md) ·
[USB](../usb.md) ·
[безопасность](../security.md) ·
[протокол](../../spec/protocol-v0.md)

<details>
<summary><b>Сборка из исходного кода</b></summary>

<br>

Нужен свежий стабильный Rust. В Linux также `libxkbcommon-dev`,
`libpipewire-0.3-dev`, `clang`, `libgstreamer1.0-dev`,
`libgstreamer-plugins-base1.0-dev`, `libasound2-dev`, `libgbm-dev`,
`libwayland-dev` и `libxcb1-dev`.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

Каждая часть по отдельности, из терминала: [docs/overview.md](../overview.md#running-from-source).
Тесты, фаззинг и проверка на нескольких машинах: [docs/testing.md](../testing.md).

</details>

<details>
<summary><b>Вопросы</b></summary>

<br>

**Нужно ли что-то устанавливать на телефон или планшет?**
Нет. Vitral работает только на ПК; устройство открывает страницу, когда сканирует QR-код.

**Какие компьютеры могут делиться экраном?**
Windows 10 и 11, а также Linux с GNOME, KDE Plasma, Sway, Hyprland или Raspberry Pi OS. Mac работает как
экран — в браузере.

**Мой экран идёт через сервер?**
Нет. Он передаётся в зашифрованном виде напрямую по локальной сети или кабелю USB.

**Нужна ли HDMI-заглушка?**
Нет. В Windows экраны добавляет собственный драйвер дисплея Vitral; в Linux их добавляет
рабочий стол (GNOME, KDE Plasma 6, Sway или Hyprland, в сеансе Wayland).

**А маленький планшет рядом с монитором высокого разрешения?**
У экрана каждого устройства свой масштаб: по умолчанию 175 % на планшете и 150 % на
телефоне, от 100 до 250 % в приложении, где это позволяет рабочий стол.

**Это бесплатно?**
Да. Vitral — открытый код под AGPL-3.0, а для закрытых продуктов есть коммерческие лицензии.

</details>

## Для разработчиков и ИИ-агентов

Vitral — удалённый дисплей с низкой задержкой для браузера, написанный на Rust: изображение
идёт по WebTransport или WebSocket к приёмнику на WebAssembly или к вашей собственной
программе. Текст приходит пиксель в пиксель, его читают и люди, и модели компьютерного
зрения; передаются только изменившиеся области, а видео — только там, где что-то движется.
Ввод (указатель, клавиатура, касания) идёт обратно и внедряется в рабочий стол, а протокол
открыт ([`spec/`](../../spec)). Это подходит для computer-use-агентов, которые видят рабочий
стол и управляют им, песочниц, облачных рабочих столов, киосков и OEM-устройств. Крейты,
headless-пример и настройка песочницы описаны в [docs/embedding.md](../embedding.md) (на
английском).

## Поддержать Vitral

Vitral бесплатен: без рекламы, аккаунтов и слежки. Если он вам помогает, можете угостить нас кофе.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-ru.svg" alt="Угостите нас кофе" height="52"></a>
</p>

## Участие в разработке

Мы рады вкладу в проект. Сначала прочитайте [CONTRIBUTING.md](../../CONTRIBUTING.md) (на
английском): там описаны порядок работы, стандарты кода и правила происхождения кода. Для
участия нужно один раз принять [Лицензионное соглашение участника](../../CLA.md) (на
английском) — комментарием в первом pull request'е. О проблемах безопасности сообщайте по
[SECURITY.md](../../SECURITY.md), а не в публичных issue.

## Лицензия

Код — свободное программное обеспечение под
[AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt); спецификация и документация — под
[CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt). «Vitral» и его логотип — товарные знаки Mirrolabs
([TRADEMARKS.md](../../TRADEMARKS.md)).

## Коммерческая лицензия

Vitral бесплатен под AGPL-3.0. Компании, которые хотят использовать его движок, реализацию
протокола или браузерный приёмник в проприетарных продуктах, SaaS- или облачных сервисах,
платформах ИИ-агентов и computer use или OEM-устройствах без обязательств AGPL, могут
получить коммерческую лицензию. Подробности в
[LICENSING.md](../../LICENSING.md#commercial-licensing) (на английском); контакт:
[hola@mirrolabs.com](mailto:hola@mirrolabs.com).
