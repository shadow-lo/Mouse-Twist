<div align="center">

<img src="docs/images/logo.svg" width="96" height="96" alt="MouseTwist logosu" />

# MouseTwist

**İmlecin olduğu yerde açılan kısayol çarkı.**

Yan tuşu basılı tut, dilime git, bırak. Programlar, klasörler, siteler, kısayollar ve müzik tek bir küçük hareket uzağında.

![Beta](https://img.shields.io/badge/durum-beta-F0642B) ![Windows 10 ve 11](https://img.shields.io/badge/Windows-10%20%7C%2011-2B2B30) [![CI](https://github.com/shadow-lo/Mouse-Twist/actions/workflows/ci.yml/badge.svg)](https://github.com/shadow-lo/Mouse-Twist/actions/workflows/ci.yml) [![MIT lisansı](https://img.shields.io/badge/lisans-MIT-2B2B30)](LICENSE)

[**İndir (Windows)**](https://github.com/shadow-lo/Mouse-Twist/releases) · [Özellikler](#özellikler) · [Güvenlik](#güvenlik-ve-gizlilik) · [Geliştirme](#geliştirme) · [English](README.md)

<img src="docs/images/demo.gif" alt="Çark açılıyor, bir dilim seçiliyor ve medya grubu yayılıyor" width="460" />

</div>

---

> [!NOTE]
> **MouseTwist beta aşamasında.** Çalışıyor, ama yeni ve henüz az sayıda bilgisayarda denendi. Arayüz şimdilik Türkçe, İngilizcesi planlanıyor. Ayar dosyasının biçimi sürümler arasında değişebilir. Bir sorun görürsen lütfen [bildir](https://github.com/shadow-lo/Mouse-Twist/issues).

## Neden MouseTwist?

- **Tek hareket.** Bas, git, bırak. Birkaç gün sonra elin yönü ezberler, bakmana gerek kalmaz.
- **Ayağına dolanmaz.** Tuşa kısa basınca tuş normal işini yapar. Çark, çalıştığın pencereden odağı almaz.
- **Fazlası dış yayda.** Klasör dilimi en yeni dosyalarını da gösterir, program yönetici olarak başlatılabilir, bir grup 12 öğeye kadar tutar.
- **Her şeyi değiştirebilirsin.** Dilimler, tuş, simgeler, renkler ve biçim, canlı önizlemeli bir ayarlar penceresinde.
- **Küçük.** Rust ve Direct2D ile yazıldı, yaklaşık 6 MB'lık tek dosya. Kurulum, hesap, arka plan hizmeti yok.

## Ekranlar

<table>
  <tr>
    <td width="50%"><img src="docs/images/settings.png" alt="Çarka bir şey ekleme" /></td>
    <td width="50%"><img src="docs/images/button.png" alt="Mouse tuşunu seçme" /></td>
  </tr>
  <tr>
    <td><b>Çark.</b> Ne ekleyeceğini seç ya da dosya, klasör ve kısayolları doğrudan çarkın üstüne bırak.</td>
    <td><b>Tuş.</b> İleri, geri veya orta tuş; basılı tut veya tıkla; çarkın kapalı kalacağı programlar.</td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/images/themes.png" alt="Twist, Onyx ve Glass temaları" /></td>
  </tr>
  <tr>
    <td colspan="2"><b>Üç tema.</b> Twist, Onyx ve Glass. Kendi temanı yapmak için birinin kopyasını çıkar.</td>
  </tr>
</table>

## Özellikler

| | |
|---|---|
| **Programlar** | Microsoft Store uygulamaları dahil bütün yüklü programların aranabilir listesinden seçilir. Logoları çarkta gri durur, seçilince renklenir. |
| **Dosya ve klasörler** | Açma, Explorer'da gösterme, yolunu kopyalama, başka programla açma, orada terminal açma veya en yeni dosyalardan birini seçme. |
| **Web siteleri** | Her adres, kullandığın tarayıcıda açılır. |
| **Klavye ve metin** | `Ctrl+Shift+S` gibi bir kısayola basar ya da panoya dokunmadan hazır metin yazar. |
| **Müzik ve sistem** | Oynatma, parça geçme, ses, ekran alıntısı, kilitleme, masaüstünü gösterme, pencereyi küçültme. |
| **PowerShell** | Komutu görünmeden ya da açık kalan bir pencerede çalıştırır. |
| **Gruplar** | Tek dilimde 12 öğeye kadar, dış yayda gösterilir. |
| **İki açma yolu** | Basılı tutup bırak ya da bir kez tıkla, çark açık kalsın. Uzun yaylarda mouse tekerleği sayfa çevirir. |
| **Oyunlar** | Tuşun yalnız normal işini yapacağı programları listeye ekleyebilirsin. |
| **Temalar** | Renkler, biçim, boşluklar ve animasyonlar. Temalar paylaşılabilen küçük metin dosyalarıdır. |
| **Geri alma** | Her değişiklik hemen kaydedilir, `Ctrl+Z` geri alır. |

## Kurulum

1. [Sürümler sayfasından](https://github.com/shadow-lo/Mouse-Twist/releases) zip dosyasını indir, kendine ait bir klasöre çıkar.
2. `mousetwist.exe` dosyasını başlat. Simgesi saatin yanında, Windows 11'de ilk başta `^` okunun içinde görünür.
3. İleri yan tuşunu basılı tut. Son dilim olan **Ayarlar**, ayarlar penceresini açar.

> Program henüz imzalı olmadığı için Windows SmartScreen uyarı gösterebilir. "Ek bilgi"ye, sonra "Yine de çalıştır"a bas. Zip dosyasının SHA-256 özeti sürüm sayfasında yazar.

**Kaldırmak için** ayarlardan *Windows ile başlat*'ı kapat, saatin yanındaki simgeden çıkış yap, sonra klasörü ve `%APPDATA%\MouseTwist` klasörünü sil.

## Güvenlik ve gizlilik

- **Hiçbir yere veri gitmez.** Kullanım verisi toplama, hesap veya güncelleme denetimi yok. Programda ağ bağlantısı kuran kod bulunmaz; web sitesi dilimi adresi yalnızca tarayıcına verir.
- **Mouse'u görür, klavyeyi görmez.** Tuşu fark etmek için mouse olaylarını izler. Klavyeyi dinlemez, hiçbir şey kaydetmez. `Esc` tuşunu yalnız çark açıkken kullanır.
- **Yönetici yetkisi istemez.** Senin normal yetkinle çalışır. Bir programı yönetici olarak başlatmak Windows'un kendi onayından geçer.
- **Windows uyarmaya devam eder.** İnternetten inmiş bir dosyayı açınca Explorer'daki güvenlik uyarısının aynısı çıkar.
- **Yalnız Windows'un kendi kitaplıkları.** Programın yanında, örneğin indirilenler klasöründe duran kitaplık dosyaları yüklenmez.
- **Ekran.** Glass teması çarkın arkasını bulanıklaştırır. Bu görüntü yalnız bellekte durur, çark kapanınca silinir.
- **Yazdıkları:** `%APPDATA%\MouseTwist` içinde ayarları ve temaları; yalnız sen açarsan da kullanıcına ait iki kayıt defteri değeri: Windows ile başlatma ve simgeyi saatin yanında gösterme.

**Aklında olsun:** hazır metinler ayar dosyasında şifresiz durur, şifrelerini yazma. PowerShell dilimi senin yapabildiğin her şeyi yapabilir; yalnız anladığın komutları ekle.

**Sınırlar:** yönetici olarak çalışan bir pencere öndeyken Windows mouse tuşlarını iletmez, bu yüzden çark açılmaz. Yalnız 64 bit Windows 10 ve 11.

## Ayar dosyası

Ayarlar penceresindeki her şey, açıklamalı bir metin dosyası olan `%APPDATA%\MouseTwist\config.toml` içinde de var. Kaydedince değişiklik hemen uygulanır. Hata yaparsan program bildirir ve son geçerli ayarlarla çalışmayı sürdürür.

```toml
[[slices]]
label = "Projeler"
action = { type = "folder", path = 'D:\Projeler' }

[[slices]]
label = "Kaydet"
icon = "save"
action = { type = "hotkey", keys = "Ctrl+S" }
```

## Geliştirme

Gerekenler: güncel bir kararlı [Rust](https://rustup.rs) ve Windows SDK'lı Visual Studio Build Tools.

```powershell
cargo run --release        # çarkı başlatır
cargo test --workspace     # testleri çalıştırır
```

| Klasör | İçerik |
|---|---|
| `crates/core` | Geometri, durum makinesi, ayarlar ve temalar; Windows'a özgü bir şey içermez |
| `crates/app` | Mouse kancası, Direct2D çizimi, eylemler, bildirim simgesi ve ayarlar penceresi (egui) |
| `themes` | Hazır temalar |

Mimari ve yol haritası: [PLAN.md](PLAN.md).

### Sürüm yayınlama

1. `Cargo.toml` içindeki sürümü ve `docs/release-notes.md` metnini değiştir, commit at.
2. Aynı sürümle bir etiket gönder, örneğin `v0.1.0`.
3. GitHub Actions programı test eder, derler ve zip dosyasıyla özetini içeren bir taslak sürüm hazırlar.

## Lisans

[MIT](LICENSE)
