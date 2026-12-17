// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const pl: GuidesCopy = {
  kicker: 'Poradniki',
  title: 'Poradniki krok po kroku.',
  steps: 'Kroki',
  faq: 'Pytania',
  more: 'Więcej poradników',
  download: 'Pobierz Vitral',
  home: 'Vitral',
  windows: {
    nav: 'Drugi monitor w Windows',
    title: 'Tablet jako drugi monitor w Windows 10 i 11 — Vitral',
    description:
      'Jak użyć tabletu, telefonu lub iPada jako drugiego monitora w Windows 10 i 11, przez Wi-Fi lub USB-C: zainstaluj Vitral, zeskanuj kod QR, rozszerz pulpit.',
    h1: 'Tablet lub telefon jako drugi monitor w Windows',
    lead: 'Vitral dodaje tablet, telefon, iPada lub laptopa do komputera z Windows 10 lub 11 jako kolejny monitor, przez Wi-Fi lub kabel USB-C. Urządzenie potrzebuje tylko przeglądarki: nic się na nim nie instaluje.',
    steps: [
      { title: 'Zainstaluj Vitral na komputerze', text: 'Uruchom instalator jednym poleceniem w PowerShell albo pobierz .zip, rozpakuj go i otwórz vitral.exe. Instalator nie wymaga uprawnień administratora. Rozszerzenie ekranu i otwarcie zapory wymagają jednorazowo uprawnień administratora.' },
      { title: 'Zezwól, jeśli Windows ostrzega', text: 'Ta beta nie jest jeszcze podpisana. Jeśli Windows pokaże „System Windows ochronił ten komputer”, kliknij „Więcej informacji”, a potem „Uruchom mimo to”.' },
      { title: 'Połącz urządzenie', text: 'Podłącz tablet lub telefon do tej samej sieci Wi-Fi co komputer albo połącz go kablem USB-C.' },
      { title: 'Zeskanuj kod QR', text: 'W Vitral wybierz rozszerzenie lub powielenie pulpitu i zeskanuj kod QR urządzeniem. Ekran otworzy się w jego przeglądarce.' },
      { title: 'Używaj go jak monitora', text: 'Windows widzi kolejny monitor: przeciągaj na niego okna, dotykaj i pisz na urządzeniu. Kolejne urządzenia dodasz tak samo.' },
    ],
    faq: [
      { q: 'Czy działa w Windows 10?', a: 'Tak. Vitral działa w Windows 10 i Windows 11 na komputerach x86-64, a tablet lub telefon służy jako drugi monitor w obu systemach.' },
      { q: 'Ile monitorów mogę dodać w Windows?', a: 'Z Vitral kilka urządzeń może jednocześnie być monitorami jednego komputera z Windows, każde osobnym ekranem. Ile z nich działa płynnie, zależy od komputera i Wi-Fi.' },
      { q: 'Dlaczego Windows ostrzega przy otwieraniu Vitral?', a: 'Ta beta Vitral nie jest jeszcze podpisana, więc Windows nie rozpoznaje wydawcy. Kod jest otwarty, a każdy plik można sprawdzić z opublikowaną sumą SHA-256.' },
    ],
  },
  linux: {
    nav: 'Drugi monitor w Linuksie',
    title: 'Drugi monitor dla Linuksa: GNOME, KDE Plasma, Sway, Hyprland',
    description:
      'Użyj tabletu, telefonu lub laptopa jako drugiego ekranu w Linuksie z GNOME, KDE Plasma, Sway lub Hyprland, przez Wi-Fi lub USB-C. Za darmo, open source.',
    h1: 'Tablet lub telefon jako drugi monitor w Linuksie',
    lead: 'Vitral dodaje tablet, telefon lub laptopa jako kolejny monitor pulpitu Linuksa z GNOME, KDE Plasma, Sway, Hyprland lub Raspberry Pi OS. Działa w przestrzeni użytkownika: bez modułu jądra i bez roota.',
    steps: [
      { title: 'Zainstaluj Vitral', text: 'Uruchom instalator jednym poleceniem w terminalu albo pobierz .tar.gz, rozpakuj go i uruchom vitral. Instaluje się tylko dla twojego użytkownika.' },
      { title: 'Sprawdź swój pulpit', text: 'Działają GNOME, KDE Plasma, Sway i Hyprland na komputerach x86-64 oraz Raspberry Pi OS na Raspberry Pi 4 lub 5.' },
      { title: 'Połącz urządzenie', text: 'Podłącz tablet lub telefon do tej samej sieci Wi-Fi co komputer albo połącz go kablem USB-C.' },
      { title: 'Zeskanuj kod QR', text: 'Otwórz Vitral, wybierz rozszerzenie lub powielenie pulpitu i zeskanuj kod QR urządzeniem. Ekran otworzy się w jego przeglądarce.' },
      { title: 'Przenieś na niego okna', text: 'Urządzenie jest kolejnym monitorem pulpitu: przenoś na nie okna jak na każdy monitor, dotykaj i pisz na nim.' },
    ],
    faq: [
      { q: 'Czy Vitral działa w Wayland?', a: 'Tak. Vitral działa w GNOME, KDE Plasma, Sway i Hyprland pod Wayland: w GNOME nagrywa ekran przez PipeWire, a w Sway i Hyprland przez screencopy.' },
      { q: 'Czy potrzebuję roota lub modułu jądra?', a: 'Nie. Vitral działa tylko w przestrzeni użytkownika, bez modułu jądra i bez roota, a instalator umieszcza go w folderach twojego użytkownika.' },
      { q: 'Czy Raspberry Pi może być komputerem albo ekranem?', a: 'Jednym i drugim. Raspberry Pi 4 lub 5 z Raspberry Pi OS może udostępnić swój pulpit przez Vitral, a Raspberry Pi z Chromium może być ekranem innego komputera.' },
    ],
  },
  wireless: {
    nav: 'Bezprzewodowy drugi monitor',
    title: 'Bezprzewodowy drugi monitor przez Wi-Fi lub USB-C — Vitral',
    description:
      'Rozszerz lub powiel ekran komputera na tablet lub telefon przez Wi-Fi, bez kabli, albo przez USB-C dla stabilniejszego połączenia. Szyfrowane i darmowe.',
    h1: 'Bezprzewodowy drugi ekran przez Wi-Fi',
    lead: 'Vitral rozszerza lub powiela ekran komputera z Windows lub Linux na tablet, telefon lub laptopa przez lokalną sieć Wi-Fi, bez kabli i bez instalowania czegokolwiek na urządzeniu. Kabel USB-C to opcja dla stabilniejszego połączenia.',
    steps: [
      { title: 'Zainstaluj Vitral na komputerze', text: 'W Windows 10 lub 11 albo w Linuksie z GNOME, KDE Plasma, Sway lub Hyprland, instalatorem jednym poleceniem lub z pobranego pliku.' },
      { title: 'Ta sama sieć Wi-Fi', text: 'Połącz komputer i urządzenie z tą samą siecią lokalną. Ekran płynie prosto między nimi, zaszyfrowany, nigdy przez serwer.' },
      { title: 'Zeskanuj kod QR', text: 'Zeskanuj urządzeniem kod QR wyświetlony przez Vitral. Jego przeglądarka otworzy ekran, rozszerzony lub powielony.' },
      { title: 'Słuchaj i dotykaj', text: 'Dźwięk komputera gra na urządzeniu, a ty możesz na nim dotykać, przewijać i pisać.' },
      { title: 'Albo kabel USB-C', text: 'Dla stabilniejszego połączenia podłącz urządzenie kablem USB-C i włącz w nim tethering USB: Vitral użyje wtedy kabla, bez Wi-Fi.' },
    ],
    faq: [
      { q: 'Czy połączenie bezprzewodowe jest bezpieczne?', a: 'Tak. Vitral szyfruje połączenie end-to-end za pomocą ML-KEM-768 i X25519, urządzenia są parowane przed połączeniem i nie istnieje tryb bez szyfrowania.' },
      { q: 'Dlaczego kabel USB-C zamiast Wi-Fi?', a: 'Kabel USB-C jest szybszy i stabilniejszy niż Wi-Fi: nie dzieli go żadne inne urządzenie i nic się w nim nie gubi. Vitral sam rozpoznaje kabel i nie potrzebuje do niego sterownika.' },
      { q: 'Czy mogę powielić ekran zamiast go rozszerzać?', a: 'Tak. Z Vitral każde urządzenie może dostać własny ekran, który rozszerza pulpit, albo kopię ekranu, który komputer już ma.' },
    ],
  },
};

export default pl;
