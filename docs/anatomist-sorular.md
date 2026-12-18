# Uzman anatomiste sorular

Bu belge projeye danışmanlık edecek anatomist için hazırlandı. İki iş isteniyor:

1. **Türkçe terimler:** `data/terms/anatomist/terimler.csv` tablosundaki `turkce` sütunu (nasıl doldurulacağı aşağıda).
2. **Kesitten çıkan kasların adları ve sınırları:** aşağıdaki S1-S10 soruları.

Modeldeki kas adlarını yapay zekâ ders kitaplarına (Gray 1918, Braune 1877) bakarak verdi; **hiçbiri uzman onayından geçmedi**.
Türkçe adları yalnız siz vereceksiniz: projede hiçbir Türkçe ad önerilmiyor ve başka bir terim sözlüğünden ad kopyalanmıyor.

## Bilmeniz gerekenler

- **Kesitler:** Visible Human Project kadın bağışçısının renkli kriyokesitleri (NLM). `n` kesit numarasıdır, aşağı doğru artar
  (1 mm aralık). Resimlerdeki x, y tam çözünürlüklü kesitin pikselidir (0,33 mm); x kişinin soluna, y öne doğru büyür. Yani
  kesit resmini **ayak tarafından bakar gibi** değil, kişinin sağı resmin solunda görürsünüz.
- **Kaynak türleri** (tablodaki `kadin_kaynak`):
  - *NLM kesit (doğrudan yüzey):* kas, kesitlerde zar ve yağ çizgilerinden elle verilen noktalarla ayrıldı, yüzey doğrudan
    kesitten çıktı (ön kol, üst kol). Ad ve sınırlar en çok burada sorgulanmalı.
  - *NLM kesit (şablon uydurma):* erkek modelin kası bu kadının kesitindeki kas dokusuna oturtuldu (gövde, boyun, omuz).
  - *erkekten uyarlama:* BodyParts3D erkek modelinin kası kadının iskeletine göre yerleştirildi (yaklaşık). "NLM kapıda
    reddedildi" yazanlarda kesitten deneme yapıldı ama kalite denetiminden geçmedi.
  - *VHF bacak seti, HRA, BoneHub, kadının BT'si:* başka açık veri setlerinden kadın parçaları.
- **Kısaltmalar** (kesit resimlerindeki etiketler): FCR flexor carpi radialis, PL palmaris longus, FDS flexor digitorum
  superficialis, FDP flexor digitorum profundus, FCU flexor carpi ulnaris, FPL flexor pollicis longus, PT pronator teres,
  BR brachioradialis, ECR extensor carpi radialis brevis, ECL extensor carpi radialis longus, BRA brachialis,
  BL / BS biceps uzun / kısa baş, LON / LAT / MED triceps uzun / lateral / medial baş, CB coracobrachialis, DC / DA / DS deltoid
  klavikular / akromiyal / spinal parça, X değerlendirme dışı.
- **Resimler** anatomiste verilen paketin `resim/` klasöründe (depoda değil: kesitten türetilmiş büyük dosyalar).

## Terim tablosu nasıl doldurulur

`terimler.csv` UTF-8, `;` ile ayrılmış; Excel ya da LibreOffice ile açılır. Bir satır bir yapı (FMA kimliği). Sıra: önce kaslar
(sorulu olanlar başta), sonra kemikler, sinir, damar ve öbür sistemler, en sonda grup düğümleri. 2650 satır var; hepsinin bir
seferde dolması beklenmiyor, kaslar ve kemikler öncelikli.

| Sütun | Kim doldurur | Anlamı |
|---|---|---|
| `anahtar`, `ingilizce`, `sistem`, `taraf`, `kadin_kaynak`, `erkek_modelde`, `ek_anahtarlar`, `soru`, `not` | betik | Değiştirmeyin |
| `turkce` | anatomist | Ekranda görünecek Türkçe ad. Boş satır İngilizce kalır |
| `es_anlamlilar` | anatomist (isteğe bağlı) | Aramada bulunsun diye öbür adlar, `;` ile ayrılır |
| `latince` | anatomist (isteğe bağlı) | Depoda Latince ad kaynağı yok. Yazılırsa arama için eş anlamlılara eklenir |
| `terim_kaynagi` | anatomist | Adın dayanağı (ör. "uzman onayı, <ad>, <tarih>" ya da kullanılan kaynak). Boşsa içe aktarmada tek bir genel kaynak yazılır |
| `not` | anatomist de ekleyebilir | Soru, itiraz, "bu yapı yanlış adlandırılmış" gibi notlar |

