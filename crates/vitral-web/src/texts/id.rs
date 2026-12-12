// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in Indonesian.

use super::Texts;

pub const ID: Texts = Texts {
    waiting: "Menghubungkan…",
    code_hint: "Ketik kode ini di komputer",
    disconnected: "Menghubungkan ulang…",
    unreached: "Menghubungkan ulang…",
    network_refused: "Browser ini tidak mengizinkan halaman menjangkau perangkat di jaringan \
                      Anda. Buka halaman komputer itu sendiri dengan tombol di bawah, yang \
                      tidak memerlukan izin; atau izinkan di sini: klik ikon di kiri alamat, \
                      lalu Setelan situs, Akses jaringan lokal, Izinkan. Halaman lalu \
                      terhubung dengan sendirinya.",
    network_refused_phone: "Browser ini tidak mengizinkan halaman menjangkau perangkat di \
                            jaringan Anda. Buka halaman komputer itu sendiri dengan tombol di \
                            bawah, yang tidak memerlukan izin; atau izinkan di sini: buka menu \
                            browser (⋮), Setelan, Setelan situs, Akses jaringan lokal, lalu \
                            izinkan situs ini. Halaman lalu terhubung dengan sendirinya.",
    network_ask: "Browser menanyakan apakah halaman ini boleh menjangkau perangkat di jaringan \
                  Anda: ketuk Izinkan, dan halaman terhubung dengan sendirinya. Jika tidak ada \
                  pertanyaan, buka halaman komputer.",
    open_computer: "Buka halaman komputer",
    failed: "Koneksi gagal",
    scan: "Pindai kode QR yang ditampilkan komputer untuk terhubung.",
    stopped: "Komputer berhenti membagikan layarnya.",
    preparing: "Menyiapkan…",
    replaced: "Perangkat lain mengambil layar ini.",
    take_back: "Ambil kembali",
    replaced_by_tab: "Vitral terbuka di tab lain browser ini.",
    use_here: "Gunakan di sini",
    unpaired: "Penyambungan tidak selesai: kode tidak diketik tepat waktu, salah, atau \
               perangkat lain meminta disambungkan.",
    new_code: "Tampilkan kode baru",
    ended: "Terputus.",
    lost: "Koneksi ke komputer terputus.",
    not_found: "Komputer tidak ditemukan. Pastikan Vitral masih berbagi layar dan keduanya terhubung ke Wi-Fi yang sama.",
    connect_again: "Hubungkan lagi",
};
