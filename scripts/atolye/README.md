# Atölye: kas işlerini hızlandıran araçlar

Sıra: **dene** (bir iki kas, ~1 dk) -> beğenince **tam** (bütün hat, ölçüler, çizimler) -> beğenince **yayinla**.

| Komut | Ne yapar |
|---|---|
| `scripts/atolye/dene.sh "left deltoid"` ya da `FMA34683` | Yalnız verilen kasları son hattın önbelleğinden yeniden üretir; hacim, binme, gerilme ve önce/sonra resmi |
| `scripts/atolye/tam.sh <ad>` | Tam hat + simetri + karne + özet + çizimler. Ana modele dokunmaz |
| `scripts/atolye/yayinla.sh <ad>` | O hattı `assets/`'e koyar, eskisini yedekler. Commit atmaz |
| `python scripts/atolye/inceleme/sunucu.py` | Kesit inceleme sayfası (127.0.0.1:8093): etiket denetimi, hata oranı |
| `scripts/atolye/onkol/kos.sh` | Ön kol kaslarını kesitlerden baştan ayırır, n < 1600 (`onkol/README.md`) |
| `scripts/atolye/ustkol/kos.sh` | Üst kol ve omuz kaslarını kesitlerden baştan ayırır; önce `onkol` (`ustkol/README.md`) |
| `scripts/atolye/tendon/kos.sh` | Ön kolun alt ucunu ve bilek tendonlarını (n >= 1600) kesitlerden baştan ayırır; önce `onkol` (`tendon/README.md`) |
| `scripts/atolye/birlesik/kos.sh <nlm klasörü>` | Dirsek + tendon + üst kolu o klasörün `labels.bin` ve `nlm-yuzey/` dosyalarına yazar; önce üçü (`birlesik/README.md`) |
| `BOYUN_TOHUM=tohum_scm scripts/atolye/boyun/kos.sh <nlm klasörü> --kaslar SCM,LS` | Boyunda SCM (elle tohum) ve levator scapulae etiketlerini kesitlerden yeniden böler, yalnız bu kasları yazar (`boyun/README.md`) |

- Çıktılar `data/raw/atolye/` altında (git dışı): `dene/`, `hat/<ad>/`, `yayin/` (karşılaştırmanın "önce"si), `yedek/`, `inceleme/`.
- Makineye özel yollar `data/raw/atolye/ayar.env` içinde: `ATOLYE_PYTHON` (numpy, scipy, scikit-image, Pillow),
  `ATOLYE_BLENDER`, gerekiyorsa `PATH`.
- Ajan/deneme kendi girdisini kullanabilir: `RUSTANATOMY_NLM_DIR=<labels.bin, nlm-ince.json, nlm-yuzey/ olan klasör>`,
  çıktı için `ATOLYE_CIKTI`, başka bir hattın önbelleği için `ATOLYE_ASSETS`.

## Dikkat
- `dene` tam hatla aynı kodu çağırır; değişmemiş girdide sonuç bayt bayt aynıdır ("hat ile aynı", 16 Ara 2026'da 112/112 kas).
  Kemik yerleşimi, kol duruşu ve erkekten uyarlama önbellekten gelir: `pose.rs`, `bonehub.rs`, `adapt.rs` ya da `frames.rs`
  kurulumu değiştiyse önce `tam` gerekir.
- **Ölçü iyileşti diye kabul etme, resme bak.** Parçalı ve delikli bir deltoid yüzeyi binmeyi %13'ten %1'e indirmişti.
- Simetri ve karne yalnız nereye bakılacağını söyler; kası aynalayıp kopyalama. Kas adları uzman onayı ister.
- Karne eşikleri geçici seçimdir. İnceleme sayfası şimdilik yalnız ön kolları gösterir; etiketleri (`etiket-{sag,sol}.npy`)
  `yayinla` yenilemez.
