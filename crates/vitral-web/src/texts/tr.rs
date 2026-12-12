// SPDX-License-Identifier: AGPL-3.0-only
//! What the page says in Turkish.

use super::Texts;

pub const TR: Texts = Texts {
    waiting: "Bağlanıyor…",
    code_hint: "Bu kodu bilgisayara yazın",
    disconnected: "Yeniden bağlanıyor…",
    unreached: "Yeniden bağlanıyor…",
    network_refused: "Bu tarayıcı, sayfanın ağınızdaki cihazlara erişmesine izin vermiyor. \
                      İzin gerektirmeyen bilgisayarın kendi sayfasını aşağıdaki düğmeyle \
                      açın ya da burada izin verin: adresin solundaki simgeyi, ardından Site \
                      ayarları, Yerel ağ erişimi, İzin ver’i tıklayın. Sayfa ardından \
                      kendiliğinden bağlanır.",
    network_refused_phone: "Bu tarayıcı, sayfanın ağınızdaki cihazlara erişmesine izin \
                            vermiyor. İzin gerektirmeyen bilgisayarın kendi sayfasını \
                            aşağıdaki düğmeyle açın ya da burada izin verin: tarayıcının \
                            menüsünü (⋮) açın, Ayarlar, Site ayarları, Yerel ağ erişimi’ne \
                            gidin ve bu siteye izin verin. Sayfa ardından kendiliğinden \
                            bağlanır.",
    network_ask: "Tarayıcı, bu sayfanın ağınızdaki cihazlara erişip erişemeyeceğini soruyor: \
                  İzin ver’e dokunun, sayfa kendiliğinden bağlanır. Soru görünmezse \
                  bilgisayarın sayfasını açın.",
    open_computer: "Bilgisayarın sayfasını aç",
    failed: "Bağlantı kurulamadı",
    scan: "Bağlanmak için bilgisayarın gösterdiği QR kodunu tarayın.",
    stopped: "Bilgisayar ekran paylaşımını durdurdu.",
    preparing: "Hazırlanıyor…",
    replaced: "Bu ekranı başka bir cihaz aldı.",
    take_back: "Geri al",
    replaced_by_tab: "Vitral bu tarayıcının başka bir sekmesinde açık.",
    use_here: "Burada kullan",
    unpaired: "Eşleme tamamlanmadı: kod zamanında ya da doğru yazılmadı veya başka bir cihaz \
               eşlenmek istedi.",
    new_code: "Yeni kod göster",
    ended: "Bağlantı kesildi.",
    lost: "Bilgisayarla bağlantı koptu.",
    not_found: "Bilgisayar bulunamıyor. Vitral’in hâlâ paylaştığını ve ikisinin de aynı Wi-Fi ağında olduğunu kontrol edin.",
    connect_again: "Yeniden bağlan",
};
