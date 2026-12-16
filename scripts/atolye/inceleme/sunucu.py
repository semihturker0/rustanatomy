"""Kesit inceleme sayfası: yalnız 127.0.0.1:8093, code-server'ın /proxy/8093/ adresinden. Notlar: data/raw/atolye/inceleme/notlar.jsonl"""
import http.server,io,json,os,random,threading,time,math,numpy as np
from PIL import Image
from ortak import *
B=os.path.dirname(os.path.abspath(__file__))+'/'; N=os.environ.get('NOTLAR',VERI+'notlar.jsonl'); kilit=threading.Lock(); V={y:yukle(y) for y in K}
KARAR={'dogru','ad-yanlis','sinir-yanlis','emin-degil'}
def notlar():
    if not os.path.exists(N): return []
    return [json.loads(l) for l in open(N) if l.strip()]
def wilson(k,n,z=1.96):
    if not n: return None
    p=k/n; d=1+z*z/n; c=(p+z*z/2/n)/d; h=z*math.sqrt(p*(1-p)/n+z*z/4/n/n)/d; return [round(100*x,1) for x in(p,max(0,c-h),min(1,c+h))]
def oran():
    """Yalnız rastgele noktalar ve şimdiki etiket sürümü sayılır; kendi seçtiğin noktalar oranı şişirir. Son karar geçerli."""
    son={(q['kisi'],q['yan'],q['n'],q['x'],q['y']):q for q in notlar() if q['rastgele'] and q['surum']==V[q['yan']]['surum']}
    O={}
    for q in son.values():
        s=O.setdefault(q['kisi'],dict(n=0,hata=0,emin_degil=0))
        if q['karar']=='emin-degil': s['emin_degil']+=1
        else: s['n']+=1; s['hata']+=q['karar']!='dogru'
    for s in O.values(): s['oran']=wilson(s['hata'],s['n'])
    return O
def nokta():
    # Kas dokusunun her vokseli eşit olasılıklı: oran hacim ağırlıklı çıkar.
    while True:
        y=random.choices(list(V),[v['E'].size for v in V.values()])[0]; v=V[y]; e=v['E']; k,j,i=[random.randrange(s) for s in e.shape]; t=int(e[k,j,i])
        if t and AD[t-1]!='COP': return dict(yan=y,n=k+v['en'],x=i+v['x0'],y=j+v['y0'])
class H(http.server.BaseHTTPRequestHandler):
    def log_message(s,*a): pass
    def ver(s,b,t='application/json',k=200):
        if not isinstance(b,bytes): b=json.dumps(b,ensure_ascii=False).encode()
        s.send_response(k); s.send_header('Content-Type',t); s.send_header('Content-Length',str(len(b))); s.send_header('Cache-Control','no-store'); s.end_headers(); s.wfile.write(b)
    def do_GET(s):
        p=s.path.split('?')[0].strip('/').split('/')
        if p==['']: return s.ver(open(B+'sayfa.html','rb').read(),'text/html; charset=utf-8')
        if p==['bilgi']: return s.ver(dict(ad=AD,uzun=UZUN,yan={y:dict(x0=v['x0'],y0=v['y0'],n1=v['n1'],n2=v['n2'],g=v['E'].shape[2],h=v['E'].shape[1],surum=v['surum']) for y,v in V.items()}))
        if p==['karne']: return s.ver(open(VERI+'karne.json','rb').read()) if os.path.exists(VERI+'karne.json') else s.ver(dict(kaslar=[],sicrama=[]))
        if p==['notlar']: return s.ver(dict(notlar=notlar()[-300:],oran=oran()))
        if p==['nokta']: return s.ver(nokta())
        if len(p)==3 and p[0] in('renk','etiket') and p[1] in V and p[2].isdigit():
            v=V[p[1]]; n=int(p[2])
            if v['n1']<=n<=v['n2']:
                o=io.BytesIO()
                if p[0]=='renk': Image.fromarray(np.array(v['R'][n-v['rn']])).save(o,'JPEG',quality=92); t='image/jpeg'
                else: Image.fromarray(np.array(v['E'][n-v['en']])).save(o,'PNG'); t='image/png'
                return s.ver(o.getvalue(),t)
        s.ver(dict(hata='yok'),k=404)
    def do_POST(s):
        try:
            u=int(s.headers.get('Content-Length','0')); assert s.path.strip('/')=='not' and 0<u<8000 and s.headers.get('Content-Type','').startswith('application/json')
            q=json.loads(s.rfile.read(u)); v=V[q['yan']]; n,x,y=int(q['n']),int(q['x']),int(q['y']); assert q['karar'] in KARAR and v['n1']<=n<=v['n2']
            j,i=y-v['y0'],x-v['x0']; assert 0<=j<v['E'].shape[1] and 0<=i<v['E'].shape[2]
            t=int(v['E'][n-v['en'],j,i]); kisi=str(q.get('kisi','')).strip()[:60]; assert kisi
            r=dict(zaman=time.strftime('%Y-%m-%d %H:%M:%S'),kisi=kisi,yan=q['yan'],n=n,x=x,y=y,etiket=AD[t-1] if t else None,karar=q['karar'],oneri=str(q.get('oneri',''))[:60],aciklama=str(q.get('aciklama',''))[:1500],rastgele=bool(q.get('rastgele')),surum=v['surum'])
        except Exception as e: return s.ver(dict(hata='geçersiz not'),k=400)
        with kilit,open(N,'a') as f: f.write(json.dumps(r,ensure_ascii=False)+'\n')
        s.ver(r)
if __name__=='__main__': http.server.ThreadingHTTPServer(('127.0.0.1',int(os.environ.get('PORT','8093'))),H).serve_forever()
