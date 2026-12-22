"""uc_boyut.py / karsilastir_yerlesik.py çıktısını (meta.json + musclemap.bin + <ikinci>.bin) Blender'da PNG'ye çizer:
yan yana MuscleMap | ikinci kaynak (meta['kaynak']'taki musclemap dışındaki: nlm ya da hat10).

Kullanım: blender --python uc_boyut_ciz.py -- <uc-boyut klasörü> <çıktı klasörü> [iş parçacığı]
Görüntüleyici koordinatı (x = sol, y = üst, z = ön) Blender'a (X = sol, Y = arka, Z = üst) = BT LPS çevrilir: önden
bakınca (kamera -Y'de) hastanın solu ekranın sağında. Başlıklar ayrıca (PIL ile) eklenir: bkz. uc_boyut_baslik.py.
"""
import json
import sys
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector

arg = sys.argv[sys.argv.index('--') + 1:]
kaynak, cikti = Path(arg[0]), Path(arg[1])
is_parcacigi = int(arg[2]) if len(arg) > 2 else 2
cikti.mkdir(parents=True, exist_ok=True)
meta = json.load(open(kaynak / 'meta.json'))
ARA = 420.0   # yan yana kaydırma (mm)

bpy.ops.wm.read_factory_settings(use_empty=True)
s = bpy.context.scene
s.render.engine = 'CYCLES'
s.cycles.samples = 16
s.cycles.use_denoising = True
s.render.threads_mode = 'FIXED'
s.render.threads = is_parcacigi
s.render.film_transparent = False
dunya = bpy.data.worlds.new('w')
s.world = dunya
dunya.use_nodes = True
dunya.node_tree.nodes['Background'].inputs[0].default_value = (0.08, 0.085, 0.095, 1)
dunya.node_tree.nodes['Background'].inputs[1].default_value = 0.6

mat_onbellek = {}


def malzeme(v, kemik):
    if v in mat_onbellek:
        return mat_onbellek[v]
    m = bpy.data.materials.new('m%s' % v)
    m.use_nodes = True
    b = m.node_tree.nodes['Principled BSDF']
    r = [c / 255 for c in meta['etiket'][str(v)]['renk']]
    if kemik:
        r = [0.85, 0.82, 0.76]
    b.inputs['Base Color'].default_value = (*[c ** 2.2 for c in r], 1)
    b.inputs['Roughness'].default_value = 0.6
    mat_onbellek[v] = m
    return m


IKINCI = next(k for k in meta['kaynak'] if k != 'musclemap')
nesneler = {'musclemap': {}, IKINCI: {}}
for ad in ('musclemap', IKINCI):
    buf = (kaynak / (ad + '.bin')).read_bytes()
    for p in meta['kaynak'][ad]:
        pos = np.frombuffer(buf, '<f4', p['nv'] * 3, p['o']).reshape(-1, 3)
        tri = np.frombuffer(buf, '<u4', p['nt'] * 3, p['o'] + p['nv'] * 12)
        P = np.stack([pos[:, 0], -pos[:, 2], pos[:, 1]], 1)   # (x, y, z) -> (x, -z, y), determinant +1
        me = bpy.data.meshes.new('%s_%d' % (ad, p['v']))
        me.vertices.add(len(P))
        me.vertices.foreach_set('co', P.ravel())
        me.loops.add(len(tri))
        me.loops.foreach_set('vertex_index', tri)
        n = len(tri) // 3
        me.polygons.add(n)
        me.polygons.foreach_set('loop_start', np.arange(0, 3 * n, 3))
        me.polygons.foreach_set('loop_total', np.full(n, 3))
        me.update()
        me.polygons.foreach_set('use_smooth', np.ones(n, bool))
        e = meta['etiket'][str(p['v'])]
        me.materials.append(malzeme(p['v'], e['kemik']))
        o = bpy.data.objects.new(me.name, me)
        o.location.x = -ARA / 2 if ad == 'musclemap' else ARA / 2
        s.collection.objects.link(o)
        nesneler[ad][p['v']] = (o, e)

isik = bpy.data.objects.new('isik', bpy.data.lights.new('isik', 'SUN'))
isik.data.energy = 3.0
s.collection.objects.link(isik)
dolgu = bpy.data.objects.new('dolgu', bpy.data.lights.new('dolgu', 'SUN'))
dolgu.data.energy = 0.8
s.collection.objects.link(dolgu)
cam = bpy.data.objects.new('cam', bpy.data.cameras.new('cam'))
cam.data.type = 'ORTHO'
cam.data.clip_end = 10000
s.collection.objects.link(cam)
s.camera = cam


