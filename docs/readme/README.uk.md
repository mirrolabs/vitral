<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-uk-dark.svg">
    <img src="../assets/readme/banner-uk-light.svg" alt="Vitral — Будь-який телефон, планшет чи браузер стає ще одним екраном для вашого ПК" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <b>Українська</b> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  Вільний і відкритий код. На пристрій нічого не треба встановлювати.<br>
  <sub>Це переклад <a href="../../README.md">англійського README</a>; якщо вони різняться, чинним є англійський.</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="Ліцензія: AGPL-3.0" height="28"></a>
  <a href="#завантаження"><img src="../assets/readme/badge-platforms.svg" alt="ПК: Windows і Linux" height="28"></a>
  <a href="#як-це-працює"><img src="../assets/readme/badge-receiver.svg" alt="Екран: будь-який браузер" height="28"></a>
  <a href="https://vitral.sh/uk/"><img src="../assets/readme/badge-languages.svg" alt="18 мов" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/uk/">Сайт</a> ·
  <a href="#завантаження">Завантажити</a> ·
  <a href="../overview.md">Документація</a> ·
  <a href="#підтримати-vitral">Підтримати</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-uk.svg" alt="Пригостіть нас кавою" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="Робочий стіл Linux і телефон поруч: вікно термінала виносять за межі монітора, і воно опиняється на телефоні з чітким текстом" width="880">
  <br><sub>Справжній запис: вікно переходить із робочого столу Linux на телефон, який відкрив сторінку.</sub>
</p>

## Що це

Vitral — вільна програма з відкритим кодом, яка перетворює телефон, планшет, iPad, старий
ноутбук або будь-який браузер на другий монітор для ПК з Windows чи Linux, через Wi-Fi або
кабель USB-C. На пристрій нічого не встановлюється: він сканує QR-код і відкриває сторінку.
Кожен пристрій може розширювати робочий стіл або дублювати його, кілька одночасно, із дотиком, клавіатурою та звуком. Текст надходить піксель у піксель, як відео
передається лише те, що рухається, а з’єднання зашифроване наскрізно, без акаунтів і хмари.

## Завантаження

| Комп’ютер | Пакет |
|---|---|
| **Windows** 10 і 11, x86-64 | `.zip`: розпакуйте й відкрийте `vitral.exe` |
| **Linux** з GNOME, KDE Plasma, Sway або Hyprland, x86-64 | `.tar.gz`: розпакуйте й запустіть `vitral` |
| **Raspberry Pi** 4 і 5 | [Посібник (англійською)](../raspberry-pi.md) |

