"""ciz.py çıktılarını tek resimde toplar: üst sıra ESKI, alt sıra YENI. birlestir_resim.py <klasör> <ad> <çıktı.png>"""
import glob,os,sys
from PIL import Image,ImageDraw
d,ad,c=sys.argv[1:]; S=sorted(glob.glob(f'{d}/{ad}-*-once.png')); assert S,'çizim yok'
I=[[Image.open(f.replace('-once.png',f'-{k}.png')).convert('RGB') for f in S] for k in('once','sonra')]; w,h=I[0][0].size; W=Image.new('RGB',(w*len(S),2*(h+36)),'white'); D=ImageDraw.Draw(W)
for r,k in enumerate(('ESKI','YENI')):
    for i,f in enumerate(S): W.paste(I[r][i],(i*w,r*(h+36)+36)); D.text((i*w+12,r*(h+36)+4),f"{k}  {os.path.basename(f)[len(ad)+1:-9]}",fill='black',font_size=24)
W.thumbnail((2400,2400)); W.save(c); [os.remove(f.replace('-once.png',f'-{k}.png')) for f in S for k in('once','sonra')]
