# Birleştirme: ön kol, tendonlar ve üst kol tek nlm klasöründe

Üç kesit çalışmasını (`../onkol/` dirsek, `../tendon/`, `../ustkol/`) hattın okuduğu klasöre yazar: `labels.bin` ve `nlm-yuzey/<FMA>.stl`.
hat10'un ön kol ve üst kol girdisi bu adımla (3. adım olmadan, `BIRLESIK_DUZELTME=0`) üretildi.

`kos.sh <nlm klasörü>` sırası:
1. `birlestir1600.py` (iki yan): n < 1600 dirsek çalışmasından (`onkol/dirsek_{sag,sol}`), n >= 1600 tendondan (`tendon/teslim/on-kol-*`).
   Etiketler FMA'ya göre eşlenir; sınırda <= 9 kesitlik boşluk ara değerle dolar, n 1599/1600 alan uyuşmazlığı `<-- BAK` diye yazılır.
2. `../ustkol/oncelik.py`: üst kolun etiketlediği vokseller ön kol hacminden boşaltılır (sağ n < 1522, sol n < 1502).
3. `kol_duzelt.py` (+`buyut.py`), iki yan, hacmi yerinde değiştirir (`BIRLESIK_DUZELTME=0` ile atlanır; hat10 düzeltmesizdi):
   - n 1600 alan basamağı: dirsek etiketleri kas sınırının 1-3 piksel içinde, tendon etiketleri zara kadar; alan 1599 -> 1600 %10-40
     sıçrıyordu. Dirsek etiketleri kas renkli (yeşil < 90) etiketsiz komşulara en çok 4 adım büyür (n 1500-1514 rampa); kalan sınır
     farkı n 1592-1607'de işaretli uzaklıkla iki yana dağıtılır, boşluğa yalnız kas renkli piksel eklenir.
   - Sağ n 1540-1550: BR içindeki ECRL (ECL) adacıkları BR'ye, kopuk küçük BR parçaları ECL'ye (zar görünmüyor; uzman onayı yok).
   Renk `onkol/on.npy`, `onsol.npy`'den (`ortak.py`, `ONKOL_CIKTI`). Eşik ve adım sayısı tek kesitlerde gözle seçildi.
4. Hedefin `nlm-yuzey/*.stl` dosyaları **silinir**, `yuzeyle.py` her ön kol kasına yüzey yazar (ince tendonda daha az yumuşatma).
5. `etiketle.py`: taban `labels.bin`'deki ön kol etiketlerini silip birleşmiş hacmi bin 3 ızgarasına yazar.
6. `../ustkol/uygula.py`: üst kol ve omuz etiketleri ve yüzeyleri (ön kol etiketlerini ezmez).
7. Deltoid yüzeyleri (FMA34680-34685) hedeften `deltoid-yuzey/` altına alınır: kesitten çıkan yüzey delikli ve kopuk
   (`../ustkol/README.md` "Bilinen sorun"); hat10'da kullanılmadı. Etiketleri `labels.bin`'de kalır.

Önce `../onkol/kos.sh`, `../ustkol/kos.sh`, `../tendon/kos.sh` çalışmış olmalı. Girdi klasörleri `ONKOL_CIKTI`, `USTKOL_CIKTI`,
`TENDON_CIKTI` ile değişir; ara hacimler ve ayrılan deltoid `data/raw/atolye/birlesik/` (`BIRLESIK_CIKTI`). Hedefte `nlm-ince.json` yoksa
`derived/`'den kopyalanır. ~3 dk (`YUZEY_IS=1` ile ~4 dk).

**Bellek:** `yuzeyle.py` dört kası aynı anda yüzeyler, tepe ~4 GB; `YUZEY_IS=1` ile ~2 GB (yan başına ~3 dk, sonuç bayt bayt aynı).
`etiketle.py` ~2,1 GB, `../ustkol/uygula.py` ~1,6 GB, `../tendon/bolal.py` ~2,3 GB. Başka büyük işle aynı anda çalıştırma.

**Taban `labels.bin`:** varsayılan `derived/muscle-split-work/hat8-yedek/labels.bin` (hat10 bununla üretildi). `derived/labels.bin` artık
bu betiğin çıktısıdır; onu taban vermek için `BIRLESIK_TABAN`. Hedef olarak `derived/` verme: önce bir kopyada dene, sonra `tam.sh`.

Eski `uret.sh` (yuzeyle + etiketle) `kos.sh`'nin 4-5. adımı oldu. Aynı adlı başka bir `birlestir1600.py` (eski dirsek çalışmasında)
farklıdır ve kullanılmadı; doğrusu buradaki.
