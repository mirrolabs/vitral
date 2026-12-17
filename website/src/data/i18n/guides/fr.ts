// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const fr: GuidesCopy = {
  kicker: 'Guides',
  title: 'Guides pas à pas.',
  steps: 'Étapes',
  faq: 'Questions',
  more: 'Autres guides',
  download: 'Télécharger Vitral',
  home: 'Vitral',
  windows: {
    nav: 'Second écran sous Windows',
    title: 'Tablette comme second écran sous Windows 10 et 11 — Vitral',
    description:
      'Une tablette, un téléphone ou un iPad comme second écran sous Windows 10 et 11, en Wi-Fi ou USB-C : installez Vitral, scannez le QR, étendez le bureau.',
    h1: 'Utiliser une tablette ou un téléphone comme second écran sous Windows',
    lead: 'Vitral ajoute une tablette, un téléphone, un iPad ou un portable à un PC Windows 10 ou 11 comme un moniteur de plus, en Wi-Fi ou par câble USB-C. L’appareil n’a besoin que de son navigateur : rien n’y est installé.',
    steps: [
      { title: 'Installez Vitral sur le PC', text: 'Lancez l’installation en une commande dans PowerShell, ou téléchargez le .zip, décompressez-le et ouvrez vitral.exe. L’installation ne demande pas de droits d’administrateur. Étendre l’écran et ouvrir le pare-feu demandent une fois des droits d’administrateur.' },
      { title: 'Autorisez-le si Windows avertit', text: 'Cette bêta n’est pas encore signée. Si Windows affiche « Windows a protégé votre ordinateur », cliquez sur « Informations complémentaires », puis sur « Exécuter quand même ».' },
      { title: 'Connectez l’appareil', text: 'Mettez la tablette ou le téléphone sur le même réseau Wi-Fi que le PC, ou branchez-le avec un câble USB-C.' },
      { title: 'Scannez le QR code', text: 'Dans Vitral, choisissez d’étendre le bureau ou de le dupliquer, puis scannez le QR code avec l’appareil. L’écran s’ouvre dans son navigateur.' },
      { title: 'Utilisez-le comme moniteur', text: 'Windows voit un moniteur de plus : glissez-y des fenêtres, touchez et tapez sur l’appareil. Ajoutez d’autres appareils de la même façon.' },
    ],
    faq: [
      { q: 'Est-ce que ça marche sous Windows 10 ?', a: 'Oui. Vitral fonctionne sous Windows 10 et Windows 11 sur PC x86-64, et une tablette ou un téléphone sert de second écran sur les deux.' },
      { q: 'Combien d’écrans puis-je ajouter sous Windows ?', a: 'Avec Vitral, plusieurs appareils peuvent être les moniteurs d’un même PC Windows en même temps, chacun son propre écran. Combien restent fluides dépend de l’ordinateur et du Wi-Fi.' },
      { q: 'Pourquoi Windows avertit-il à l’ouverture de Vitral ?', a: 'Cette bêta de Vitral n’est pas encore signée, donc Windows ne reconnaît pas l’éditeur. Le code est ouvert et chaque téléchargement peut être vérifié avec son SHA-256 publié.' },
    ],
  },
  linux: {
    nav: 'Second écran sous Linux',
    title: 'Second écran pour Linux : GNOME, KDE Plasma, Sway, Hyprland',
    description:
      'Une tablette, un téléphone ou un portable comme second écran sous Linux avec GNOME, KDE Plasma, Sway ou Hyprland, en Wi-Fi ou USB-C. Gratuit, libre.',
    h1: 'Une tablette ou un téléphone comme second écran sous Linux',
    lead: 'Vitral ajoute une tablette, un téléphone ou un portable comme un moniteur de plus d’un bureau Linux sous GNOME, KDE Plasma, Sway, Hyprland ou Raspberry Pi OS. Il tourne en espace utilisateur : sans module noyau et sans root.',
    steps: [
      { title: 'Installez Vitral', text: 'Lancez l’installation en une commande dans un terminal, ou téléchargez le .tar.gz, décompressez-le et lancez vitral. Il s’installe pour votre utilisateur seulement.' },
      { title: 'Vérifiez votre bureau', text: 'GNOME, KDE Plasma, Sway et Hyprland sur PC x86-64 fonctionnent, ainsi que Raspberry Pi OS sur un Raspberry Pi 4 ou 5.' },
      { title: 'Connectez l’appareil', text: 'Mettez la tablette ou le téléphone sur le même réseau Wi-Fi que l’ordinateur, ou branchez-le avec un câble USB-C.' },
      { title: 'Scannez le QR code', text: 'Ouvrez Vitral, choisissez d’étendre le bureau ou de le dupliquer, et scannez le QR code avec l’appareil. L’écran s’ouvre dans son navigateur.' },
      { title: 'Déplacez-y des fenêtres', text: 'L’appareil est un moniteur de plus du bureau : déplacez-y des fenêtres comme sur n’importe quel moniteur, touchez et tapez dessus.' },
    ],
    faq: [
      { q: 'Vitral fonctionne-t-il sous Wayland ?', a: 'Oui. Vitral fonctionne sous GNOME, KDE Plasma, Sway et Hyprland avec Wayland : sous GNOME il enregistre l’écran via PipeWire, sous Sway et Hyprland via screencopy.' },
      { q: 'Faut-il les droits root ou un module noyau ?', a: 'Non. Vitral tourne uniquement en espace utilisateur, sans module noyau ni root, et son installation le place dans les dossiers de votre propre utilisateur.' },
      { q: 'Un Raspberry Pi peut-il être l’ordinateur ou l’écran ?', a: 'Les deux. Un Raspberry Pi 4 ou 5 sous Raspberry Pi OS peut partager son bureau avec Vitral, et un Raspberry Pi avec Chromium peut être l’écran d’un autre ordinateur.' },
    ],
  },
  wireless: {
    nav: 'Écran sans fil',
    title: 'Second écran sans fil en Wi-Fi ou USB-C — Vitral',
    description:
      'Étendez ou dupliquez l’écran du PC sur une tablette ou un téléphone en Wi-Fi, sans câble, ou en USB-C pour une liaison plus stable. Chiffré, gratuit.',
    h1: 'Un second écran sans fil en Wi-Fi',
    lead: 'Vitral étend ou duplique l’écran d’un PC Windows ou Linux sur une tablette, un téléphone ou un portable via le réseau Wi-Fi local, sans câble et sans rien installer sur l’appareil. Un câble USB-C est une option pour une liaison plus stable.',
    steps: [
      { title: 'Installez Vitral sur le PC', text: 'Sous Windows 10 ou 11, ou sous Linux avec GNOME, KDE Plasma, Sway ou Hyprland, avec l’installation en une commande ou le téléchargement.' },
      { title: 'Rejoignez le même Wi-Fi', text: 'Connectez le PC et l’appareil au même réseau local. L’écran passe directement de l’un à l’autre, chiffré, jamais par un serveur.' },
      { title: 'Scannez le QR code', text: 'Scannez avec l’appareil le QR code affiché par Vitral. Son navigateur ouvre l’écran, étendu ou dupliqué.' },
      { title: 'Écoutez et touchez', text: 'Le son du PC sort sur l’appareil, et vous pouvez toucher, faire défiler et taper dessus.' },
      { title: 'Ou utilisez un câble USB-C', text: 'Pour une liaison plus stable, branchez l’appareil avec un câble USB-C et activez-y le partage de connexion USB : Vitral utilise alors le câble, sans Wi-Fi.' },
    ],
    faq: [
      { q: 'La connexion sans fil est-elle sûre ?', a: 'Oui. Vitral chiffre la liaison de bout en bout avec ML-KEM-768 et X25519, les appareils s’appairent avant de se connecter et il n’existe pas de mode non chiffré.' },
      { q: 'Pourquoi un câble USB-C plutôt que le Wi-Fi ?', a: 'Un câble USB-C est plus rapide et plus stable que le Wi-Fi : aucun autre appareil ne le partage et rien ne s’y perd. Vitral reconnaît le câble tout seul et n’a besoin d’aucun pilote pour lui.' },
      { q: 'Puis-je dupliquer l’écran au lieu de l’étendre ?', a: 'Oui. Avec Vitral, chaque appareil peut recevoir son propre écran, qui étend le bureau, ou une copie d’un écran que le PC a déjà.' },
    ],
  },
};

export default fr;
