"""Kesit çizimi: ciz.py <çıktı.png> <n,n,...> [--ham] [--atlas] [--etiket] [--tohum] [--kutu x0:x1,y0:y1] [--buyut k]
--ham: yalnız kesit + 50 px ızgara (koordinat tam kesit pikseli); --tohum: tohum.py noktaları; --etiket: etiket.npy sınırları;
--atlas: erkek atlası (muscle-split-work/atlas-v6.bin) kas merkezleri ve sınırları, tohum okumaya yardım (yalnız ipucu)."""
import sys,os,numpy as np
from PIL import Image,ImageDraw
from scipy import ndimage as nd
from ortak import *
a=sys.argv; out=a[1]; ns=[int(x) for x in a[2].split(',')]; op=lambda k:k in a
kx0,kx1,ky0,ky1=X0,X1,Y0,Y1
if '--kutu' in a: (kx0,kx1),(ky0,ky1)=[tuple(map(int,s.split(':'))) for s in a[a.index('--kutu')+1].split(',')]
B=int(a[a.index('--buyut')+1]) if '--buyut' in a else 1
V=np.load(S+'hacim.npy',mmap_mode='r'); E=np.load(S+'etiket.npy',mmap_mode='r') if op('--etiket') and os.path.exists(S+'etiket.npy') else None
pal=[(255,60,60),(60,255,60),(80,160,255),(255,255,0),(255,0,255),(0,255,255),(255,150,0),(170,90,255),(255,255,255),(120,255,180),(255,120,180),(180,180,60),(0,200,120),(200,120,60),(120,200,255)]
renk=lambda l:(150,150,150) if l==XL else pal[((l-1)//2)%len(pal)]
if op('--atlas'):
    am,ix=atlas_index(); F2K={f:(k,'R' if j==0 else 'L') for k,*fs in KAS for j,f in enumerate(fs)}
tiles=[]
for n in ns:
    im=V[n-N0,ky0-Y0:ky1-Y0,kx0-X0:kx1-X0].copy()
    if E is not None:
        L=np.asarray(E[n-N0,ky0-Y0:ky1-Y0,kx0-X0:kx1-X0]); e=np.zeros(L.shape,bool)
        e[:-1]|=L[:-1]!=L[1:]; e[:,:-1]|=L[:,:-1]!=L[:,1:]
        for l in np.unique(L):
            if l: q=L==l; im[q]=(im[q]*.6+np.array(renk(int(l)))*.4).astype('u1'); im[e&q]=renk(int(l))
    P=Image.fromarray(im).resize(((kx1-kx0)*B,(ky1-ky0)*B)); d=ImageDraw.Draw(P)
    if op('--ham') or op('--tohum'):
        for x in range((kx0//50+1)*50,kx1,50): d.line([((x-kx0)*B,0),((x-kx0)*B,P.height)],fill=(70,70,90) if x%100 else (120,120,150)); x%100==0 and d.text(((x-kx0)*B+2,2),str(x),fill=(200,200,255))
        for y in range((ky0//50+1)*50,ky1,50): d.line([(0,(y-ky0)*B),(P.width,(y-ky0)*B)],fill=(70,70,90) if y%100 else (120,120,150)); y%100==0 and d.text((2,(y-ky0)*B+2),str(y),fill=(200,200,255))
    if op('--atlas'):
        z=n-1001
        for key,e in ix.items():
            f=int(key.split('FMA')[-1]) if 'FMA' in key else 0
            lo,dm=e['lo'],e['dim']
            if f not in F2K or not lo[2]<=z<lo[2]+dm[2]: continue
            s=np.asarray(am[e['off']+(z-lo[2])*dm[0]*dm[1]:e['off']+(z-lo[2]+1)*dm[0]*dm[1]]).reshape(dm[1],dm[0])!=0
            if s.sum()<5: continue
            cy,cx=nd.center_of_mass(s); X=(lo[0]+cx)*3+1-kx0; Y=(lo[1]+cy)*3+1-ky0
            k,yn=F2K[f]; d.text((X*B-8,Y*B-5),k+yn[0].lower(),fill=(255,255,255),stroke_width=1,stroke_fill=(0,0,0))
    if op('--tohum'):
        T=tohumlar().T
        if n in T:
            for k,P_ in T[n].items():
                for x,y in P_:
                    c=(150,150,150) if k=='X' else renk(etiket(k[:-1],k[-1])); X=(x-kx0)*B; Y=(y-ky0)*B; d.ellipse([X-4,Y-4,X+4,Y+4],outline=c,width=2); d.text((X+5,Y-5),k,fill=c)
    d.text((4,P.height-14),f'n {n}',fill=(255,255,255)); tiles.append(P)
W=sum(t.width for t in tiles); o=Image.new('RGB',(W,tiles[0].height)); x=0
for t in tiles: o.paste(t,(x,0)); x+=t.width
o.save(out)