- `ek_anahtarlar` dolu satırdaki ad, aynı İngilizce adlı kadın parçalarına da (BoneHub, VHF, HRA) yazılır; bir kez girmek yeter.
- `not` sütununda "aynı İngilizce ad" yazıyorsa aynı adla birden çok kayıt vardır (çoğu sağ/sol ayrımı olmayan HRA parçası).
- Sağ ve sol ayrı satırlardır; taraf sözcüğünün yazılışını (başta mı sonda mı) siz belirleyin, hepsinde aynı olsun (S9).

## Sorular

### S1. Ön kolda FCR, PL ve FDS hangisi? (iki kol)
- **Durum:** Ön kolun ön yüzünde FCR, PL ve FDS diye adlandırılan üç bölge var. İlk bölütlemenin "PL" dediği bölge sonradan
  FCR'nin kas içi kirişinin dış yarısı sayılıp FCR'ye katıldı; PL, FCR ile FDS arasındaki küçük gövdeden alındı. n 1600'den
  sonra PL etiketi yok; o bölgede elle okunan bir "PL adayı" var (sağda küçük yüzeysel gövde, solda yüzeydeki ince kiriş).
  Kesitte FCR ile şimdiki PL arasında zar görünmüyor. PL kirişi modelde yok.
- **Sorular:** (a) `resim/S1-onkol-FCR-PL-FDS-etiketli-n1596-1604.png` (üst sıra sağ kol, alt sıra sol kol) içinde FCR ve
  FDS etiketleri doğru mu? (b) Bu kadında PL var mı, varsa hangi bölge? (c) "PL adayı" (sağ n 1596 x 490 y 390;
  n 1604 x 497 y 408) PL mi? (d) Etiketsiz kesitler için `resim/S1-sag-onkol-ham-n1572-1596.png`.
- **Yapılar:** FMA38460/38461 (FCR), FMA38463/38464 (PL), FMA38470/38471 (FDS).
- **Kaynak:** `scripts/atolye/onkol/README.md` (Güvenilirlik), `scripts/atolye/onkol/tohum_dirsek.py` 19. satır yorumu,
  tendon çalışmasının etiket dosyası (`on-kol-sag.json`, PL notu) ve `birlesim-n1596-1604.tsv` (PL adayı satırları),
  `docs/yol-haritasi.md` adım 3c.

### S2. Dirsek önündeki oval kas PT mi?
- **Durum:** Dirsek önündeki oval kas önce FCR sanıldı, iki kolda radiusa kadar izlenip PT'ye çevrildi. PT ve FCR'nin üst ucu
  (zar görünmüyor) tahmini; dirsek önünde FCR/PT çevresinde girinti var.
