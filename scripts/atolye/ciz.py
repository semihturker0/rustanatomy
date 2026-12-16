"""Önce/sonra çizimi (Blender, ekransız): aynı kamera, iki model.
ciz.py -- <önce.glb> <sonra.glb> <iskelet.glb> <çıktı klasörü> <ad=FMA,FMA,...>...
Her takım için, kasların bulunduğu beden yanı başına üç yön: <ad>-<yan>-<yön>-<once|sonra>.png. Takımdaki kaslar renkli,
ötekiler soluk. `ad=beden` bütün bedeni önden ve arkadan çizer."""
import bpy,colorsys,re,sys
from mathutils import Vector
once,sonra,iskelet,C,*T=sys.argv[sys.argv.index('--')+1:]; T=dict(t.split('=',1) for t in T)
for o in list(bpy.data.objects): bpy.data.objects.remove(o)
def mat(c):
    m=bpy.data.materials.new('m'); m.use_nodes=True; b=m.node_tree.nodes['Principled BSDF']; b.inputs['Base Color'].default_value=(*c,1); b.inputs['Roughness'].default_value=.6; return m
kemik=mat((.8,.76,.65)); soluk=mat((.46,.40,.38))
# Komşu FMA'lar (sağ/sol çift numaralı) ayrı renk alsın diye altın oranla dağıtılır.
renk=lambda f: mat(colorsys.hsv_to_rgb((int(f)*.381966)%1,.65,.62))
def oku(f):
    e=set(bpy.data.objects); bpy.ops.import_scene.gltf(filepath=f); return [o for o in set(bpy.data.objects)-e if o.type=='MESH']
fma=lambda o: (re.search(r'FMA(\d+)',o.name) or [0,None])[1]
K=oku(iskelet); M={'once':oku(once),'sonra':oku(sonra)}; R={}
for o in K: o.data.materials.clear(); o.data.materials.append(kemik)
s=bpy.context.scene; s.render.engine='CYCLES'; s.cycles.samples=8; s.render.use_persistent_data=True; s.render.threads_mode='FIXED'; s.render.threads=4
s.world=bpy.data.worlds.new('w'); s.world.use_nodes=True; s.world.node_tree.nodes['Background'].inputs[0].default_value=(.5,.5,.55,1)
L=bpy.data.objects.new('l',bpy.data.lights.new('l','SUN')); L.data.energy=3; bpy.context.collection.objects.link(L)
cam=bpy.data.objects.new('c',bpy.data.cameras.new('c')); bpy.context.collection.objects.link(cam); s.camera=cam; cam.data.type='ORTHO'
kose=lambda O:[o.matrix_world@Vector(c) for o in O for c in o.bound_box]
def kutu(P): return Vector([min(v[i] for v in P) for i in range(3)]),Vector([max(v[i] for v in P) for i in range(3)])
def cek(ad,P,yonler,w,h,hepsi=False):
    a,b=kutu(P); m=(a+b)/2; B=[Vector((x,y,z)) for x in(a.x,b.x) for y in(a.y,b.y) for z in(a.z,b.z)]; D=[]
    for y,d in yonler:
        d=Vector(d).normalized(); q=d.to_track_quat('Z','Y'); X=[q.inverted()@(v-m) for v in B]; D.append((y,d,q,1.12*max(2*max(abs(v.x) for v in X)*h/w,2*max(abs(v.y) for v in X))))
    s.render.resolution_x=w; s.render.resolution_y=h
    # Uzaktaki parçalar çizilmez: hem hızlı hem önü kapanmaz.
    pay=Vector((.06,.06,.06)); yakin=lambda o: hepsi or all(x[i]<b[i]+pay[i] and y[i]>a[i]-pay[i] for x,y in[kutu(kose([o]))] for i in range(3))
    for o in K: o.hide_render=not yakin(o)
    for k in M:  # model başına bütün yönler: sahne yapısı bir kez kurulur
        for j in M:
            for o in M[j]: o.hide_render=j!=k or not yakin(o)
        for y,d,q,olcek in D:
            cam.location=m+d*3; cam.rotation_euler=q.to_euler(); L.rotation_euler=(d+Vector((.3,0,.5))).to_track_quat('Z','Y').to_euler(); cam.data.ortho_scale=olcek
            s.render.filepath=f'{C}/{ad}-{y}-{k}.png'; bpy.ops.render.render(write_still=True)
for ad,l in T.items():
    tum=l=='beden'; F=set(re.findall(r'\d+',l))
    for k in M:
        for o in M[k]:
            f=fma(o); m=soluk
            if f and (tum or f in F): m=R.setdefault(f,None) or renk(f); R[f]=m
            elif tum: m=soluk
            o.data.materials.clear(); o.data.materials.append(m)
    if tum: cek(ad+'-tum',kose(M['sonra']+K),(('on',(0,-1,0)),('arka',(0,1,0))),600,1200,True); continue
    for yan,g in(('sag',-1),('sol',1)):
        # Kasın yanı merkezine göre; önce ve sonra kutularının birleşimi aynı kadrajı verir.
        O=[o for k in M for o in M[k] if fma(o) in F and g*sum(v.x for v in kose([o]))>0]
        if O: cek(f'{ad}-{yan}',kose(O),(('on',(g*.4,-1,0)),('dis',(g,0,0)),('arka',(g*.4,1,0))),480,600)
