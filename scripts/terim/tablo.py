#!/usr/bin/env python3
"""Anatomistin dolduracağı Türkçe terim tablosunu üretir (yalnız okur, yalnız çıktıyı yazar).

    python3 scripts/terim/tablo.py [--parts assets/parts.json] [--terms assets/terms.json]
        [--hat data/raw/atolye/yayin/hat.log] [--tr data/terms/tr.tsv] [--cikti data/terms/anatomist/terimler.csv]

Satır başına bir kavram: BodyParts3D'de FMA kimliği, öbür kaynaklarda (HRA, BoneHub, VHF) parça anahtarı. `MALE:`, `NLM:`,
`CT:` önekli parçalar ve ontolojisi FMA olan HRA parçaları kendi FMA satırına düşer (anatomy-prep `terms_json` ile aynı kural).
FMA'sı olmayan bir parçanın İngilizce adı bir FMA kavramınınkiyle aynıysa (büyük/küçük harf farkı yok) o satırın
`ek_anahtarlar` sütununa yazılır: Türkçe ad bir kez girilir, içe aktarma onu bu anahtarlara da yazar.
Türkçe ad bu betikte asla üretilmez; `--tr` dosyasında önceden girilmiş ad varsa sütuna kopyalanır.
Biçim ve içe aktarma: data/terms/README.md.
"""
import argparse, collections, csv, json, os, re, sys

SUTUNLAR = ['sira', 'sistem', 'anahtar', 'ingilizce', 'latince', 'taraf', 'kadin_kaynak', 'erkek_modelde',
            'ek_anahtarlar', 'soru', 'turkce', 'es_anlamlilar', 'terim_kaynagi', 'not']
# Sorular: docs/anatomist-sorular.md. Anahtar FMA -> soru kodları.
SORU = {}
for kod, fmalar in {
    'S1': [38460, 38461, 38463, 38464, 38470, 38471],             # FCR / PL / FDS
    'S2': [38560, 38561, 38460, 38461],                           # dirsek önünde PT / FCR
    'S3': [38495, 38496, 38498, 38499, 38486, 38487],             # ECRL / ECRB, BR
    'S4': [38619, 38620, 38560, 38561, 38516, 38517, 38522, 38523],  # tek kütlede birden çok baş / kas
    'S5': [37668, 37669, 37684, 37685, 37686, 37687],             # olası üçüncü biceps başı
    'S6': [34680, 34681, 34682, 34683, 34684, 34685],             # deltoid parçaları
    'S7': [37695, 37696, 37697, 37698, 37699, 37700, 37665, 37666],  # triceps başları, coracobrachialis
    'S8': [37668, 37669, 38486, 38487],                           # brachialis / brachioradialis sınırı
    'S10': [37388, 37389],                                        # flexor pollicis brevis tarafı
}.items():
    for f in fmalar:
        SORU.setdefault(f'FMA{f}', []).append(kod)

SISTEM_SIRA = ['muscular', 'skeletal', 'nervous', 'cardiovascular', 'respiratory', 'digestive', 'urinary',
               'reproductive', 'endocrine', 'sensory', 'integumentary', 'other', 'grup']


def kavram(p):
    """Parçanın terim anahtarı (anatomy-prep `terms_json` adaylarıyla aynı): FMA ya da kendi anahtarı."""
    k = p['fma']
    for on in ('MALE:', 'CT:', 'NLM:'):
        if k.startswith(on):
            return k[len(on):]
    o = p.get('ontology') or ''
    if o.startswith('FMA:'):
        return 'FMA' + o[4:]
    if re.fullmatch(r'FMA\d+', o):
        return o
    return k


def taraf(ad):
    a = ad.lower()
    if re.search(r'\bright\b', a):
        return 'sağ'
    if re.search(r'\bleft\b', a):
        return 'sol'
    return ''


def hat_listeleri(yol):
    """hat.log: doğrudan kesit yüzeyi alan ve kapıda reddedilen NLM kasları."""
    dogrudan, red = set(), set()
    if not yol or not os.path.exists(yol):
        print(f'uyarı: {yol} yok, NLM ayrıntısı yazılmaz', file=sys.stderr)
        return dogrudan, red
    for l in open(yol, encoding='utf-8'):
        if l.startswith('NLM kasları (doğrudan kesit yüzeyi)'):
            dogrudan |= set(re.findall(r'FMA\d+', l.split(':', 1)[1]))
        elif l.startswith('NLM kasları:') and 'reddedildi' in l:
            red |= set(re.findall(r'FMA\d+', l))
    return dogrudan, red