Їх можна взяти на **[vitral.sh](https://vitral.sh/uk/#download)** або на
[сторінці випусків](https://github.com/mirrolabs/vitral/releases). Mac працює як екран, у
своєму браузері.

## Три кроки

1. **Відкрийте Vitral** на ПК.
2. **Скануйте QR-код**, який він показує, телефоном або планшетом. Сторінка відкриється в браузері.
3. **Готово.** Це ще один екран: перетягуйте на нього вікна, торкайтеся й друкуйте.

## Можливості

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-uk-still.svg">
    <img src="../assets/readme/features-uk.svg" alt="12 можливостей Vitral, одна за одною: Кілька екранів одночасно; Текст із точністю до пікселя; Відео лише там, де щось рухається; Розширення або дублювання; Дотик і клавіатура; Звук; Wi-Fi або USB-C; Постквантове шифрування; Без акаунтів і хмари; 18 мов; Windows і Linux; Будь-який браузер" width="640">
  </picture>
</p>

<details>
<summary>Усі 12 можливостей</summary>

- **Кілька екранів одночасно**: Телефон, планшет і ноутбук, кожен як окремий монітор.
- **Текст із точністю до пікселя**: Без втрат, піксель у піксель.
- **Відео лише там, де щось рухається**: На GPU; решта — точно.
- **Розширення або дублювання**: Власний екран або копія.
- **Дотик і клавіатура**: Торкайтеся, гортайте, пишіть.
- **Звук**: Звук із ПК грає на пристрої.
- **Wi-Fi або USB-C**: Або кабель — для стабільності.
- **Постквантове шифрування**: Noise, ML-KEM-768 + X25519. Спарені; завжди шифровано.
- **Без акаунтів і хмари**: Напряму з ПК на пристрій.
- **18 мов**: Говорять вашою мовою.
- **Windows і Linux**: Windows 10 і 11 та основні робочі столи Linux.
- **Будь-який браузер**: Android, iOS, ноутбуки, ТВ.

</details>

## Як це працює

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-uk-still.svg">
    <img src="../assets/readme/how-uk.svg" alt="Захоплення екрана (на ПК) → Що змінилося? нічого: Нічого не надсилається; текст, нерухомі ділянки: Точні плитки (без втрат); рухомі ділянки: Відеоплитки (кодек системи) → Зашифроване з’єднання (WebTransport · WebSocket) → Wi-Fi або USB-C → Приймач у браузері (WebAssembly) → Canvas (на пристрої)" width="440">
  </picture>
</p>

ПК записує свій екран і ділить його на плитки 32 на 32 пікселі. Плитки, що постійно
змінюються, йдуть як відео через кодеки самої системи; усе інше надсилається точно й
зберігається на пристрої, тож вікно, яке рухається, копіюється там, а не надсилається
знову. З’єднання зашифроване наскрізно, а приймач — це Rust, скомпільований у WebAssembly,
що малює на canvas.

З’єднання використовує Noise із гібридним постквантовим обміном ключами
(ML-KEM-768 + X25519): ключі залежать від обох. Це захищає обмін ключами від атак «збери
зараз, розшифруй потім»: трафік, записаний сьогодні, не вдасться згодом розшифрувати
квантовим комп’ютером, який зламає лише X25519. Докладніше — у [SECURITY.md](../../SECURITY.md#how-vitral-protects-you).

Протокол відкритий і описаний у [`spec/`](../../spec/protocol-v0.md): будь-хто може написати
власний відправник або приймач.

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="Вікно рухається сіткою плиток 32 на 32 пікселі: плитки, над якими воно проходить, світяться як відео, а коли воно зупиняється, знову стають точними" width="880">
</p>

Vitral — це ще й рушій, який можна вбудувати: [`vitral-engine`](../../crates/vitral-engine),
[`vitral-proto`](../../crates/vitral-proto) і [`vitral-web`](../../crates/vitral-web), а
відкритий протокол описано в [`spec/`](../../spec).

Більше (англійською): [огляд](../overview.md) · [архітектура](../architecture.md) ·
[відео](../video.md) · [аудіо](../audio.md) · [USB](../usb.md) ·
[безпека](../security.md) · [протокол](../../spec/protocol-v0.md)

<details>
<summary><b>Збирання з вихідного коду</b></summary>

<br>

Потрібен свіжий стабільний інструментарій Rust. У Linux також `libxkbcommon-dev`,
`libpipewire-0.3-dev`, `clang`, `libgstreamer1.0-dev`,
`libgstreamer-plugins-base1.0-dev`, `libasound2-dev`, `libgbm-dev`,
`libwayland-dev` і `libxcb1-dev`.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

Кожна частина окремо, з термінала: [docs/overview.md](../overview.md#running-from-source).
Тести, фазинг і тестування між машинами: [docs/testing.md](../testing.md).

</details>

<details>
<summary><b>Питання</b></summary>

<br>

**Чи треба щось встановлювати на телефон або планшет?**
Ні. Vitral працює лише на ПК; пристрій відкриває сторінку, коли сканує QR-код.

**Які комп’ютери можуть ділитися своїм екраном?**
Windows 10 і 11, а також Linux з GNOME, KDE Plasma, Sway, Hyprland або Raspberry Pi OS. Mac працює як
екран, у своєму браузері.

**Мій екран іде через сервер?**
Ні. Він передається зашифрованим, напряму локальною мережею або кабелем USB.

**Чи потрібна HDMI-заглушка?**
Ні. У Windows екрани додає власний драйвер дисплея Vitral; у Linux їх додає робочий стіл
(GNOME, KDE Plasma 6, Sway або Hyprland, у сеансі Wayland).

**А маленький планшет поруч із монітором високої роздільності?**
Екран кожного пристрою має власний масштаб: типово 175 % на планшеті та 150 % на
телефоні, від 100 до 250 % у застосунку, де це дозволяє робочий стіл.

**Це безкоштовно?**
Так. Vitral — відкритий код під AGPL-3.0, а для закритих продуктів є комерційні ліцензії.

</details>

## Для розробників та ШІ-агентів

Vitral — віддалений дисплей із низькою затримкою для браузера, написаний на Rust: зображення
йде через WebTransport або WebSocket до приймача на WebAssembly або до вашої власної
програми. Текст надходить піксель у піксель, його читають і люди, і моделі комп’ютерного
зору; передаються лише змінені ділянки, а відео — лише там, де щось рухається. Введення
(вказівник, клавіатура, дотик) іде назад і впроваджується в робочий стіл, а протокол
відкритий ([`spec/`](../../spec)). Це підходить для computer-use-агентів, які бачать робочий
стіл і керують ним, пісочниць, хмарних робочих столів, кіосків та OEM-пристроїв. Крейти,
headless-приклад і налаштування пісочниці описано в [docs/embedding.md](../embedding.md)
(англійською).

## Підтримати Vitral

Vitral безкоштовний, без реклами, акаунтів і стеження. Якщо він вам допомагає, можете пригостити нас кавою.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-uk.svg" alt="Пригостіть нас кавою" height="52"></a>
</p>

## Участь у розробці

Внески вітаються. Спершу прочитайте [CONTRIBUTING.md](../../CONTRIBUTING.md) (англійською):
там описано робочий процес, стандарти коду та правила походження матеріалів. Щоб зробити
внесок, треба один раз прийняти [Contributor License Agreement](../../CLA.md) (англійською)
— коментарем у першому pull request’і. Про проблеми безпеки повідомляйте через
[SECURITY.md](../../SECURITY.md), а не в публічних issues.

## Ліцензія

Код — вільне програмне забезпечення під [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt);
специфікація й документація — під [CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt). «Vitral» і його
логотип — торговельні марки Mirrolabs ([TRADEMARKS.md](../../TRADEMARKS.md)).

## Комерційна ліцензія

Vitral безкоштовний під AGPL-3.0. Компанії, які хочуть використовувати його рушій,
реалізацію протоколу чи браузерний приймач у пропрієтарних продуктах, SaaS- або хмарних
сервісах, платформах ШІ-агентів і computer use чи OEM-пристроях без зобов’язань AGPL, можуть
отримати комерційну ліцензію. Подробиці в
[LICENSING.md](../../LICENSING.md#commercial-licensing) (англійською); контакт:
[hola@mirrolabs.com](mailto:hola@mirrolabs.com).
