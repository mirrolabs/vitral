<!-- SPDX-License-Identifier: CC-BY-4.0 -->
<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../assets/readme/banner-ko-dark.svg">
    <img src="../assets/readme/banner-ko-light.svg" alt="Vitral — 어떤 휴대폰, 태블릿, 브라우저든 PC의 화면 하나가 더 됩니다" width="100%">
  </picture>
</h1>

<p align="center"><sub>
  <a href="../../README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.pt.md">Português (Brasil)</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.it.md">Italiano</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.pl.md">Polski</a> · <a href="README.ru.md">Русский</a><br>
  <a href="README.uk.md">Українська</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <b>한국어</b> · <a href="README.id.md">Bahasa Indonesia</a> · <a href="README.vi.md">Tiếng Việt</a> · <a href="README.hi.md">हिन्दी</a>
</sub></p>

<p align="center">
  자유 오픈 소스. 기기에는 아무것도 설치하지 않습니다.<br>
  <sub>이 문서는 <a href="../../README.md">영어 README</a>의 번역입니다. 내용이 다르면 영어판을 따릅니다.</sub>
</p>

<p align="center">
  <a href="../../LICENSING.md"><img src="../assets/readme/badge-license.svg" alt="라이선스: AGPL-3.0" height="28"></a>
  <a href="#다운로드"><img src="../assets/readme/badge-platforms.svg" alt="PC: Windows와 Linux" height="28"></a>
  <a href="#작동-방식"><img src="../assets/readme/badge-receiver.svg" alt="화면: 모든 브라우저" height="28"></a>
  <a href="https://vitral.sh/ko/"><img src="../assets/readme/badge-languages.svg" alt="18개 언어" height="28"></a>
</p>

<p align="center">
  <a href="https://vitral.sh/ko/">웹사이트</a> ·
  <a href="#다운로드">다운로드</a> ·
  <a href="../overview.md">문서</a> ·
  <a href="#vitral-후원하기">후원</a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-ko.svg" alt="커피 한 잔 사 주기" height="36"></a>
</p>

<p align="center">
  <img src="../assets/readme/window-moves.gif" alt="나란히 놓인 Linux 데스크톱과 휴대폰: 터미널 창을 모니터 밖으로 끌어 휴대폰에 내려놓으며, 글자는 선명하게 유지됩니다" width="880">
  <br><sub>실제 녹화: 페이지를 연 휴대폰으로 Linux 데스크톱의 창이 옮겨 갑니다.</sub>
</p>

## Vitral이란

Vitral은 휴대폰, 태블릿, iPad, 오래된 노트북, 어떤 브라우저든 Windows나 Linux PC의 보조 모니터로 만들어 주는 자유 오픈 소스
소프트웨어입니다. Wi-Fi나 USB-C 케이블로 연결합니다. 기기에는 아무것도 설치하지 않고, QR 코드를 스캔해 페이지를 열면 됩니다. 기기마다 데스크톱을
확장하거나 복제할 수 있고, 여러 대를 동시에 쓸 수 있으며, 터치, 키보드, 소리도 지원합니다. 글자는 픽셀 단위로 그대로
전달되고, 움직이는 부분만 영상으로 보내며, 연결은 종단 간 암호화되고 계정도 클라우드도 필요 없습니다.

## 다운로드

| 컴퓨터 | 패키지 |
|---|---|
| **Windows** 10, 11, x86-64 | `.zip`: 압축을 풀고 `vitral.exe` 실행 |
| GNOME, KDE Plasma, Sway, Hyprland를 쓰는 **Linux**, x86-64 | `.tar.gz`: 압축을 풀고 `vitral` 실행 |
| **Raspberry Pi** 4, 5 | [가이드(영어)](../raspberry-pi.md) |