def kaynak_adi(p, dogrudan, red):
    k = p['fma']
    if k.startswith('NLM:'):
        return 'NLM kesit (doğrudan yüzey)' if k[4:] in dogrudan else 'NLM kesit (şablon uydurma)'
    if k.startswith('MALE:'):
        return 'erkekten uyarlama' + ('; NLM kapıda reddedildi' if k[5:] in red else '')
    for on, ad in (('CT:', 'kadının BT\'si'), ('VHF:', 'VHF bacak seti'), ('HRA:', 'HRA'), ('BH:', 'BoneHub (kadın BT)'),
                   ('DONOR:', 'başka kadın bağışçı')):
        if k.startswith(on):
            return ad
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--parts', default='assets/parts.json')
    ap.add_argument('--terms', default='assets/terms.json')
    ap.add_argument('--hat', default='data/raw/atolye/yayin/hat.log')
    ap.add_argument('--tr', default='data/terms/tr.tsv')
    ap.add_argument('--cikti', default='data/terms/anatomist/terimler.csv')
    a = ap.parse_args()

    parts = json.load(open(a.parts, encoding='utf-8'))
    dogrudan, red = hat_listeleri(a.hat)
    gruplar = collections.OrderedDict()
    for p in parts:
        gruplar.setdefault(kavram(p), []).append(p)
    # Tarafsız bir ontolojiyi (ör. menisküs FMA64019) paylaşan sağ ve sol HRA düğümleri kendi anahtarlarıyla ayrı satır olur.
    for k in list(gruplar):
        yanlar = {m.group(1) for p in gruplar[k] if (m := re.search(r'_(L|R)(_[a-z0-9]+)?$', p['fma']))}
        if len(yanlar) > 1 and all(p['fma'].startswith('HRA:') for p in gruplar[k]):
            for p in gruplar.pop(k):
                gruplar.setdefault(p['fma'], []).append(p)
    # Grup düğümleri (terms.json'da olup parts.json'da olmayan anahtarlar: BH:HAND_LEFT, NLM:muscles ...).
    grup_ad = {}
    if os.path.exists(a.terms):
        bilinen = {p['fma'] for p in parts} | set(gruplar)
        for k, v in json.load(open(a.terms, encoding='utf-8')).items():
            if k not in bilinen and 'en' in v:
                grup_ad[k] = v['en']['name']

    satir = {}
    for k, ps in gruplar.items():
        erkek = [p for p in ps if 'body' not in p]
        ana = erkek[0] if erkek else ps[0]
        adlar = sorted({p['name'] for p in ps})
        kaynaklar = sorted({s for p in ps if (s := kaynak_adi(p, dogrudan, red))})
        sistemler = sorted({p['system'] for p in ps}, key=SISTEM_SIRA.index)
        notlar = []
        if len({x.lower() for x in adlar}) > 1:
            notlar.append('kaynaklarda farklı İngilizce ad: ' + ' | '.join(adlar))
        if len(sistemler) > 1:
            notlar.append('birden çok sistemde: ' + ', '.join(sistemler))
        m = re.search(r'_(L|R)(_[a-z0-9]+)?$', k) if k.startswith('HRA:') and not k.startswith('HRA:Allen_') else None
        yan = taraf(ana['name']) or ({'L': 'sol', 'R': 'sağ'}[m.group(1)] if m else '')
        satir[k] = dict(sistem=sistemler[0], anahtar=k, ingilizce=ana['name'], taraf=yan,
                        kadin_kaynak='; '.join(kaynaklar) or 'yok (yalnız erkek model)',
                        erkek_modelde='evet' if erkek else 'hayır', ek=[], soru=' '.join(SORU.get(k, [])),
                        not_=' · '.join(notlar), fma=k.startswith('FMA'))
    for k, ad in grup_ad.items():
        satir[k] = dict(sistem='grup', anahtar=k, ingilizce=ad, taraf=taraf(ad), kadin_kaynak='grup düğümü',
                        erkek_modelde='hayır', ek=[], soru='', not_='', fma=False)

    # FMA'sız anahtarları aynı İngilizce adlı FMA satırına bağla.
    fma_ad = collections.defaultdict(list)
    for k, s in satir.items():
        if s['fma']:
            fma_ad[s['ingilizce'].lower()].append(k)
    for k in [k for k, s in satir.items() if not s['fma']]:
        hedef = fma_ad.get(satir[k]['ingilizce'].lower(), [])
        if len(hedef) == 1:
            h = satir[hedef[0]]
            h['ek'].append(k)
            if satir[k]['kadin_kaynak'] not in h['kadin_kaynak']:
                h['kadin_kaynak'] = '; '.join(x for x in [h['kadin_kaynak'].replace('yok (yalnız erkek model)', ''),
                                                          satir[k]['kadin_kaynak']] if x)
            del satir[k]

    # Önceden girilmiş Türkçe (tr.tsv) korunur.
    onceki = {}
    if os.path.exists(a.tr):
        r = list(csv.reader(open(a.tr, encoding='utf-8'), delimiter='\t'))
        for row in r[1:]:
            if row:
                onceki[row[0]] = row

    ayni = collections.defaultdict(list)
    for k, s in satir.items():
        ayni[s['ingilizce'].lower()].append(k)
    for k, s in satir.items():
        diger = [x for x in ayni[s['ingilizce'].lower()] if x != k]
        if diger:
            s['not_'] = ' · '.join(x for x in [s['not_'], 'aynı İngilizce ad: ' + ' '.join(sorted(diger))] if x)

    def sira_anahtari(s):
        ad = re.sub(r'\b(left|right)\b', '', s['ingilizce'].lower()).strip()
        return (SISTEM_SIRA.index(s['sistem']), 0 if s['soru'] else 1, ad, s['taraf'], s['anahtar'])

    os.makedirs(os.path.dirname(a.cikti) or '.', exist_ok=True)
    say = collections.Counter()
    with open(a.cikti, 'w', encoding='utf-8-sig', newline='') as f:
        w = csv.writer(f, delimiter=';', quoting=csv.QUOTE_MINIMAL)
        w.writerow(SUTUNLAR)
        for i, s in enumerate(sorted(satir.values(), key=sira_anahtari), 1):
            o = onceki.get(s['anahtar'], ['', '', '', ''])
            w.writerow([i, s['sistem'], s['anahtar'], s['ingilizce'], '', s['taraf'], s['kadin_kaynak'],
                        s['erkek_modelde'], ' '.join(sorted(s['ek'])), s['soru'], o[1], o[2], o[3], s['not_']])
            say[s['sistem']] += 1
    print(f'{a.cikti}: {sum(say.values())} satır; ' + ', '.join(f'{k} {say[k]}' for k in SISTEM_SIRA if say[k]))


if __name__ == '__main__':
    main()
