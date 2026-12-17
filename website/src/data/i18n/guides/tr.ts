// SPDX-License-Identifier: CC-BY-4.0
import type { GuidesCopy } from '../../guides';

const tr: GuidesCopy = {
  kicker: 'Rehberler',
  title: 'Adım adım rehberler.',
  steps: 'Adımlar',
  faq: 'Sorular',
  more: 'Diğer rehberler',
  download: 'Vitral’i indir',
  home: 'Vitral',
  windows: {
    nav: 'Windows’ta ikinci monitör',
    title: 'Windows 10 ve 11’de tableti ikinci monitör yapın — Vitral',
    description:
      'Tablet, telefon veya iPad’i Windows 10 ve 11’de Wi-Fi ya da USB-C ile ikinci monitör yapın: Vitral’i kurun, QR kodu tarayın, masaüstünü genişletin.',
    h1: 'Windows’ta tableti veya telefonu ikinci monitör olarak kullanın',
    lead: 'Vitral, bir tableti, telefonu, iPad’i veya laptopu Windows 10 ya da 11 bilgisayara Wi-Fi veya USB-C kablo ile bir monitör daha olarak ekler. Cihaza yalnızca tarayıcısı gerekir: üzerine hiçbir şey kurulmaz.',
    steps: [
      { title: 'Vitral’i bilgisayara kurun', text: 'PowerShell’de tek komutluk kurulumu çalıştırın veya .zip dosyasını indirip açın ve vitral.exe’yi başlatın. Kurulum yönetici izni gerektirmez. Ekranı genişletmek ve güvenlik duvarını açmak bir kez yönetici izni ister.' },
      { title: 'Windows uyarırsa izin verin', text: 'Bu beta henüz imzalı değil. Windows “Windows bilgisayarınızı korudu” derse “Ek bilgi”ye, ardından “Yine de çalıştır”a tıklayın.' },
      { title: 'Cihazı bağlayın', text: 'Tableti veya telefonu bilgisayarla aynı Wi-Fi ağına alın ya da USB-C kabloyla bağlayın.' },
      { title: 'QR kodu tarayın', text: 'Vitral’de masaüstünü genişletmeyi veya yansıtmayı seçin ve QR kodu cihazla tarayın. Ekran cihazın tarayıcısında açılır.' },
      { title: 'Monitör olarak kullanın', text: 'Windows bir monitör daha görür: pencereleri ona sürükleyin, cihazda dokunun ve yazın. Başka cihazları da aynı şekilde ekleyin.' },
    ],
    faq: [
      { q: 'Windows 10’da çalışır mı?', a: 'Evet. Vitral x86-64 bilgisayarlarda Windows 10 ve Windows 11’de çalışır; tablet veya telefon ikisinde de ikinci monitör olur.' },
      { q: 'Windows’ta kaç monitör ekleyebilirim?', a: 'Vitral ile aynı anda birden fazla cihaz bir Windows bilgisayarın monitörü olabilir, her biri ayrı bir ekran. Kaçının akıcı çalışacağı bilgisayara ve Wi-Fi’ye bağlıdır.' },
      { q: 'Vitral’i açarken Windows neden uyarıyor?', a: 'Vitral’in bu betası henüz imzalı değil, bu yüzden Windows yayıncıyı tanımıyor. Kod açıktır ve her indirme yayımlanan SHA-256 değeriyle doğrulanabilir.' },
    ],
  },
  linux: {
    nav: 'Linux’ta ikinci monitör',
    title: 'Linux için ikinci monitör: GNOME, KDE Plasma, Sway, Hyprland',
    description:
      'Tablet, telefon veya laptopu GNOME, KDE Plasma, Sway ya da Hyprland kullanan Linux’ta Wi-Fi veya USB-C ile ikinci ekran yapın. Ücretsiz, açık kaynak.',
    h1: 'Linux’ta tablet veya telefonu ikinci monitör yapın',
    lead: 'Vitral, bir tableti, telefonu veya laptopu GNOME, KDE Plasma, Sway, Hyprland ya da Raspberry Pi OS kullanan bir Linux masaüstünün bir monitörü daha olarak ekler. Kullanıcı alanında çalışır: çekirdek modülü ve root gerekmez.',
    steps: [
      { title: 'Vitral’i kurun', text: 'Terminalde tek komutluk kurulumu çalıştırın veya .tar.gz dosyasını indirip açın ve vitral’i başlatın. Yalnızca kullanıcınız için kurulur.' },
      { title: 'Masaüstünüzü kontrol edin', text: 'x86-64 bilgisayarlarda GNOME, KDE Plasma, Sway ve Hyprland, ayrıca Raspberry Pi 4 veya 5’te Raspberry Pi OS çalışır.' },
      { title: 'Cihazı bağlayın', text: 'Tableti veya telefonu bilgisayarla aynı Wi-Fi ağına alın ya da USB-C kabloyla bağlayın.' },
      { title: 'QR kodu tarayın', text: 'Vitral’i açın, genişletmeyi veya yansıtmayı seçin ve QR kodu cihazla tarayın. Ekran cihazın tarayıcısında açılır.' },
      { title: 'Pencereleri ona taşıyın', text: 'Cihaz masaüstünün bir monitörü daha olur: pencereleri her monitöre olduğu gibi ona taşıyın, dokunun ve yazın.' },
    ],
    faq: [
      { q: 'Vitral Wayland’de çalışır mı?', a: 'Evet. Vitral Wayland altında GNOME, KDE Plasma, Sway ve Hyprland’de çalışır: GNOME’da ekranı PipeWire ile, Sway ve Hyprland’de screencopy ile kaydeder.' },
      { q: 'Root veya çekirdek modülü gerekir mi?', a: 'Hayır. Vitral yalnızca kullanıcı alanında, çekirdek modülü ve root olmadan çalışır; kurulum onu kendi kullanıcınızın klasörlerine koyar.' },
      { q: 'Raspberry Pi bilgisayar veya ekran olabilir mi?', a: 'İkisi de. Raspberry Pi OS kullanan bir Raspberry Pi 4 veya 5 masaüstünü Vitral ile paylaşabilir, Chromium’lu bir Raspberry Pi de başka bir bilgisayarın ekranı olabilir.' },
    ],
  },
  wireless: {
    nav: 'Kablosuz ikinci ekran',
    title: 'Wi-Fi veya USB-C ile kablosuz ikinci ekran — Vitral',
    description:
      'Bilgisayar ekranını Wi-Fi ile kablosuz tablete veya telefona genişletin ya da yansıtın; daha kararlı bağlantı için USB-C. Şifreli, ücretsiz, kurulumsuz.',
    h1: 'Wi-Fi ile kablosuz ikinci ekran',
    lead: 'Vitral, Windows ya da Linux bilgisayarın ekranını yerel Wi-Fi ağı üzerinden bir tablete, telefona veya laptopa genişletir ya da yansıtır; kablo yoktur ve cihaza hiçbir şey kurulmaz. Daha kararlı bir bağlantı için USB-C kablo bir seçenektir.',
    steps: [
      { title: 'Vitral’i bilgisayara kurun', text: 'Windows 10 veya 11’de ya da GNOME, KDE Plasma, Sway veya Hyprland kullanan Linux’ta, tek komutluk kurulumla veya indirmeyle.' },
      { title: 'Aynı Wi-Fi’ye bağlanın', text: 'Bilgisayarı ve cihazı aynı yerel ağa bağlayın. Ekran aralarında doğrudan, şifreli gider; asla bir sunucudan geçmez.' },
      { title: 'QR kodu tarayın', text: 'Vitral’in gösterdiği QR kodu cihazla tarayın. Tarayıcısı ekranı genişletilmiş veya yansıtılmış olarak açar.' },
      { title: 'Dinleyin ve dokunun', text: 'Bilgisayarın sesi cihazda çalar; cihazda dokunabilir, kaydırabilir ve yazabilirsiniz.' },
      { title: 'Ya da USB-C kablo', text: 'Daha kararlı bir bağlantı için cihazı USB-C kabloyla bağlayın ve cihazda USB internet paylaşımını açın: Vitral o zaman Wi-Fi yerine kabloyu kullanır.' },
    ],
    faq: [
      { q: 'Kablosuz bağlantı güvenli mi?', a: 'Evet. Vitral bağlantıyı ML-KEM-768 ve X25519 ile uçtan uca şifreler, cihazlar bağlanmadan önce eşleşir ve şifresiz bir mod yoktur.' },
      { q: 'Neden Wi-Fi yerine USB-C kablo?', a: 'USB-C kablo Wi-Fi’den daha hızlı ve kararlıdır: başka hiçbir cihaz onu paylaşmaz ve üzerinde hiçbir şey kaybolmaz. Vitral kabloyu kendisi tanır ve sürücü gerektirmez.' },
      { q: 'Ekranı genişletmek yerine yansıtabilir miyim?', a: 'Evet. Vitral ile her cihaz masaüstünü genişleten kendi ekranını ya da bilgisayarın zaten sahip olduğu bir ekranın kopyasını alabilir.' },
    ],
  },
};

export default tr;