def ciz(dosya, gorunur, yon, kutu_etiket=None, en=1800, boy=1300):
    """gorunur(kaynak, etiket, e) -> bool. yon: kameradan modele bakış yönü (Blender). kutu_etiket: çerçeve bu etiketlere."""
    d = Vector(yon).normalized()
    q = d.to_track_quat('-Z', 'Y')   # kamera: -Z bakış yönü d, yerel Y dünya +Z'ye (yukarı) en yakın
    sag = q @ Vector((1, 0, 0))
    for ad, dd in nesneler.items():
        for v, (o, e) in dd.items():
            o.hide_render = not gorunur(ad, v, e)
            if YAN_YANA[0]:   # MuscleMap her bakışta ekranın solunda
                o.location.x = (-1 if ad == 'musclemap' else 1) * sag.x * ARA / 2
    pts = []
    for ad, dd in nesneler.items():
        for v, (o, e) in dd.items():
            if o.hide_render or (kutu_etiket and v not in kutu_etiket):
                continue
            pts += [o.matrix_world @ Vector(c) for c in o.bound_box]
    lo = Vector([min(p[i] for p in pts) for i in range(3)])
    hi = Vector([max(p[i] for p in pts) for i in range(3)])
    m = (lo + hi) / 2
    cam.rotation_euler = q.to_euler()
    cam.location = m - d * 3000
    # Görüntü düzlemindeki kapsam
    ust = q @ Vector((0, 1, 0))
    kose = [Vector((x, y, z)) for x in (lo.x, hi.x) for y in (lo.y, hi.y) for z in (lo.z, hi.z)]
    gx = max(abs((k - m).dot(sag)) for k in kose) * 2
    gy = max(abs((k - m).dot(ust)) for k in kose) * 2
    s.render.resolution_x, s.render.resolution_y = en, boy
    # Blender'da ortho_scale uzun kenara uygulanır
    cam.data.ortho_scale = (max(gx, gy * en / boy) if en >= boy else max(gy, gx * boy / en)) * 1.06
    isik.rotation_euler = (q @ Vector((0.3, 0.4, 1))).to_track_quat('Z', 'Y').to_euler()
    dolgu.rotation_euler = (q @ Vector((-0.5, -0.2, 0.6))).to_track_quat('Z', 'Y').to_euler()
    s.render.filepath = str(cikti / dosya)
    bpy.ops.render.render(write_still=True)
    print('yazıldı', dosya, flush=True)


YAN_YANA = [True]
ortak = {v for v in nesneler[IKINCI] if v in nesneler['musclemap'] and not nesneler['musclemap'][v][1]['kemik']}
etiket_ad = {v: e['ad'] for d in nesneler.values() for v, (_, e) in d.items()}
kas = lambda ad, v, e: not e['kemik']
yalniz_ortak = lambda ad, v, e: v in ortak
ONDEN, ARKADAN, SOLDAN = (0, 1, 0), (0, -1, 0), (-1, 0, 0)   # kameradan bakış: önden = +Y yönüne

ciz('01_ortak_arkadan.png', yalniz_ortak, ARKADAN)
ciz('02_ortak_onden.png', yalniz_ortak, ONDEN)
ust_govde = {v for v in ortak if any(k in etiket_ad[v] for k in
             ('trapezius', 'deltoid', 'spinatus', 'subscapularis', 'rhomboid', 'levator', 'splenius', 'semispinalis capitis',
              'sternocleidomastoid'))}
ciz('03_boyun_omuz_arkadan.png', lambda ad, v, e: v in ust_govde, ARKADAN)
ciz('04_boyun_omuz_onden.png', lambda ad, v, e: v in ust_govde, ONDEN)
bel = {v for v in ortak if 'erector' in etiket_ad[v] or 'multifidus' in etiket_ad[v]}
if bel:
    ciz('05_sirt_erector_arkadan.png', lambda ad, v, e: v in bel, ARKADAN)
# Yandan: iki kaynak yan yana X'te kaydırıldığı için yandan bakışta üst üste biner; sırayla tek kaynak çizilir.
YAN_YANA[0] = False
for ad in ('musclemap', IKINCI):
    for o, e in nesneler[ad].values():
        o.location.x = 0
ciz('06_ortak_soldan_musclemap.png', lambda a, v, e: a == 'musclemap' and v in ortak, SOLDAN)
ciz('07_ortak_soldan_%s.png' % IKINCI, lambda a, v, e: a == IKINCI and v in ortak, SOLDAN)
# MuscleMap'in tamamı (kemikler dahil), tek başına
ciz('08_musclemap_tum_onden.png', lambda a, v, e: a == 'musclemap', ONDEN, en=1100, boy=1800)
ciz('09_musclemap_tum_arkadan.png', lambda a, v, e: a == 'musclemap', ARKADAN, en=1100, boy=1800)
print('bitti', flush=True)
