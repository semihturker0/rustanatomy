"""Tam hattın özeti, öncekiyle karşılaştırmalı. ozet.py <yeni klasör> [önceki klasör] -> ozet.md (her klasörde hat.log, karne.json)"""
import json,re,sys
def oku(d):
    g=open(d+'/hat.log',errors='replace').read(); k={r['kas']:r for r in json.load(open(d+'/karne.json'))['kaslar']}; bul=lambda p:(re.search(p,g,re.M) or [0,'-'])[1]
    nlm=set(re.findall(r'FMA\d+(?= [\d.]+->[\d.]+ mm)',g))|set(re.findall(r'FMA\d+',bul(r'^NLM kasları \(doğrudan kesit yüzeyi\): (.*)')))
    return dict(k=k,nlm=nlm,s={'Kadının kesitinden gelen kas':bul(r'^NLM kasları \(şablon uydurma\): (\d+)'),'- bunlardan doğrudan yüzey':bul(r'^NLM kasları \(doğrudan kesit yüzeyi\): (\d+)'),'Binme ortancası % (şablonla uydurulanlar)':bul(r'^NLM binme .*?-> ([\d.]+)%'),'Sol-sağ hacmi tutmayan çift':sum('hacim' in r['uyari'] for r in k.values()),'Uyarılı çift':sum(bool(r['uyari']) for r in k.values())})
Y=oku(sys.argv[1]); E=oku(sys.argv[2]) if len(sys.argv)>2 else None; L=['| | '+('Önce | ' if E else '')+'Sonra |','|---|'+('---|' if E else '')+'---|']
for a,v in Y['s'].items(): L.append(f"| {a} | "+(f"{E['s'][a]} | " if E else '')+f'{v} |')
if E:
    for ad,x in(('Kadından gelmeye başlayan',Y['nlm']-E['nlm']),('Artık erkekten gelen (DÜŞEN)',E['nlm']-Y['nlm'])): L+=['',f'**{ad}:** '+(', '.join(sorted(x)) or 'yok')]
    f=sorted((r['puan']-E['k'][a]['puan'],a) for a,r in Y['k'].items() if a in E['k'])
    for ad,x in(('En çok kötüleşen',f[::-1]),('En çok iyileşen',f)):
        L+=['',f'**{ad}** (şüphe puanı önce -> sonra)']+([f"- {a}: {E['k'][a]['puan']} -> {Y['k'][a]['puan']} {', '.join(Y['k'][a]['uyari'])}" for d,a in x[:8] if abs(d)>.3 and (d>0)==(ad[8]=='k')] or ['- yok'])
L+=['','Ölçüler resmin yerine geçmez: `resim-*.png` dosyalarına bak.']; t='\n'.join(L); open(sys.argv[1]+'/ozet.md','w').write(t+'\n'); print(t)
