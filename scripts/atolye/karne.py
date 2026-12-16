"""Kalite karnesi. karne.py <simetri.tsv> <hat günlüğü> <çıktı.json> [önceki karne.json]
Eşikler geçici seçim, tıbbi ölçüt değil; amaç bakılacak kası sıralamak. Gerçek hata oranı insan denetiminden gelir (inceleme/sunucu.py)."""
import sys,csv,re,json,numpy as np
from scipy import ndimage as nd
sys.path.insert(0,__import__('os').path.dirname(__file__)+'/inceleme')
from ortak import *
tsv,log,cik=sys.argv[1:4]; once={r['kas']:r for r in json.load(open(sys.argv[4]))['kaslar']} if len(sys.argv)>4 else {}
G=open(log,errors='replace').read().splitlines(); binme={}
for l in G:
    if l.startswith(('NLM binme','erkek kas binmesi (')):
        for f,v in re.findall(r'(FMA\d+) [\d.]+->([\d.]+)%',l): binme.setdefault(f,float(v)) if not l.startswith('NLM') else binme.__setitem__(f,float(v))
deri={f:float(v) for l in G if l.startswith('deri dışı önce') for f,v in re.findall(r'(FMA\d+) (\d+)%',l)}
out=[]
for r in csv.DictReader(open(tsv),delimiter='\t'):
    if r['beden']!='kadın' or r['sistem']!='muscular': continue
    o=float(r['hacim_sol'])/max(float(r['hacim_sağ']),1e-9); f=[r[k].split(':')[-1] for k in('sol','sağ')]; src=[r[k].split(':')[0] for k in('sol','sağ')]
    b=[binme.get(x) for x in f]; d=[deri.get(x) for x in f]; u=[]; p=0
    h=abs(np.log(o)) if o>0 else 9
    if h>np.log(1.25): u.append('hacim'); p+=min(h/np.log(1.25),5)
    for k,e in(('şekil_mm',3),('yer_mm',8)):
        v=float(r[k])
        if v>e: u.append(k[:-3]); p+=min(v/e,5)
    m=max([x for x in b if x is not None],default=0)
    if m>20: u.append('binme'); p+=m/20
    m=max([x for x in d if x is not None],default=0)
    if m>10: u.append('deri dışı'); p+=m/10
    ad=r['kas'].replace('@ ','').replace('  ',' '); q=dict(kas=ad,kaynak=src,fma=f,hacim=[float(r['hacim_sol']),float(r['hacim_sağ'])],yer=float(r['yer_mm']),sekil=float(r['şekil_mm']),binme=b,deri=d,uyari=u,puan=round(p,2))
    if ad in once: q['onceki']=once[ad]['puan']
    out.append(q)
out.sort(key=lambda q:-q['puan'])
# Kesitler arası sıçrama: aynı etiketin alanı/merkezi komşu kesitte birden değişiyorsa sınır orada kaçmış olabilir.
sic=[]
for yan in K:
    v=yukle(yan)
    for i,a in enumerate(AD):
        if a=='COP': continue
        S=[]
        for n in range(v['n1'],v['n2']+1):
            y,x=np.nonzero(v['E'][n-v['en']]==i+1); S.append((len(x),x.mean() if len(x) else 0,y.mean() if len(x) else 0))
        S=np.array(S)
        for k in range(1,len(S)):
            A,B=S[k-1],S[k]
            if min(A[0],B[0])<300: continue
            al=abs(np.log(B[0]/A[0])); mm=np.hypot(*(B[1:]-A[1:]))*.33
            if al>np.log(1.35) or mm>2.5: sic.append(dict(yan=yan,kas=a,n=v['n1']+k,alan=round(float(B[0]/A[0]),2),kayma=round(float(mm),1),puan=round(float(al/np.log(1.35)+mm/2.5),2)))
sic.sort(key=lambda s:-s['puan'])
json.dump(dict(kaynak=[tsv,log],kaslar=out,sicrama=sic),open(cik,'w'),ensure_ascii=False)
print('kas çifti',len(out),'uyarılı',sum(bool(q['uyari']) for q in out),'binme bilinen',len(binme),'sıçrama',len(sic)); [print(q['puan'],q['kas'],q['uyari']) for q in out[:12]]; [print(s) for s in sic[:12]]
