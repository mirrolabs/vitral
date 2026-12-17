// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const id: GuidesCopy = {
  kicker: 'Panduan',
  title: 'Panduan langkah demi langkah.',
  steps: 'Langkah',
  faq: 'Pertanyaan',
  more: 'Panduan lainnya',
  download: 'Unduh Vitral',
  home: 'Vitral',
  windows: {
    nav: 'Monitor kedua di Windows',
    title: 'Tablet jadi monitor kedua di Windows 10 dan 11 — Vitral',
    description:
      'Cara menjadikan tablet, HP, atau iPad monitor kedua di Windows 10 dan 11 lewat Wi-Fi atau USB-C: pasang Vitral, pindai kode QR, perluas desktop.',
    h1: 'Jadikan tablet atau HP monitor kedua di Windows',
    lead: 'Vitral menambahkan tablet, HP, iPad, atau laptop ke PC Windows 10 atau 11 sebagai satu monitor lagi, lewat Wi-Fi atau kabel USB-C. Perangkat hanya butuh browsernya: tidak ada yang dipasang di sana.',
    steps: [
      { title: 'Pasang Vitral di PC', text: 'Jalankan pemasang satu perintah di PowerShell, atau unduh .zip, ekstrak, lalu buka vitral.exe. Pemasang tidak butuh hak administrator. Memperluas layar dan membuka firewall meminta hak administrator satu kali.' },
      { title: 'Izinkan jika Windows memperingatkan', text: 'Beta ini belum ditandatangani. Jika Windows menampilkan “Windows melindungi PC Anda”, klik “Info selengkapnya”, lalu “Tetap jalankan”.' },
      { title: 'Hubungkan perangkat', text: 'Sambungkan tablet atau HP ke Wi-Fi yang sama dengan PC, atau hubungkan dengan kabel USB-C.' },
      { title: 'Pindai kode QR', text: 'Di Vitral, pilih memperluas (extend) atau mencerminkan (mirror) desktop, lalu pindai kode QR dengan perangkat. Layar terbuka di browsernya.' },
      { title: 'Pakai sebagai monitor', text: 'Windows melihat satu monitor lagi: seret jendela ke sana, sentuh dan ketik di perangkat. Tambahkan perangkat lain dengan cara yang sama.' },
    ],
    faq: [
      { q: 'Apakah bisa di Windows 10?', a: 'Bisa. Vitral berjalan di Windows 10 dan Windows 11 pada PC x86-64, dan tablet atau HP bisa jadi monitor kedua di keduanya.' },
      { q: 'Berapa monitor yang bisa ditambahkan di Windows?', a: 'Dengan Vitral, beberapa perangkat bisa menjadi monitor satu PC Windows sekaligus, masing-masing layar sendiri. Berapa yang tetap lancar tergantung pada komputer dan Wi-Fi.' },
      { q: 'Mengapa Windows memperingatkan saat membuka Vitral?', a: 'Beta Vitral ini belum ditandatangani, jadi Windows tidak mengenali penerbitnya. Kodenya terbuka dan setiap unduhan bisa dicek dengan SHA-256 yang dipublikasikan.' },
    ],
  },
  linux: {
    nav: 'Monitor kedua di Linux',
    title: 'Monitor kedua untuk Linux: GNOME, KDE Plasma, Sway, Hyprland',
    description:
      'Cara menjadikan tablet, HP, atau laptop layar kedua untuk Linux di GNOME, KDE Plasma, Sway, atau Hyprland lewat Wi-Fi atau USB-C. Gratis, open source.',
    h1: 'Tablet atau HP jadi monitor kedua di Linux',
    lead: 'Vitral menambahkan tablet, HP, atau laptop sebagai satu monitor lagi di desktop Linux dengan GNOME, KDE Plasma, Sway, Hyprland, atau Raspberry Pi OS. Berjalan di ruang pengguna: tanpa modul kernel dan tanpa root.',
    steps: [
      { title: 'Pasang Vitral', text: 'Jalankan pemasang satu perintah di terminal, atau unduh .tar.gz, ekstrak, lalu jalankan vitral. Terpasang hanya untuk pengguna Anda.' },
      { title: 'Cek desktop Anda', text: 'GNOME, KDE Plasma, Sway, dan Hyprland di PC x86-64 didukung, juga Raspberry Pi OS di Raspberry Pi 4 atau 5.' },
      { title: 'Hubungkan perangkat', text: 'Sambungkan tablet atau HP ke Wi-Fi yang sama dengan komputer, atau hubungkan dengan kabel USB-C.' },
      { title: 'Pindai kode QR', text: 'Buka Vitral, pilih extend atau mirror, lalu pindai kode QR dengan perangkat. Layar terbuka di browsernya.' },
      { title: 'Pindahkan jendela ke sana', text: 'Perangkat menjadi satu monitor lagi di desktop: pindahkan jendela ke sana seperti ke monitor mana pun, sentuh dan ketik di sana.' },
    ],
    faq: [
      { q: 'Apakah Vitral berjalan di Wayland?', a: 'Ya. Vitral berjalan di GNOME, KDE Plasma, Sway, dan Hyprland dengan Wayland: di GNOME merekam layar lewat PipeWire, di Sway dan Hyprland lewat screencopy.' },
      { q: 'Apakah perlu root atau modul kernel?', a: 'Tidak. Vitral hanya berjalan di ruang pengguna, tanpa modul kernel dan tanpa root, dan pemasangnya menaruhnya di folder pengguna Anda sendiri.' },
      { q: 'Bisakah Raspberry Pi jadi komputer atau layarnya?', a: 'Keduanya bisa. Raspberry Pi 4 atau 5 dengan Raspberry Pi OS bisa membagikan desktopnya lewat Vitral, dan Raspberry Pi dengan Chromium bisa menjadi layar komputer lain.' },
    ],
  },
  wireless: {
    nav: 'Layar kedua wireless',
    title: 'Layar kedua wireless lewat Wi-Fi atau USB-C — Vitral',
    description:
      'Perluas atau cerminkan layar PC ke tablet atau HP lewat Wi-Fi tanpa kabel, atau USB-C untuk koneksi lebih stabil. Terenkripsi, gratis, tanpa instalasi.',
    h1: 'Layar kedua wireless lewat Wi-Fi',
    lead: 'Vitral memperluas atau mencerminkan layar PC Windows atau Linux ke tablet, HP, atau laptop lewat jaringan Wi-Fi lokal, tanpa kabel dan tanpa memasang apa pun di perangkat. Kabel USB-C adalah pilihan untuk koneksi yang lebih stabil.',
    steps: [
      { title: 'Pasang Vitral di PC', text: 'Di Windows 10 atau 11, atau di Linux dengan GNOME, KDE Plasma, Sway, atau Hyprland, dengan pemasang satu perintah atau unduhan.' },
      { title: 'Gunakan Wi-Fi yang sama', text: 'Sambungkan PC dan perangkat ke jaringan lokal yang sama. Layar dikirim langsung di antara keduanya, terenkripsi, tidak pernah lewat server.' },
      { title: 'Pindai kode QR', text: 'Pindai kode QR yang ditampilkan Vitral dengan perangkat. Browsernya membuka layar, diperluas atau dicerminkan.' },
      { title: 'Dengar dan sentuh', text: 'Suara PC diputar di perangkat, dan Anda bisa menyentuh, menggulir, dan mengetik di sana.' },
      { title: 'Atau kabel USB-C', text: 'Untuk koneksi lebih stabil, hubungkan perangkat dengan kabel USB-C dan aktifkan tethering USB di perangkat: Vitral lalu memakai kabel, tanpa Wi-Fi.' },
    ],
    faq: [
      { q: 'Apakah koneksi wireless-nya aman?', a: 'Ya. Vitral mengenkripsi koneksi end-to-end dengan ML-KEM-768 dan X25519, perangkat dipasangkan sebelum terhubung, dan tidak ada mode tanpa enkripsi.' },
      { q: 'Mengapa memakai kabel USB-C, bukan Wi-Fi?', a: 'Kabel USB-C lebih cepat dan stabil daripada Wi-Fi: tidak dipakai bersama perangkat lain dan tidak ada data yang hilang. Vitral mengenali kabel sendiri dan tidak butuh driver.' },
      { q: 'Bisakah layar dicerminkan, bukan diperluas?', a: 'Bisa. Dengan Vitral setiap perangkat bisa mendapat layar sendiri yang memperluas desktop, atau salinan layar yang sudah dimiliki PC.' },
    ],
  },
};

export default id;
