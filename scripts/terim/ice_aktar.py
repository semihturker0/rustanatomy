#!/usr/bin/env python3
"""Anatomistin doldurduğu terim tablosunu (CSV) `data/terms/tr.tsv`'ye aktarır.

    python3 scripts/terim/ice_aktar.py [--csv data/terms/anatomist/terimler.csv] [--tsv data/terms/tr.tsv]
        [--parts assets/parts.json] [--kaynak "varsayılan terim kaynağı"] [--kuru]

- Yalnız `turkce` sütunu dolu satırlar alınır. Ad `anahtar`a ve `ek_anahtarlar`daki her anahtara yazılır
  (ek anahtarın kendi dolu satırı varsa o geçerli).
- `latince` doluysa eş anlamlılara eklenir (arama için). `es_anlamlilar` `;` ya da `,` ile ayrılır.
- `terim_kaynagi` boşsa `--kaynak` kullanılır; ikisi de boşsa durur (anatomy-prep kaynağı zorunlu tutar).
- tr.tsv'de olup CSV'de dolu olmayan satırlar korunur; çakışmada CSV geçerli (uyarı yazılır).
- Ayraç ve kodlama esnek: `;`, `,` ya da sekme; UTF-8 (BOM'lu ya da BOM'suz). Excel'in "CSV UTF-8" kaydı uygun.
- `--kuru`: yazmaz, yalnız ne değişeceğini söyler.
Çıktı anatomy-prep'in `read_tsv` kurallarına uyar: başlık `fma_id name synonyms source`, 4 sütun, id tekil.
"""
import argparse, csv, json, os, re, sys

BASLIK = ['fma_id', 'name', 'synonyms', 'source']


def temiz(s):
    """Hücre: baş/son boşluk, satır sonu ve sekme tek boşluğa (TSV bozulmasın)."""
    return re.sub(r'[\t\r\n]+', ' ', s or '').strip()


def csv_oku(yol):
    metin = open(yol, encoding='utf-8-sig').read()
    ilk = metin.split('\n', 1)[0]
    ayrac = max([';', ',', '\t'], key=ilk.count)
    satirlar = list(csv.DictReader(metin.splitlines(), delimiter=ayrac))
    eksik = {'anahtar', 'turkce'} - set(satirlar[0].keys() if satirlar else [])
    if eksik:
        sys.exit(f'{yol}: sütun yok: {sorted(eksik)} (ayraç {ayrac!r} sanıldı)')
    return satirlar


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--csv', default='data/terms/anatomist/terimler.csv')
    ap.add_argument('--tsv', default='data/terms/tr.tsv')
    ap.add_argument('--parts', default='assets/parts.json')
    ap.add_argument('--kaynak', default='')
    ap.add_argument('--kuru', action='store_true')
    a = ap.parse_args()

    hata, uyari = [], []
    yeni = {}  # anahtar -> (ad, eşler, kaynak, csv satır no)
    ek_bekleyen = []
    for no, r in enumerate(csv_oku(a.csv), 2):
        ad = temiz(r.get('turkce'))
        if not ad:
            continue
        k = temiz(r.get('anahtar'))
        if not k:
            hata.append(f'satır {no}: anahtar boş')
            continue
        esler = [temiz(x) for x in re.split(r'[;,]', r.get('es_anlamlilar') or '') if temiz(x)]
        lat = temiz(r.get('latince'))
        if lat and lat not in esler:
            esler.append(lat)
        kaynak = temiz(r.get('terim_kaynagi')) or temiz(a.kaynak)
        if not kaynak:
            hata.append(f'satır {no} ({k}): terim_kaynagi boş ve --kaynak verilmedi')
            continue
        if k in yeni:
            hata.append(f'satır {no}: {k} ikinci kez dolu (önce satır {yeni[k][3]})')
            continue
        yeni[k] = (ad, esler, kaynak, no)
        for e in (r.get('ek_anahtarlar') or '').split():
            ek_bekleyen.append((e, k))
    for e, k in ek_bekleyen:
        if e not in yeni:
            yeni[e] = yeni[k][:3] + (f'{yeni[k][3]} (ek anahtar)',)

    if os.path.exists(a.parts):
        bilinen = set()
        for p in json.load(open(a.parts, encoding='utf-8')):
            bilinen.add(p['fma'])
            o = p.get('ontology') or ''
            bilinen.add('FMA' + o[4:] if o.startswith('FMA:') else o)
            for on in ('MALE:', 'CT:', 'NLM:'):
                if p['fma'].startswith(on):
                    bilinen.add(p['fma'][len(on):])
        bilinmeyen = sorted(k for k in yeni if k not in bilinen)
        if bilinmeyen:
            uyari.append(f'parts.json\'da olmayan {len(bilinmeyen)} anahtar (grup düğümü olabilir): ' + ' '.join(bilinmeyen[:10]))

    eski = {}
    if os.path.exists(a.tsv):
        satirlar = open(a.tsv, encoding='utf-8').read().splitlines()
        if not satirlar or satirlar[0].split('\t') != BASLIK:
            sys.exit(f'{a.tsv}: başlık {BASLIK} değil')
        for l in satirlar[1:]:
            if l.strip():
                c = l.split('\t')
                if len(c) != 4:
                    sys.exit(f'{a.tsv}: 4 sütun değil: {l!r}')
                eski[c[0]] = c[1:]
    degisen = 0
    for k, (ad, esler, kaynak, no) in yeni.items():
        if k in eski and eski[k] != [ad, '; '.join(esler), kaynak]:
            uyari.append(f'{k}: tr.tsv\'deki "{eski[k][0]}" -> CSV "{ad}" (satır {no})')
            degisen += 1

    for u in uyari:
        print('uyarı:', u, file=sys.stderr)
    if hata:
        for h in hata:
            print('hata:', h, file=sys.stderr)
        sys.exit(f'{len(hata)} hata; {a.tsv} yazılmadı')

    son = dict(eski)
    for k, (ad, esler, kaynak, _) in yeni.items():
        son[k] = [ad, '; '.join(esler), kaynak]
    ozet = (f'CSV\'de dolu {len(yeni)} anahtar (ek anahtarlar dahil); tr.tsv önce {len(eski)}, sonra {len(son)} satır, '
            f'değişen {degisen}')
    if a.kuru:
        print('kuru çalışma:', ozet)
        return
    with open(a.tsv, 'w', encoding='utf-8', newline='\n') as f:
        f.write('\t'.join(BASLIK) + '\n')
        for k in sorted(son):
            f.write('\t'.join([k] + son[k]) + '\n')
    print(f'{a.tsv} yazıldı:', ozet)


if __name__ == '__main__':
    main()
