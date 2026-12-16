# Üst kol ve omuz kasları: kadının kesitlerinden ayırma

Biceps, brachialis, triceps, coracobrachialis ve deltoid parçaları (iki kolda onar) NLM renkli kesitlerinden, zar ve yağ
çizgileriyle ayrılır. Kas başına tohum noktaları elle okundu (`tohum_{R,L}.py`), arası 3B havza ile dolar.

| Betik | Ne yapar |
|---|---|
| `kos.sh` | Hepsini sırayla çalıştırır (hacim, ayir R/L, teslim), ~5 dk. `labels.bin`'e ve ana modele dokunmaz |
| `hacim.py` | Kesitlerden tam çözünürlüklü renk hacmi: `hacim-{R,L}.npy` (varsa `kos.sh` atlar) |
| `ayir.py R\|L` | Havza ve hasarlı kesitlerde ara değer: `etiket-{R,L}.npy` |
| `teslim.py` | Elle kırpmalar, brachialisin alt ucu: `teslim/ustkol_{R,L}.{npy,json}` |
| `oncelik.py` | Ön kol hacminde üst kolun etiketlediği yerleri boşaltır (dosyayı yerinde değiştirir) |
| `uygula.py <nlm klasörü>` | Sonucu o klasörün `labels.bin` ve `nlm-yuzey/` dosyalarına yazar; **önce kopyasını al** |
| `ciz.py` | Kesit üstünde etiket çizimi; `--ham` ile etiketsiz, tohum okumak için |

Python: `data/raw/atolye/ayar.env` içindeki `ATOLYE_PYTHON`. Çıktılar `data/raw/atolye/ustkol/` (git dışı; `USTKOL_CIKTI` ile değişir).
Yollar `ortak.py` içinde.

**Depoda olmayan girdiler:** NLM kesitleri; ön kol bölütlemesi `onkol.npy`, `onkolsol.npy` (`USTKOL_ONKOL` klasörü); dirsek
çalışmasının `dirsek_sag.npy` dosyası (`USTKOL_DIRSEK`). Son ikisini üreten betikler henüz depoda değil.

**Tohum düzeltmek için:** `ciz.py R ham.png 1300,1350 400 240 370 380 2 2 --ham` ile bak, `tohum_R.py`'yi değiştir, `ayir.py R` çalıştır,
aynı komutu `--ham` olmadan verip sonuca bak. Koordinat tam kesit pikselidir (0,33 mm; x kişinin soluna, y öne), n kesit no.
Sol tohumlar aynalanmadı, sol kesitlerden ayrıca okundu.

## Kaslar ve adların dayanağı
Adlar kitaba göre verildi, **uzman onayı yok**. Sayfalar Gray 1918 ve Braune atlasından; "dizin" PDF sayfa dizinidir.

| Kas | Sağ | Sol | Dayanak |
|---|---|---|---|
| Brachialis (BRA) | FMA37668 | FMA37669 | Gray 1918 s. 443 (dizin 442) şekil 413 ve s. 444 (dizin 443) metin: humerusun ön alt yarısı, deltoid yapışmasını iki çıkıntıyla kucaklar; Braune levha XXVII şekil I-II (dizin 255) |
| Biceps uzun baş (BL) | FMA37686 | FMA37687 | Gray s. 443: kirişi intertuberküler oluktan iner; n 1300-1322'de olukta izlendi |
| Biceps kısa baş (BS) | FMA37684 | FMA37685 | Gray s. 443: korakoidden, coracobrachialis ile ortak başlar; n 1290-1300'de ortak kütle izlendi |
| Triceps uzun baş (LON) | FMA37699 | FMA37700 | Gray s. 444: infraglenoid tüberkülden, öbür iki baş arasından iner |
| Triceps lateral baş (LAT) | FMA37697 | FMA37698 | Gray s. 444: radial oluğun üstü ve lateral kenar; n 1310-1340'ta humerusun arkasında |
| Triceps medial baş (MED) | FMA37695 | FMA37696 | Gray s. 444: radial oluğun altı, yukarıda dar ve sivri; n ~1351'de başlıyor |
| Coracobrachialis (CB) | FMA37665 | FMA37666 | Gray s. 443: humerus gövdesinin orta-iç yüzü; içinden geçen musculocutaneous siniri kesitte ayırt edici |
| Deltoid klavikular parça (DC) | FMA34680 | FMA34681 | Gray s. 439-440 (dizin 438-439): klavikulanın dış üçte biri; pektoralden sefalik ven ve yağ çizgisi ayırır |
| Deltoid akromiyal parça (DA) | FMA34682 | FMA34683 | Gray s. 440: kaba, çok tüylü (kirişli) orta parça; kesitte belirgin |
| Deltoid spinal parça (DS) | FMA34684 | FMA34685 | Gray s. 440: spina scapulae alt dudağı |

## Güvenilirlik
- İki kolda da net zar/yağ sınırı: brachialis/triceps, triceps uzun/lateral (n 1350-1420), coracobrachialis alt yarısı, deltoid dış sınırı.
- **Tahmini:** biceps başları arası n >= 1443 (zar yok; en yakın tohuma göre bölündü) ve solda n 1390-1425; triceps medial/lateral ve medial/uzun sınırı n > ~1440 (kirişe kaynaşıyor); CB/kısa baş n 1290-1345; deltoid parça sınırları (gerçek zar yalnız yer yer); klavikular deltoid/pektoral n 1300-1325.
- **Ara değer (kesit değil):** sağ n 1488-1499, sol n 1489-1498; etiket iki sağlam kesit arasında şekil ara değeriyle dolduruldu (`ara_degerli_kesitler`). Humerusun iki bloğu NLM çerçevesinde kaymış olabilir, yüzey orada bükülür.
- Brachialis n >= 1550: önceki ön kol bölütlemesinden (`onkol.npy`, etiket 18).
- Biceps'in üçüncü (humeral) başı olabilir: n ~1410-1445'te humerusun iç yüzünden gelen lif kaması iki kolda da brachialis ile biceps arasında zarsız geçiyor; Gray s. 444 bunu %10 varyasyon diye anlatıyor (brachialisin üst-iç parçasıyla sürekli). Ayrı FMA yok, brachialise kondu. Doğrulanmadı.
- Sağ brachialis n 1415-1499: BR üst ucu dirsek çalışmasının BR'siyle çıkarıldı, sınır yağ üçgeni ile kemik arasındaki renk geçişi (kırmızı dış şerit BR, koyu kama brachialis). Elle çizilen çizgi, tahmini.
- Elle kırpma (sol): spinal deltoid n >= 1291 ve x < 1510 (infraspinatus), klavikular parça n < 1245 (yüzeyel fasya).

## Bilinen sorun
Deltoidin bu yöntemle çıkan yüzeyi delikli ve kopuk parçalı; hat10'da bu yüzey kullanılmadı (etiketleri `labels.bin`'de duruyor; klavikular parça onlardan, öbür ikisi erkekten). `uygula.py` yine de
deltoid dosyalarını (FMA34680-34685) yazar: hatta vermeden önce `nlm-yuzey/` içinden çıkar.
