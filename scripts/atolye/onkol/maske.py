"""Sağ kolu gövdeden ayıran maske: kol.npy -> kolmaske.npy (n 1380..1830, yarım çözünürlük). Solun maskesini onkol.py kendi kurar."""
import numpy as np
from scipy import ndimage as nd
from skimage import segmentation
from ortak import S
V=np.load(S+'kol.npy').astype('f4')
# n 1493-1497 boş: ara değer
for k in range(113,118): t=(k-110)/9; V[k]=V[110]*(1-t)+V[119]*t
# mavi (jel) olmayan yer beden; kol boyunca elle konan orta çizgi (n,y,x) ile gövde yarışır
G=nd.gaussian_filter(V,(1,1,1,0)); body=(G[...,0]>G[...,2]+3)&(G[...,0]>34); body[...,:22]=0
for k in range(451): body[k]=nd.binary_fill_holes(body[k])
body=nd.binary_opening(body,np.ones((1,5,5)))
yy,xx=np.ogrid[:390,:270]
P=np.array([(1380,120,105),(1440,124,110),(1500,110,95),(1548,110,90),(1600,150,100),(1640,200,115),(1680,240,135),(1715,262,145),(1750,300,165),(1790,325,175),(1830,340,190)],float)
W=nd.distance_transform_edt(body,sampling=(50,1,1)); 
mk=np.zeros(body.shape,'i2')
for k in range(451):
    n=k+1380; y=np.interp(n,P[:,0],P[:,1]);x=np.interp(n,P[:,0],P[:,2]); mk[k][(np.hypot(yy-y,xx-x)<8)&body[k]]=1
    mk[k][:, 262:][body[k][:,262:]]=2
L=segmentation.watershed(-W,mk,mask=body)==1; L=nd.binary_fill_holes(L); np.save(S+'kolmaske.npy',L)