- **Sorular:** (a) Bu düzeltme doğru mu? (b) PT ile FCR'nin üst uçlarındaki sınır kabul edilebilir mi? Resim gerekiyorsa
  dirsek kesitleri `scripts/atolye/onkol/ciz.py` ile çizilir (README'deki komut).
- **Yapılar:** FMA38560/38561 (PT humeral baş), FMA38460/38461 (FCR).
- **Kaynak:** `docs/yol-haritasi.md` adım 3c ("Sağda düzeltme: dirsek önündeki oval kas FCR değil PT"; "Zarı görünmeyen, tahmini
  yerler"); `scripts/atolye/onkol/README.md`.

### S3. ECRL / ECRB sınırı ve BR içindeki adacık
- **Durum:** ECRL ile ECRB arası tahmini. Kesit betiklerinde ECR kısaltması **brevis**, ECL **longus** demek (karışabilir).
  Sağ kolda n 1546'da BR'nin içinde bir ECRL adacığı var.
- **Sorular:** (a) ECRL/ECRB ayrımı kabul edilebilir mi? (b) BR içindeki adacık ECRL mi, yoksa BR'nin parçası mı?
- **Yapılar:** FMA38495/38496 (ECRL), FMA38498/38499 (ECRB), FMA38486/38487 (BR).
- **Kaynak:** `scripts/atolye/onkol/README.md`; `scripts/atolye/inceleme/ortak.py` (kısaltma listesi); kalınan yer notu
  ("Sağ n 1546'da BR içinde ECRL adacığı").

### S4. Tek kütle içinde kalan baş ve kaslar
- **Durum:** Kesitte ayrılamayanlar: EPB, APL'nin; EIP (extensor indicis), EPL'nin; FCU'nun iki başı tek kütlenin içinde.
  Kütleler ilgili kasın adını aldı, ayrılamayanlar erkekten uyarlandı. Bu yüzden kesitten gelen FCU kütlesi
  "ulnar head of flexor carpi ulnaris" FMA'sıyla, PT kütlesi "humeral head of pronator teres" FMA'sıyla anılıyor, ama kütle
  iki başı da içeriyor olabilir; öbür baş (FCU humeral baş, PT ulnar baş) ayrıca erkekten konuyor.
- **Sorular:** (a) Bu kütleler bütün kasın adıyla mı (FCU, PT) anılmalı, baş adıyla mı? (b) EPB ve EIP'nin bu kadının kesitinde
  ayrı görülebildiği bir düzey var mı?
- **Yapılar:** FMA38619/38620 (FCU ulnar baş), FMA38617/38618 (FCU humeral baş, erkekten), FMA38560/38561 ve
  FMA38562/38563 (PT başları), FMA38516/38517 (APL), FMA38519/38520 (EPB), FMA38522/38523 (EPL), FMA38525/38526 (EIP).
- **Kaynak:** `docs/yol-haritasi.md` adım 3c ("EPB, APL'nin; EIP, EPL'nin; FCU'nun iki başı tek kütlenin içinde");
  `scripts/atolye/onkol/dirsek.py` (etiket -> FMA tablosu).

### S5. Biceps'in üçüncü (humeral) başı var mı?
- **Durum:** n ~1410-1445'te humerusun iç yüzünden gelen bir lif kaması iki kolda da brachialis ile biceps arasında zarsız
  geçiyor. Gray 1918 s. 444 bunu %10 görülen bir varyasyon olarak anlatıyor (brachialisin üst-iç parçasıyla sürekli). Ayrı FMA
  yok; kama brachialise katıldı. Doğrulanmadı.
- **Sorular:** (a) `resim/S5-S6-S7-sag-ustkol-etiketli-n1300-1508.png` (n 1420 ve 1460 panelleri: BRA, BL, BS) ve etiketsiz
  `resim/S5-sag-ustkol-ham-n1400.png`'de bu kama üçüncü baş mı? (b) Öyleyse modelde ayrı mı gösterilmeli, nasıl adlandırılmalı?
- **Yapılar:** FMA37668/37669 (brachialis), FMA37684/37685 (biceps kısa baş), FMA37686/37687 (biceps uzun baş).
- **Kaynak:** `scripts/atolye/ustkol/README.md` (Güvenilirlik); Gray 1918 s. 444 (depoda `data/raw/kitaplar/gray-1918.pdf`).

### S6. Deltoidin üç parçası
- **Durum:** Deltoid, BodyParts3D'deki gibi klavikular, akromiyal ve spinal parça olarak üç FMA. Kesitte parça sınırlarında
  gerçek zar yalnız yer yer görülüyor; klavikular parça ile pektoral arası n 1300-1325'te tahmini. Kesitten çıkan yüzey delikli
  olduğundan şimdiki modelde klavikular parça kadının kesitine şablonla oturtuldu, öbür ikisi erkekten.
- **Sorular:** (a) `resim/S5-S6-S7-sag-ustkol-etiketli-n1300-1508.png` n 1300 ve 1340 panellerinde DC/DA/DS sınırları doğru mu?
  (b) Üç parçalı gösterim öğretim için uygun mu, yoksa tek deltoid mi gösterilmeli? (c) `resim/S6-sag-omuz-hat10-3B-dis.png`
  şimdiki modelin sağ omzu (dıştan).
- **Yapılar:** FMA34680/34681 (klavikular), FMA34682/34683 (akromiyal), FMA34684/34685 (spinal).
- **Kaynak:** `scripts/atolye/ustkol/README.md` (Kaslar tablosu, Bilinen sorun); kalınan yer notu "Sonraki işler 1".

### S7. Triceps başları ve coracobrachialis sınırı
- **Durum:** Tahmini sınırlar: triceps medial/lateral ve medial/uzun baş n > ~1440 (kirişe kaynaşıyor); coracobrachialis ile
  biceps kısa başı n 1290-1345 (ortak başlangıç); solda biceps başları n 1390-1425.
- **Soru:** `resim/S5-S6-S7-sag-ustkol-etiketli-n1300-1508.png` panellerinde LON/LAT/MED ve CB/BS ayrımı kabul edilebilir mi?
- **Yapılar:** FMA37695-37700 (triceps başları), FMA37665/37666 (coracobrachialis).
- **Kaynak:** `scripts/atolye/ustkol/README.md` (Güvenilirlik).

### S8. Brachioradialis / brachialis sınırı (sağ kol)
- **Durum:** Sağ brachialis n 1415-1499'da BR'nin üst ucu çıkarılarak ayrıldı; sınır yağ üçgeni ile kemik arasındaki renk geçişi
  (kırmızı dış şerit BR, koyu kama brachialis), elle çizildi. Ayrıca sağ BR'de n 1468-1490'da yapay bir köprü var.
- **Soru:** `resim/S8-sag-BR-brachialis-n1430-1512.png` (kırmızı çizgi brachialis, camgöbeği BR) sınırı doğru mu?
- **Yapılar:** FMA37668/37669 (brachialis), FMA38486/38487 (BR).
- **Kaynak:** `scripts/atolye/ustkol/README.md`; `docs/yol-haritasi.md` adım 3c ("sağ BR n 1468-1490 yapay köprü").

### S9. Türkçe adlandırma kuralları (bütün tablo için)
- (a) Sağ/sol nasıl yazılsın (ör. adın başında mı, sonunda mı, parantezde mi)?
- (b) "head of", "part of" gibi alt parçalar nasıl adlandırılsın; FMA'daki ayrıntı düzeyi (ör. koroner arterin birinci, ikinci
  dalı) Türkçede de korunmalı mı?
- (c) Aynı yapı için birden çok yaygın Türkçe ad varsa hangisi ana ad, hangileri eş anlamlı olsun?
- (d) Latince ad gösterilsin mi (şu an yalnız aramada kullanılır)?
- (e) `terim_kaynagi` sütununa adınız yazılabilir mi (depo herkese açık), yoksa genel bir ifade mi kullanılsın?
- (f) Öncelik: önce kaslar ve kemikler; sinir (426), damar (736) ve beyin (HRA "Allen" bölgeleri) satırları sonraya kalabilir mi?
- **Kaynak:** `data/terms/README.md`, `docs/yol-haritasi.md` Faz 3 ("Türkçe terim tablosu", 13 Ara 2026 kararı).

### S10. Kaynak veride taraf hatası olan yapılar (bilgi ve onay)
Kaynak verideki dört taraf hatası anatomy-prep'te düzeltildi. Modelde bu yapılara tıklayıp adın tarafını doğrularsanız yeter:
- BodyParts3D: "right/left flexor pollicis brevis" (FMA37388/37389) OBJ dosyaları ters eşlenmişti (`bp3d.rs`).
- HRA beyin (Allen): `_L` düğümleri kişinin sağındaydı; ad konuma göre çevrildi (`hra.rs`). Kaynakta adın mı geometrinin mi
  ters olduğu doğrulanmadı; beyindeki sağ-sol farkı belirgin bir yapıda (ör. lateral ventrikül arka boynuzu) gözünüze çarpan bir
  asimetri varsa yazın.
- HRA alt pulmoner venler: etiket ve ontoloji ters yazılmıştı (`hra.rs`).
- HRA menisküsler: sağ ve sol aynı tarafsız kavramdaydı (FMA64019); adlarına taraf eklendi, tabloda ayrı satır.
- **Kaynak:** `assets/parts.json` sınır kutuları (sağ = -x), BodyParts3D `isa_element_parts.txt`, HRA GLB düğüm adları.

### S11. Sol infraspinatus (sol kürek kemiğinin arka yüzü)
- **Durum:** sağ infraspinatus kesitlerden düzgün çıkıyor (n 1371'e kadar kemiğin arkasında kalın kütle); solda aynı düzeylerde yalnız ince kas ve
  fasya şeritleri var. Sol infraspinatus 46-50 cm³, sağ 81 cm³. Kaynak: omuz ajanı raporu, 18 Ara 2026.
- **Sorular:** `resim/S11-sag-sol-infraspinatus-n1320-1365.png` (solda sağ omuz, sağda sol omuz, aynı kesitler; aynalama değil).
  (a) Sol n 1320'de kemik çizgisinin arkasındaki koyu kütle ("teres minor" etiketli) infraspinatus mu, teres minor mu?
  (b) "Teres major" etiketli kütlenin üst-iç bölümü infraspinatusun alt kısmı olabilir mi?
  (c) Sol kürek kemiği sağa göre yukarıda ya da dönük görünüyor (doğrulanmadı); sol infraspinatus daha yukarıda (n 1250-1280) mı aranmalı,
  yoksa spina üstündeki parça supraspinatus/deltoid mi?
  (d) Ek (18 Ara, kemik konturu ile): sol kürek kemiği sağdan ~14 kesit yukarıda ama göğüs kafesiyle birlikte (gövde eğik); (c)'deki parça
  kemik konturuna göre spinanın arka-dış tarafında, fossada değil. Sol fossa infraspinatanın iç yarısı kesitte (n 1290-1330) açık renkli fasya
  gibi görünüyor, koyu kas yok (`resim/S11-sol-fossa-n1290-1330.png`). Bu kadında sol infraspinatus gerçekten ince/atrofik mi, yoksa kesitteki
  renk farkı mı?

### S12. Boyun: sternocleidomastoideus ve komşu dokular
- **Durum:** SCM iki yanda elle tohumla yeniden bölündü; aşağıdaki okumalar doğrulanmadı. Kaynak: boyun ajanı raporu, 18 Ara 2026.
- **Sorular:** `resim/S12-boyun-SCM-n1180.png`. (a) n 1195-1240'ta yanda duran koyu kütle SCM mi? (b) n 1215-1245'te SCM'nin içindeki açık
  renkli doku bez (parotis/submandibular) mı? Bez sayılıp kas dışı bırakıldı. (c) Alt boyundaki iki koyu şerit SCM'nin sternal ve
  klavikular başları mı? (d) Bu kadında gerçek bir boyun asimetrisi beklenir mi (baş kesitlerde hafif dönük)?

### S13. Pectoralis major (sağ göğüs)
- **Durum:** kadının kesitlerinde (n 1366-1484) pectoralis major'un sternokostal ve abdominal kısmı, kaburga kıkırdaklarının önünde 1-3 mm'lik
  ince ve yer yer kesik bir şerit. Kesitlerden çıkan sternokostal hacim ~90-110 cm³, erkek modelinin (BodyParts3D) üçte biri; bu yüzden
  pectoralis şimdilik erkekten uyarlanıyor. Kaynak: omuz ajanı raporu, 18 Ara 2026.
- **Sorular:** `resim/S13-gogus-ham-H1.png`, `resim/S13-gogus-ham-H2.png` (ham), `resim/S13-gogus-etiketli-H3.png` (etiketli),
  `resim/S13-gogus-n-ust-G7.png` (üst düzeyler). (a) Bu kadında pectoralis major'un alt-iç bölümünün bu kadar ince olması beklenir mi,
  yoksa meme/fasya ile karışan kas dokusunu mu kaçırıyoruz? (b) n >= 1490'da kıkırdağın altında, rectus kılıfına bitişik kalın bant
  pectoralis'in abdominal parçası mı, rectus abdominis / dış oblik mi? (c) Klavikular ile sternokostal parça arasındaki sınır nereden çizilmeli?

## Sonra
Doldurulan tablo `python3 scripts/terim/ice_aktar.py --kaynak "..."` ile `data/terms/tr.tsv`'ye aktarılır, sonra tam hat
çalışınca adlar görüntüleyicide çıkar (ayrıntı `data/terms/README.md`). Sorulara verilen yanıtlar kesit betiklerine
(`scripts/atolye/onkol`, `scripts/atolye/ustkol`) işlenir ve model yeniden üretilir.
