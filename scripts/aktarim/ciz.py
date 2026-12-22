"""Aktarım karşılaştırması (Blender, ekransız): her beden ayrı, aynı yönlerden; kaslar FMA'ya göre renkli, kemik kemik renginde.
  blender --python ciz.py -- <çıktı_klasörü> <ad>=<kas.bin>[+<kas2.bin>],<kemik.bin> ...
İsteğe bağlı üçüncü öğe <deri.bin>:<anahtar> opak deri ekler. Kas dosyasından yalnız sistem 'muscular' (ya da anahtarı MALE:/NLM:/VHF/CT: önekli kas) alınır; kemik dosyasından 'skeletal'.
Çıktı: <ad>-<onden|arkadan|yandan>.png"""
import bpy, colorsys, re, struct, sys
import numpy as np
from mathutils import Vector

C, *T = sys.argv[sys.argv.index('--') + 1:]
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)


def oku(yol):
    b = open(yol, 'rb').read()
    assert b[:4] == b'RAFP'
    n = struct.unpack_from('<I', b, 8)[0]
    o = 12
    for _ in range(n):
        s = []
        for _ in range(2):
            L = struct.unpack_from('<I', b, o)[0]; o += 4
            s.append(b[o:o + L].decode()); o += L
        nv = struct.unpack_from('<I', b, o)[0]; o += 4
        p = np.frombuffer(b, '<f4', nv * 3, o).reshape(-1, 3); o += nv * 12
        ni = struct.unpack_from('<I', b, o)[0]; o += 4
        i = np.frombuffer(b, '<u4', ni, o); o += ni * 4
        yield s[0], s[1], p, i


def mat(c):
    m = bpy.data.materials.new('m'); m.use_nodes = True
    b = m.node_tree.nodes['Principled BSDF']; b.inputs['Base Color'].default_value = (*c, 1); b.inputs['Roughness'].default_value = .6
    return m


kemik = mat((.8, .76, .65))
DERI = mat((.86, .7, .6))
RENK = {}


def renk(key):
    f = re.search(r'(\d+)', key)
    h = (int(f.group(1)) * .381966) % 1 if f else (hash(key) % 1000) / 1000
    if key not in RENK:
        RENK[key] = mat(colorsys.hsv_to_rgb(h * .12 + .97 if h * .12 + .97 < 1 else h * .12 - .03, .55 + .2 * h, .5 + .2 * ((h * 7) % 1)))
    return RENK[key]


def nesne(ad, p, i, m):
    me = bpy.data.meshes.new(ad)
    q = np.stack([p[:, 0], -p[:, 2], p[:, 1]], 1)  # glTF Y yukarı -> Blender Z yukarı
    me.vertices.add(len(q)); me.vertices.foreach_set('co', q.ravel())
    t = i.reshape(-1, 3)
    me.loops.add(len(i)); me.loops.foreach_set('vertex_index', i.astype(np.int32))
    me.polygons.add(len(t)); me.polygons.foreach_set('loop_start', np.arange(0, len(i), 3, dtype=np.int32))
    me.polygons.foreach_set('loop_total', np.full(len(t), 3, np.int32))
    me.update(); me.validate()
    for pl in me.polygons:
        pl.use_smooth = True
    me.materials.append(m)
    o = bpy.data.objects.new(ad, me); bpy.context.collection.objects.link(o)
    return o


KAS = re.compile(r'^(MALE:|NLM:|VHF|CT:)')
B = {}
for t in T:
    ad, dosyalar = t.split('=', 1)
    kas_d, kem_d, *deri_d = dosyalar.split(',')
    O = []
    for d in kas_d.split('+'):
        for k, s, p, i in oku(d):
            if s == 'muscular' or (s == '' and KAS.match(k)):
                O.append(nesne(k, p, i, renk(k)))
    for k, s, p, i in oku(kem_d):
        if s == 'skeletal':
            O.append(nesne(k, p, i, kemik))
    for dd in deri_d:  # <dosya>:<anahtar>, opak deri (kasın deriden taşması görünsün)
        f, key = dd.split(':', 1)
        for k, s_, p, i in oku(f):
            if k == key:
                O.append(nesne(k, p, i, DERI))
    B[ad] = O
    print(ad, len(O), 'nesne', flush=True)

s = bpy.context.scene; s.render.engine = 'CYCLES'; s.cycles.samples = 8; s.render.threads_mode = 'FIXED'; s.render.threads = 4
s.world = bpy.data.worlds.new('w'); s.world.use_nodes = True; s.world.node_tree.nodes['Background'].inputs[0].default_value = (.5, .5, .55, 1)
L = bpy.data.objects.new('l', bpy.data.lights.new('l', 'SUN')); L.data.energy = 3; bpy.context.collection.objects.link(L)
cam = bpy.data.objects.new('c', bpy.data.cameras.new('c')); bpy.context.collection.objects.link(cam); s.camera = cam; cam.data.type = 'ORTHO'
import os
OL = float(os.environ.get('CIZ_OLCEK', '1'))
s.render.resolution_x, s.render.resolution_y = int(600 * OL), int(1300 * OL)
YON = {'onden': (0, -1, 0), 'arkadan': (0, 1, 0), 'yandan': (1, 0, 0)}
for ad, O in B.items():
    for b, Q in B.items():
        for o in Q:
            o.hide_render = b != ad
    P = [o.matrix_world @ Vector(c) for o in O for c in o.bound_box]
    a = Vector([min(v[i] for v in P) for i in range(3)]); z = Vector([max(v[i] for v in P) for i in range(3)]); m = (a + z) / 2
    for y, d in YON.items():
        d = Vector(d)
        q = d.to_track_quat('Z', 'Y')
        cam.location = m + d * 3; cam.rotation_euler = q.to_euler(); cam.data.ortho_scale = (z.z - a.z) * 1.05
        L.rotation_euler = (d + Vector((.3, 0, .5))).to_track_quat('Z', 'Y').to_euler()
        s.render.filepath = f'{C}/{ad}-{y}.png'; bpy.ops.render.render(write_still=True)
        print('çizildi', ad, y, flush=True)
