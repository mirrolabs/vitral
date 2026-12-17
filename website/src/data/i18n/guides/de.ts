// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const de: GuidesCopy = {
  kicker: 'Anleitungen',
  title: 'Schritt-für-Schritt-Anleitungen.',
  steps: 'Schritte',
  faq: 'Fragen',
  more: 'Weitere Anleitungen',
  download: 'Vitral herunterladen',
  home: 'Vitral',
  windows: {
    nav: 'Zweiter Monitor unter Windows',
    title: 'Tablet als zweiter Monitor unter Windows 10 und 11 — Vitral',
    description:
      'Tablet, Handy oder iPad als zweiter Monitor unter Windows 10 und 11, per WLAN oder USB-C: Vitral installieren, QR-Code scannen, Desktop erweitern.',
    h1: 'Tablet oder Handy als zweiten Monitor unter Windows nutzen',
    lead: 'Vitral fügt einem PC mit Windows 10 oder 11 ein Tablet, Handy, iPad oder einen Laptop als weiteren Monitor hinzu, per WLAN oder USB-C-Kabel. Das Gerät braucht nur seinen Browser: Darauf wird nichts installiert.',
    steps: [
      { title: 'Vitral auf dem PC installieren', text: 'Führe die Ein-Befehl-Installation in PowerShell aus, oder lade die .zip herunter, entpacke sie und öffne vitral.exe. Die Installation braucht keine Administratorrechte. Das Erweitern des Bildschirms und das Öffnen der Firewall fragen einmalig nach Administratorrechten.' },
      { title: 'Zulassen, wenn Windows warnt', text: 'Diese Beta ist noch nicht signiert. Zeigt Windows „Der Computer wurde durch Windows geschützt“, klicke auf „Weitere Informationen“ und dann auf „Trotzdem ausführen“.' },
      { title: 'Gerät verbinden', text: 'Bring das Tablet oder Handy ins selbe WLAN wie den PC, oder verbinde es mit einem USB-C-Kabel.' },
      { title: 'QR-Code scannen', text: 'Wähle in Vitral, ob der Desktop erweitert oder gespiegelt wird, und scanne den QR-Code mit dem Gerät. Der Bildschirm öffnet sich in seinem Browser.' },
      { title: 'Als Monitor nutzen', text: 'Windows sieht einen weiteren Monitor: Zieh Fenster darauf, tippe und schreibe auf dem Gerät. Weitere Geräte kommen genauso dazu.' },
    ],
    faq: [
      { q: 'Funktioniert es unter Windows 10?', a: 'Ja. Vitral läuft unter Windows 10 und Windows 11 auf x86-64-PCs, und ein Tablet oder Handy dient auf beiden als zweiter Monitor.' },
      { q: 'Wie viele Monitore kann ich unter Windows hinzufügen?', a: 'Mit Vitral können mehrere Geräte gleichzeitig Monitore desselben Windows-PCs sein, jedes ein eigener Bildschirm. Wie viele flüssig laufen, hängt vom Computer und vom WLAN ab.' },
      { q: 'Warum warnt Windows beim Öffnen von Vitral?', a: 'Diese Beta von Vitral ist noch nicht signiert, daher erkennt Windows den Herausgeber nicht. Der Code ist offen, und jeder Download lässt sich mit seinem veröffentlichten SHA-256 prüfen.' },
    ],
  },
  linux: {
    nav: 'Zweiter Monitor unter Linux',
    title: 'Zweiter Monitor für Linux: GNOME, KDE Plasma, Sway, Hyprland',
    description:
      'Tablet, Handy oder Laptop als zweiter Bildschirm unter Linux mit GNOME, KDE Plasma, Sway oder Hyprland, per WLAN oder USB-C. Kostenlos, Open Source.',
    h1: 'Tablet oder Handy als zweiter Monitor unter Linux',
    lead: 'Vitral fügt ein Tablet, Handy oder einen Laptop als weiteren Monitor eines Linux-Desktops mit GNOME, KDE Plasma, Sway, Hyprland oder Raspberry Pi OS hinzu. Es läuft im User-Space: ohne Kernelmodul und ohne Root.',
    steps: [
      { title: 'Vitral installieren', text: 'Führe die Ein-Befehl-Installation im Terminal aus, oder lade die .tar.gz herunter, entpacke sie und starte vitral. Es wird nur für deinen Benutzer installiert.' },
      { title: 'Desktop prüfen', text: 'GNOME, KDE Plasma, Sway und Hyprland auf x86-64-PCs funktionieren, ebenso Raspberry Pi OS auf einem Raspberry Pi 4 oder 5.' },
      { title: 'Gerät verbinden', text: 'Bring das Tablet oder Handy ins selbe WLAN wie den Computer, oder verbinde es mit einem USB-C-Kabel.' },
      { title: 'QR-Code scannen', text: 'Öffne Vitral, wähle Erweitern oder Spiegeln und scanne den QR-Code mit dem Gerät. Der Bildschirm öffnet sich in seinem Browser.' },
      { title: 'Fenster darauf ziehen', text: 'Das Gerät ist ein weiterer Monitor des Desktops: Zieh Fenster darauf wie auf jeden Monitor, tippe und schreibe darauf.' },
    ],
    faq: [
      { q: 'Funktioniert Vitral unter Wayland?', a: 'Ja. Vitral funktioniert unter GNOME, KDE Plasma, Sway und Hyprland mit Wayland: Unter GNOME nimmt es den Bildschirm über PipeWire auf, unter Sway und Hyprland über screencopy.' },
      { q: 'Brauche ich Root oder ein Kernelmodul?', a: 'Nein. Vitral läuft nur im User-Space, ohne Kernelmodul und ohne Root, und die Installation legt es in die Ordner deines eigenen Benutzers.' },
      { q: 'Kann ein Raspberry Pi Computer oder Bildschirm sein?', a: 'Beides. Ein Raspberry Pi 4 oder 5 mit Raspberry Pi OS kann seinen Desktop mit Vitral teilen, und ein Raspberry Pi mit Chromium kann Bildschirm eines anderen Computers sein.' },
    ],
  },
  wireless: {
    nav: 'Kabelloser zweiter Bildschirm',
    title: 'Kabelloser zweiter Bildschirm per WLAN oder USB-C — Vitral',
    description:
      'Erweitere oder spiegle den Bildschirm deines PCs per WLAN auf Tablet oder Handy, oder per USB-C für eine stabilere Verbindung. Verschlüsselt, kostenlos.',
    h1: 'Ein kabelloser zweiter Bildschirm per WLAN',
    lead: 'Vitral erweitert oder spiegelt den Bildschirm eines Windows- oder Linux-PCs über das lokale WLAN auf ein Tablet, Handy oder einen Laptop, ohne Kabel und ohne Installation auf dem Gerät. Ein USB-C-Kabel ist eine Option für eine stabilere Verbindung.',
    steps: [
      { title: 'Vitral auf dem PC installieren', text: 'Unter Windows 10 oder 11, oder unter Linux mit GNOME, KDE Plasma, Sway oder Hyprland, per Ein-Befehl-Installation oder Download.' },
      { title: 'Ins selbe WLAN', text: 'Verbinde PC und Gerät mit demselben lokalen Netz. Der Bildschirm geht direkt zwischen ihnen, verschlüsselt, nie über einen Server.' },
      { title: 'QR-Code scannen', text: 'Scanne mit dem Gerät den QR-Code, den Vitral zeigt. Sein Browser öffnet den Bildschirm, erweitert oder gespiegelt.' },
      { title: 'Hören und tippen', text: 'Der Ton des PCs spielt auf dem Gerät, und du kannst darauf tippen, scrollen und schreiben.' },
      { title: 'Oder ein USB-C-Kabel', text: 'Für eine stabilere Verbindung schließ das Gerät per USB-C-Kabel an und schalte dort USB-Tethering ein: Vitral nutzt dann das Kabel, ohne WLAN.' },
    ],
    faq: [
      { q: 'Ist die kabellose Verbindung sicher?', a: 'Ja. Vitral verschlüsselt die Verbindung Ende-zu-Ende mit ML-KEM-768 und X25519, Geräte werden vor dem Verbinden gekoppelt, und einen unverschlüsselten Modus gibt es nicht.' },
      { q: 'Warum ein USB-C-Kabel statt WLAN?', a: 'Ein USB-C-Kabel ist schneller und stabiler als WLAN: Kein anderes Gerät teilt es, und nichts geht darauf verloren. Vitral erkennt das Kabel selbst und braucht keinen Treiber dafür.' },
      { q: 'Kann ich den Bildschirm spiegeln statt erweitern?', a: 'Ja. Mit Vitral kann jedes Gerät einen eigenen Bildschirm bekommen, der den Desktop erweitert, oder eine Kopie eines Bildschirms, den der PC schon hat.' },
    ],
  },
};

export default de;
