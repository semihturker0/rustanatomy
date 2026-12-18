# el ve bilek: tam çözünürlük renkli hacimler (a,b,c ortalaması), n 1590..1909; sağ x 380..760 y 500..960, sol x 1260..1680 y 600..1060
# Eskiden Blender'ın görüntü okuyucusuyla okunuyordu; onunla bayt bayt aynı olsun diye bayt * float32(1/255) (255'e bölmek değil).
import numpy as np,os
from skimage import io
from ortak import PNG,S
os.makedirs(S,exist_ok=True)
def img(n,s='a'):
    for r in('thorax','abdomen','head'):
        f=PNG+f'{r}/avf{n}{s}.png'
        if os.path.exists(f) and os.path.getsize(f)>50000: return io.imread(f)[...,:3].astype('f4')*np.float32(1/255)
N=range(1590,1910); A=np.zeros((len(N),500,400,3),'u1'); B=np.zeros((len(N),520,460,3),'u1'); bos=[]
for i,n in enumerate(N):
    L=[x for x in (img(n,s) for s in 'abc') if x is not None]
    if not L: bos.append(n); continue
    a=np.mean(L,0)*255; A[i]=a[460:960,380:780]; B[i]=a[540:1060,1240:1700]
np.save(S+'elsag.npy',A); np.save(S+'elsol.npy',B); print('boş',bos)
