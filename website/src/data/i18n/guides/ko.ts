// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const ko: GuidesCopy = {
  kicker: '가이드',
  title: '단계별 가이드.',
  steps: '단계',
  faq: '자주 묻는 질문',
  more: '다른 가이드',
  download: 'Vitral 다운로드',
  home: 'Vitral',
  windows: {
    nav: 'Windows 보조모니터',
    title: '태블릿을 Windows 10·11 보조모니터로 — Vitral',
    description: '태블릿, 핸드폰, 아이패드를 Windows 10·11의 보조모니터로 쓰는 방법. Vitral을 설치하고 QR 코드를 스캔해 Wi-Fi나 USB-C로 화면을 확장하세요.',
    h1: 'Windows에서 태블릿이나 핸드폰을 보조모니터로 쓰기',
    lead: 'Vitral은 태블릿, 핸드폰, 아이패드, 노트북을 Windows 10 또는 11 PC에 모니터 한 대로 추가합니다. Wi-Fi나 USB-C 케이블로 연결하며, 기기에는 브라우저만 있으면 되고 아무것도 설치하지 않습니다.',
    steps: [
      { title: 'PC에 Vitral 설치', text: 'PowerShell에서 한 줄 명령 설치를 실행하거나, .zip을 내려받아 압축을 풀고 vitral.exe를 엽니다. 설치에 관리자 권한은 필요 없습니다. 화면 확장과 방화벽 허용에는 한 번 관리자 권한이 필요합니다.' },
      { title: 'Windows 경고가 나오면 허용', text: '이 베타는 아직 서명되지 않았습니다. "Windows의 PC 보호" 화면이 나오면 "추가 정보", 이어서 "실행"을 누르세요.' },
      { title: '기기 연결', text: '태블릿이나 핸드폰을 PC와 같은 Wi-Fi에 연결하거나 USB-C 케이블로 연결합니다.' },
      { title: 'QR 코드 스캔', text: 'Vitral에서 데스크톱 확장 또는 미러링을 고르고, 기기로 QR 코드를 스캔합니다. 화면이 기기의 브라우저에서 열립니다.' },
      { title: '모니터로 사용', text: 'Windows에 모니터가 하나 더 생깁니다. 창을 끌어 옮기고, 기기에서 터치하고 입력하세요. 같은 방법으로 기기를 더 추가할 수 있습니다.' },
    ],
    faq: [
      { q: 'Windows 10에서도 되나요?', a: '네. Vitral은 x86-64 PC의 Windows 10과 Windows 11에서 작동하며, 두 버전 모두에서 태블릿이나 핸드폰을 보조모니터로 쓸 수 있습니다.' },
      { q: 'Windows에서 모니터를 몇 대까지 추가할 수 있나요?', a: 'Vitral을 쓰면 Windows PC 한 대에 여러 기기를 동시에 모니터로 추가할 수 있고, 각각 독립된 화면이 됩니다. 몇 대까지 부드럽게 동작하는지는 컴퓨터와 Wi-Fi에 따라 다릅니다.' },
      { q: 'Vitral을 열 때 Windows가 경고하는 이유는?', a: 'Vitral의 이 베타는 아직 서명되지 않아 Windows가 게시자를 알아보지 못합니다. 코드는 공개되어 있으며, 모든 다운로드는 공개된 SHA-256으로 확인할 수 있습니다.' },
    ],
  },
  linux: {
    nav: 'Linux 듀얼모니터',
    title: 'Linux 듀얼모니터: GNOME·KDE Plasma·Sway·Hyprland — Vitral',
    description: 'GNOME, KDE Plasma, Sway, Hyprland의 Linux에서 태블릿, 핸드폰, 노트북을 Wi-Fi나 USB-C로 보조모니터로 쓰는 방법. 무료 오픈소스, root 불필요.',
    h1: 'Linux에서 태블릿이나 핸드폰을 보조모니터로',
    lead: 'Vitral은 태블릿, 핸드폰, 노트북을 GNOME, KDE Plasma, Sway, Hyprland 또는 Raspberry Pi OS의 Linux 데스크톱에 모니터 한 대로 추가합니다. 사용자 공간에서 실행되므로 커널 모듈도 root도 필요 없습니다.',
    steps: [
      { title: 'Vitral 설치', text: '터미널에서 한 줄 명령 설치를 실행하거나, .tar.gz를 내려받아 압축을 풀고 vitral을 실행합니다. 현재 사용자에게만 설치됩니다.' },
      { title: '데스크톱 환경 확인', text: 'x86-64 PC의 GNOME, KDE Plasma, Sway, Hyprland와 Raspberry Pi 4·5의 Raspberry Pi OS에서 작동합니다.' },
      { title: '기기 연결', text: '태블릿이나 핸드폰을 컴퓨터와 같은 Wi-Fi에 연결하거나 USB-C 케이블로 연결합니다.' },
      { title: 'QR 코드 스캔', text: 'Vitral을 열고 확장 또는 미러링을 고른 뒤, 기기로 QR 코드를 스캔합니다. 화면이 기기의 브라우저에서 열립니다.' },
      { title: '창 옮기기', text: '기기가 데스크톱의 모니터 한 대가 됩니다. 다른 모니터처럼 창을 옮기고, 터치하고 입력하세요.' },
    ],
    faq: [
      { q: 'Vitral은 Wayland에서 작동하나요?', a: '네. Vitral은 Wayland의 GNOME, KDE Plasma, Sway, Hyprland에서 작동합니다. GNOME에서는 PipeWire로, Sway와 Hyprland에서는 screencopy로 화면을 녹화합니다.' },
      { q: 'root나 커널 모듈이 필요한가요?', a: '아니요. Vitral은 사용자 공간에서만 실행되며 커널 모듈도 root도 쓰지 않습니다. 설치 프로그램은 사용자 자신의 폴더에 설치합니다.' },
      { q: 'Raspberry Pi를 컴퓨터나 화면으로 쓸 수 있나요?', a: '둘 다 가능합니다. Raspberry Pi OS를 쓰는 Raspberry Pi 4·5는 Vitral로 자신의 데스크톱을 공유할 수 있고, Chromium이 있는 Raspberry Pi는 다른 컴퓨터의 화면이 될 수 있습니다.' },
    ],
  },
  wireless: {
    nav: '무선 보조모니터',
    title: 'Wi-Fi·USB-C 무선 보조모니터 — Vitral',
    description: 'PC 화면을 Wi-Fi로 선 없이 태블릿이나 핸드폰에 확장하거나 미러링하세요. 더 안정적인 연결에는 USB-C. 암호화, 무료, 설치 불필요.',
    h1: 'Wi-Fi로 쓰는 무선 보조모니터',
    lead: 'Vitral은 Windows나 Linux PC의 화면을 로컬 Wi-Fi로 태블릿, 핸드폰, 노트북에 확장하거나 미러링합니다. 선이 필요 없고 기기에 아무것도 설치하지 않습니다. 더 안정적인 연결을 원하면 USB-C 케이블을 쓸 수 있습니다.',
    steps: [
      { title: 'PC에 Vitral 설치', text: 'Windows 10·11 또는 GNOME, KDE Plasma, Sway, Hyprland의 Linux에서 한 줄 명령 설치나 다운로드로 설치합니다.' },
      { title: '같은 Wi-Fi에 연결', text: 'PC와 기기를 같은 로컬 네트워크에 연결합니다. 화면은 암호화되어 둘 사이를 직접 오가며, 서버를 거치지 않습니다.' },
      { title: 'QR 코드 스캔', text: 'Vitral이 보여 주는 QR 코드를 기기로 스캔합니다. 브라우저에서 화면이 확장 또는 미러링으로 열립니다.' },
      { title: '소리와 터치', text: 'PC의 소리가 기기에서 나오고, 기기에서 터치, 스크롤, 입력을 할 수 있습니다.' },
      { title: '또는 USB-C 케이블', text: '더 안정적인 연결을 원하면 기기를 USB-C 케이블로 연결하고 기기에서 USB 테더링을 켜세요. Vitral이 Wi-Fi 대신 케이블을 씁니다.' },
    ],
    faq: [
      { q: '무선 연결은 안전한가요?', a: '네. Vitral은 ML-KEM-768과 X25519로 연결을 종단 간 암호화하고, 기기는 연결 전에 페어링하며, 암호화하지 않는 모드는 없습니다.' },
      { q: 'Wi-Fi 대신 USB-C 케이블을 쓰는 이유는?', a: 'USB-C 케이블은 Wi-Fi보다 빠르고 안정적입니다. 다른 기기와 공유하지 않고 데이터가 손실되지 않습니다. Vitral은 케이블을 스스로 인식하며 별도의 드라이버가 필요 없습니다.' },
      { q: '화면을 확장하지 않고 미러링할 수 있나요?', a: '네. Vitral에서는 기기마다 데스크톱을 확장하는 독립된 화면이나, PC에 이미 있는 화면의 복사본을 받을 수 있습니다.' },
    ],
  },
};

export default ko;