**[vitral.sh](https://vitral.sh/ko/#download)** 또는
[릴리스 페이지](https://github.com/mirrolabs/vitral/releases)에서 받을 수 있습니다. Mac은
브라우저에서 화면으로 쓸 수 있습니다.

## 세 단계로 사용하기

1. PC에서 **Vitral을 엽니다**.
2. 화면에 나온 **QR 코드를** 휴대폰이나 태블릿으로 **스캔합니다**. 브라우저에서 페이지가 열립니다.
3. **완료.** 화면이 하나 늘었습니다. 창을 끌어다 놓고, 탭하고 입력할 수 있습니다.

## 기능

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/features-ko-still.svg">
    <img src="../assets/readme/features-ko.svg" alt="Vitral의 12가지 기능을 차례로: 여러 화면을 동시에; 픽셀 단위로 정확한 글자; 움직이는 곳에만 영상; 확장 또는 복제; 터치와 키보드; 소리; Wi-Fi 또는 USB-C; 양자 내성 암호화; 계정도 클라우드도 없음; 18개 언어; Windows와 Linux; 모든 브라우저" width="640">
  </picture>
</p>

<details>
<summary>12가지 기능 모두</summary>

- **여러 화면을 동시에**: 휴대폰, 태블릿, 노트북을 각각 독립된 모니터로.
- **픽셀 단위로 정확한 글자**: 손실 없이, 픽셀 그대로.
- **움직이는 곳에만 영상**: GPU 영상으로, 나머지는 정확하게.
- **확장 또는 복제**: 독립된 화면 또는 복제.
- **터치와 키보드**: 탭하고, 스크롤하고, 입력하세요.
- **소리**: PC의 소리를 기기에서 재생합니다.
- **Wi-Fi 또는 USB-C**: 더 안정적이려면 케이블로.
- **양자 내성 암호화**: Noise와 ML-KEM-768 + X25519. 먼저 페어링, 항상 암호화.
- **계정도 클라우드도 없음**: PC에서 기기로 바로 전송합니다.
- **18개 언어**: 앱과 페이지가 여러분의 언어로.
- **Windows와 Linux**: Windows 10, 11과 주요 Linux 데스크톱.
- **모든 브라우저**: Android, iOS, 노트북, TV.

</details>

## 작동 방식

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="../assets/readme/how-ko-still.svg">
    <img src="../assets/readme/how-ko.svg" alt="화면 캡처 (PC에서) → 무엇이 바뀌었나? 없음: 아무것도 보내지 않음; 글자, 멈춘 영역: 정확한 타일 (무손실); 움직이는 영역: 영상 타일 (시스템 코덱) → 암호화된 연결 (WebTransport · WebSocket) → Wi-Fi 또는 USB-C → 브라우저 수신기 (WebAssembly) → Canvas (기기의)" width="440">
  </picture>
</p>

PC는 화면을 캡처해 32×32픽셀 타일로 나눕니다. 계속 바뀌는 타일은 시스템 자체의 코덱을 거쳐
영상으로 보내고, 나머지는 모두 정확하게 보내 기기에 보관합니다. 그래서 창을 옮기면 다시 보내지
않고 기기 안에서 복사합니다. 연결은 종단 간 암호화되며, 수신기는 WebAssembly로 컴파일된 Rust로
canvas에 그립니다.

연결은 Noise를 사용하며, ML-KEM-768과 X25519를 함께 쓰는 하이브리드 양자 내성 키 교환으로
키가 두 가지 모두에 의존합니다. 그래서 키 교환이 '지금 수집하고 나중에 해독하는' 공격으로부터
보호됩니다. 오늘 기록된 트래픽은 나중에 X25519만 깨는 양자 컴퓨터로는 해독할 수 없습니다. 자세한
내용은 [SECURITY.md](../../SECURITY.md#how-vitral-protects-you)를 참고하세요.

프로토콜은 공개되어 있으며 [`spec/`](../../spec/protocol-v0.md)에 문서화되어 있습니다. 누구나 자신만의 송신기나 수신기를 만들 수
있습니다.

<p align="center">
  <img src="../assets/readme/tiles.svg" alt="32×32픽셀 타일 격자 위로 창이 움직입니다: 창이 지나가는 타일은 영상으로 켜지고, 창이 멈추면 다시 정확한 타일로 돌아갑니다" width="880">
</p>

Vitral은 임베드해 쓸 수 있는 엔진이기도 합니다: [`vitral-engine`](../../crates/vitral-engine),
[`vitral-proto`](../../crates/vitral-proto), [`vitral-web`](../../crates/vitral-web). 공개
프로토콜은 [`spec/`](../../spec)에 문서화되어 있습니다.

더 보기(영어): [개요](../overview.md) · [아키텍처](../architecture.md) ·
[영상](../video.md) · [오디오](../audio.md) · [USB](../usb.md) ·
[보안](../security.md) · [프로토콜](../../spec/protocol-v0.md)

<details>
<summary><b>소스에서 빌드하기</b></summary>

<br>

최신 안정 버전의 Rust 툴체인이 필요합니다. Linux에서는 `libxkbcommon-dev`,
`libpipewire-0.3-dev`, `clang`, `libgstreamer1.0-dev`,
`libgstreamer-plugins-base1.0-dev`, `libasound2-dev`, `libgbm-dev`,
`libwayland-dev`, `libxcb1-dev`도 필요합니다.

```sh
git clone https://github.com/mirrolabs/vitral
cd vitral
scripts/build-web.sh                # the browser receiver: wasm32 target and wasm-bindgen-cli
cargo run --release --bin vitral    # the application
cargo test --workspace              # the tests
```

터미널에서 각 부분을 따로 실행하기: [docs/overview.md](../overview.md#running-from-source).
테스트, 퍼징, 여러 컴퓨터 간 테스트: [docs/testing.md](../testing.md).

</details>

<details>
<summary><b>질문</b></summary>

<br>

**휴대폰이나 태블릿에 무언가 설치해야 하나요?**
아니요. Vitral은 PC에서만 실행되고, 기기는 QR 코드를 스캔하면 페이지를 엽니다.

**어떤 컴퓨터가 화면을 공유할 수 있나요?**
Windows 10, 11, 그리고 GNOME, KDE Plasma, Sway, Hyprland 또는 Raspberry Pi OS를 쓰는 Linux입니다. Mac은
브라우저에서 화면으로 쓸 수 있습니다.

**화면이 서버를 거치나요?**
아니요. 암호화된 채로 로컬 네트워크나 USB 케이블을 통해 바로 전송됩니다.

**더미 HDMI 플러그가 필요한가요?**
아니요. Windows에서는 Vitral 자체 디스플레이 드라이버가 화면을 추가하고, Linux에서는 데스크톱이
추가합니다(Wayland 세션의 GNOME, KDE Plasma 6, Sway 또는 Hyprland).

**고해상도 모니터 옆의 작은 태블릿은요?**
기기마다 화면 배율이 따로 있습니다. 기본값은 태블릿 175 %, 휴대폰 150 %이며, 데스크톱이 허용하면 앱에서
100~250 %로 바꿀 수 있습니다.

**무료인가요?**
네. Vitral은 AGPL-3.0 오픈 소스이며, 비공개 제품을 위한 상용 라이선스도 있습니다.

</details>

## 개발자와 AI 에이전트를 위해

Vitral은 Rust로 작성된 브라우저용 저지연 원격 디스플레이입니다. 화면은 WebTransport나 WebSocket을 통해 WebAssembly 수신기, 또는
직접 만든 프로그램으로 전달됩니다. 글자는 픽셀 단위로 정확하게 전달되어 사람도 비전 모델도 읽을 수 있고, 바뀐 영역만 보내며 영상은 움직이는 곳에만 씁니다.
입력(포인터, 키보드, 터치)은 반대 방향으로 전달되어 데스크톱에 주입되고, 프로토콜은 공개되어 있습니다([`spec/`](../../spec)). 데스크톱을 보고
조작하는 computer-use 에이전트, 샌드박스, 클라우드 데스크톱, 키오스크, OEM 기기에 맞습니다. crate, headless 예제, 샌드박스 구성은
[docs/embedding.md](../embedding.md)(영어)에 있습니다.

## Vitral 후원하기

Vitral은 무료이며 광고, 계정, 추적이 없습니다. 도움이 되었다면 커피 한 잔을 사 주실 수 있습니다.

<p align="center">
  <a href="https://buymeacoffee.com/yonathandev"><img src="../assets/readme/coffee-ko.svg" alt="커피 한 잔 사 주기" height="52"></a>
</p>

## 기여하기

기여를 환영합니다. 먼저 [CONTRIBUTING.md](../../CONTRIBUTING.md)(영어)를 읽어 주세요. 작업 흐름, 코딩 표준, 출처 규칙을
설명합니다. 기여하려면 [Contributor License Agreement](../../CLA.md)(영어)에 한 번 동의해야 하며, 첫 pull request에
댓글을 하나 남기면 됩니다. 보안 문제는 공개 issue가 아니라 [SECURITY.md](../../SECURITY.md)를 통해 알려 주세요.

## 라이선스

코드는 [AGPL-3.0-only](../../LICENSES/AGPL-3.0-only.txt)를 따르는 자유 소프트웨어이며, 명세와 문서는
[CC-BY-4.0](../../LICENSES/CC-BY-4.0.txt)을 따릅니다. "Vitral"과 그 로고는 Mirrolabs의
상표입니다([TRADEMARKS.md](../../TRADEMARKS.md)).

## 상용 라이선스

Vitral은 AGPL-3.0으로 무료입니다. 엔진, 프로토콜 구현, 브라우저 수신기를 독점 제품, SaaS나 클라우드 서비스, AI 에이전트와 computer
use 플랫폼, OEM 기기에서 AGPL의 의무 없이 쓰려는 기업은 상용 라이선스를 받을 수 있습니다. 자세한 내용은
[LICENSING.md](../../LICENSING.md#commercial-licensing)(영어)에 있고, 연락처는
[hola@mirrolabs.com](mailto:hola@mirrolabs.com)입니다.
