// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const it: GuidesCopy = {
  kicker: 'Guide',
  title: 'Guide passo passo.',
  steps: 'Passi',
  faq: 'Domande',
  more: 'Altre guide',
  download: 'Scarica Vitral',
  home: 'Vitral',
  windows: {
    nav: 'Secondo monitor su Windows',
    title: 'Tablet come secondo monitor su Windows 10 e 11 — Vitral',
    description:
      'Come usare tablet, telefono o iPad come secondo monitor su Windows 10 e 11, via Wi-Fi o USB-C: installa Vitral, scansiona un QR ed estendi il desktop.',
    h1: 'Usa un tablet o un telefono come secondo monitor su Windows',
    lead: 'Vitral aggiunge un tablet, un telefono, un iPad o un portatile a un PC con Windows 10 o 11 come monitor in più, via Wi-Fi o cavo USB-C. Il dispositivo ha bisogno solo del browser: non vi si installa nulla.',
    steps: [
      { title: 'Installa Vitral sul PC', text: 'Esegui l’installer a un solo comando in PowerShell, oppure scarica lo .zip, estrailo e apri vitral.exe. L’installer non richiede i permessi di amministratore. Estendere lo schermo e aprire il firewall richiedono una volta i permessi di amministratore.' },
      { title: 'Consentilo se Windows avvisa', text: 'Questa beta non è ancora firmata. Se Windows mostra “PC protetto da Windows”, fai clic su “Ulteriori informazioni”, poi su “Esegui comunque”.' },
      { title: 'Collega il dispositivo', text: 'Metti il tablet o il telefono sulla stessa rete Wi-Fi del PC, oppure collegalo con un cavo USB-C.' },
      { title: 'Scansiona il codice QR', text: 'In Vitral scegli se estendere il desktop o duplicarlo, poi scansiona il codice QR con il dispositivo. Lo schermo si apre nel suo browser.' },
      { title: 'Usalo come monitor', text: 'Windows vede un monitor in più: trascinaci le finestre, tocca e scrivi dal dispositivo. Aggiungi altri dispositivi allo stesso modo.' },
    ],
    faq: [
      { q: 'Funziona su Windows 10?', a: 'Sì. Vitral funziona su Windows 10 e Windows 11 su PC x86-64, e un tablet o un telefono fa da secondo monitor su entrambi.' },
      { q: 'Quanti monitor posso aggiungere su Windows?', a: 'Con Vitral più dispositivi possono essere monitor dello stesso PC Windows contemporaneamente, ognuno uno schermo a sé. Quanti restano fluidi dipende dal computer e dal Wi-Fi.' },
      { q: 'Perché Windows avvisa quando apro Vitral?', a: 'Questa beta di Vitral non è ancora firmata, quindi Windows non riconosce l’editore. Il codice è aperto e ogni download si può verificare con il suo SHA-256 pubblicato.' },
    ],
  },
  linux: {
    nav: 'Secondo monitor su Linux',
    title: 'Secondo monitor per Linux: GNOME, KDE Plasma, Sway, Hyprland',
    description:
      'Come usare tablet, telefono o portatile come secondo schermo di Linux su GNOME, KDE Plasma, Sway o Hyprland, via Wi-Fi o USB-C. Gratis, open source.',
    h1: 'Un tablet o un telefono come secondo monitor su Linux',
    lead: 'Vitral aggiunge un tablet, un telefono o un portatile come monitor in più di un desktop Linux con GNOME, KDE Plasma, Sway, Hyprland o Raspberry Pi OS. Gira nello spazio utente: senza modulo del kernel e senza root.',
    steps: [
      { title: 'Installa Vitral', text: 'Esegui l’installer a un solo comando in un terminale, oppure scarica il .tar.gz, estrailo ed esegui vitral. Si installa solo per il tuo utente.' },
      { title: 'Controlla il desktop', text: 'Funzionano GNOME, KDE Plasma, Sway e Hyprland su PC x86-64, e Raspberry Pi OS su un Raspberry Pi 4 o 5.' },
      { title: 'Collega il dispositivo', text: 'Metti il tablet o il telefono sulla stessa rete Wi-Fi del computer, oppure collegalo con un cavo USB-C.' },
      { title: 'Scansiona il codice QR', text: 'Apri Vitral, scegli se estendere il desktop o duplicarlo e scansiona il codice QR con il dispositivo. Lo schermo si apre nel suo browser.' },
      { title: 'Spostaci le finestre', text: 'Il dispositivo è un monitor in più del desktop: spostaci le finestre come su qualsiasi monitor, tocca e scrivi su di esso.' },
    ],
    faq: [
      { q: 'Vitral funziona su Wayland?', a: 'Sì. Vitral funziona su GNOME, KDE Plasma, Sway e Hyprland con Wayland: su GNOME registra lo schermo tramite PipeWire, su Sway e Hyprland tramite screencopy.' },
      { q: 'Servono root o un modulo del kernel?', a: 'No. Vitral gira solo nello spazio utente, senza modulo del kernel né root, e l’installer lo mette nelle cartelle del tuo utente.' },
      { q: 'Un Raspberry Pi può essere il computer o lo schermo?', a: 'Entrambi. Un Raspberry Pi 4 o 5 con Raspberry Pi OS può condividere il suo desktop con Vitral, e un Raspberry Pi con Chromium può essere lo schermo di un altro computer.' },
    ],
  },
  wireless: {
    nav: 'Secondo schermo wireless',
    title: 'Secondo schermo wireless via Wi-Fi o USB-C — Vitral',
    description:
      'Estendi o duplica lo schermo del PC su tablet o telefono via Wi-Fi, senza cavi, o via USB-C per un collegamento più stabile. Cifrato e gratis.',
    h1: 'Un secondo schermo wireless via Wi-Fi',
    lead: 'Vitral estende o duplica lo schermo di un PC Windows o Linux su un tablet, un telefono o un portatile tramite la rete Wi-Fi locale, senza cavi e senza installare nulla sul dispositivo. Un cavo USB-C è un’opzione per un collegamento più stabile.',
    steps: [
      { title: 'Installa Vitral sul PC', text: 'Su Windows 10 o 11, o su Linux con GNOME, KDE Plasma, Sway o Hyprland, con l’installer a un solo comando o il download.' },
      { title: 'Usa la stessa Wi-Fi', text: 'Collega PC e dispositivo alla stessa rete locale. Lo schermo viaggia diretto tra loro, cifrato, mai attraverso un server.' },
      { title: 'Scansiona il codice QR', text: 'Scansiona con il dispositivo il codice QR mostrato da Vitral. Il suo browser apre lo schermo, esteso o duplicato.' },
      { title: 'Ascolta e tocca', text: 'L’audio del PC suona sul dispositivo, e puoi toccare, scorrere e scrivere su di esso.' },
      { title: 'Oppure un cavo USB-C', text: 'Per un collegamento più stabile, collega il dispositivo con un cavo USB-C e attiva il tethering USB: Vitral usa allora il cavo, senza Wi-Fi.' },
    ],
    faq: [
      { q: 'Il collegamento wireless è sicuro?', a: 'Sì. Vitral cifra il collegamento end-to-end con ML-KEM-768 e X25519, i dispositivi si associano prima di collegarsi e non esiste una modalità non cifrata.' },
      { q: 'Perché usare un cavo USB-C invece del Wi-Fi?', a: 'Un cavo USB-C è più veloce e stabile del Wi-Fi: nessun altro dispositivo lo condivide e nulla vi si perde. Vitral riconosce il cavo da solo e non richiede driver.' },
      { q: 'Posso duplicare lo schermo invece di estenderlo?', a: 'Sì. Con Vitral ogni dispositivo può ricevere uno schermo proprio, che estende il desktop, o una copia di uno schermo che il PC ha già.' },
    ],
  },
};

export default it;
