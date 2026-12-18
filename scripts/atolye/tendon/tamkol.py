# n 1590..1909 tek hacim: n<=1745 on/onsol + el hacimleri. sağ köken x200 y230, sol x1240 y230
import numpy as np
from ortak import S,ONKOL
for yan,on,ox,oy,el,ex,ey,X,Y,W,H in(('sag','on.npy',200,130,'elsag.npy',380,460,200,230,580,730),('sol','onsol.npy',1300,130,'elsol.npy',1240,540,1240,230,660,830)):
    A=np.zeros((320,H,W,3),'u1'); o=np.load(ONKOL+on,mmap_mode='r'); e=np.load(S+el,mmap_mode='r')
    q=o[90:246,Y-oy:]; A[:156,:q.shape[1],ox-X:ox-X+q.shape[2]]=q
    A[:,ey-Y:ey-Y+e.shape[1],ex-X:ex-X+e.shape[2]]=e; np.save(S+f'tam{yan}.npy',A); print(A.shape)
