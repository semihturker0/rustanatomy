"""Deri sürümlerini yan yana çizer (Blender, ekransız, stüdyo ışığı, nötr duruş).
  blender -b --python ciz_deri.py -- <çıktı.png> <kök assets/models[/female]> <onden|arkadan|yandan|capraz> <bölge: tam|x0,y0,z0,x1,y1,z1> <deri1.glb> [deri2.glb ...]
Kök yalnız doğal dış parçalar (saç/kaş, kulak, dudak, göz) içindir; deri ve deri altı parçaları her sürümün kendi integumentary.glb'sinden. KAS=1: kas+kemik de çizilir (taşma görünür: kas koyu kırmızı, kemik mavi).
Ortam: YUK (piksel, 1300), ORN (örnek, 24)."""
import bpy, json, os, struct, sys  # noqa: E401
import numpy as np
from mathutils import Vector
out, kok, yon, bolge, *deriler = sys.argv[sys.argv.index('--') + 1:]
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)
DIS = {'FMA52781', 'FMA59816', 'FMA58237', 'FMA58236', 'FMA58239', 'FMA58240'}


def oku(p):
    b = open(p, 'rb').read(); n = struct.unpack('<I', b[12:16])[0]; j = json.loads(b[20:20 + n]); v = b[28 + n:]
    for m in j['meshes']:
        for pr in m['primitives']:
            def al(i, t, k):
                a = j['accessors'][i]; w = j['bufferViews'][a['bufferView']]
                return np.frombuffer(v, t, a['count'] * k, w.get('byteOffset', 0) + a.get('byteOffset', 0))
            i = pr['indices']
            yield m['name'], al(pr['attributes']['POSITION'], '<f4', 3).reshape(-1, 3), al(i, {5121: 'u1', 5123: '<u2', 5125: '<u4'}[j['accessors'][i]['componentType']], 1).astype(np.int32)


def mat(c, r=.5, sss=0):
    m = bpy.data.materials.new('m'); m.use_nodes = True; q = m.node_tree.nodes['Principled BSDF']
    q.inputs['Base Color'].default_value = (*c, 1); q.inputs['Roughness'].default_value = r; q.inputs['Specular IOR Level'].default_value = .3
    return m


DERI, KIL, KAS, KEM, YAG = mat((.62, .42, .32), .5), mat((.06, .04, .03), .7), mat((.75, .02, .02)), mat((.02, .15, .9)), mat((.8, .65, .3))
B = None if bolge == 'tam' else np.array(list(map(float, bolge.split(',')))).reshape(2, 3)


def nesne(p, i, m, kay):
    if B is not None:
        t = i.reshape(-1, 3); a = p[t]; k = ((a.max(1) > B[0]) & (a.min(1) < B[1])).all(1); i = t[k].ravel()
        if not len(i):
            return
    r = np.stack([p[:, 0], -p[:, 2], p[:, 1]], 1) + kay; me = bpy.data.meshes.new('x')
    me.vertices.add(len(r)); me.vertices.foreach_set('co', r.astype(np.float32).ravel()); me.loops.add(len(i)); me.loops.foreach_set('vertex_index', i)
    T = len(i) // 3; me.polygons.add(T); me.polygons.foreach_set('loop_start', np.arange(0, len(i), 3, dtype=np.int32)); me.polygons.foreach_set('loop_total', np.full(T, 3, np.int32))
    me.polygons.foreach_set('use_smooth', np.ones(T, bool)); me.update(); me.materials.append(m); bpy.context.collection.objects.link(bpy.data.objects.new('x', me))


d = Vector({'onden': (0, -1, 0), 'arkadan': (0, 1, 0), 'yandan': (1, 0, 0), 'capraz': (.7, -.7, 0)}[yon]).normalized(); sag = Vector((0, 0, 1)).cross(d)
ref = [p for k, p, _ in oku(deriler[0]) if len(p) > 90000][0]
if B is None:
    B0 = np.array([ref.min(0), ref.max(0)])
else:
    B0 = B
kose = [Vector((x, -z, y)) for x in B0[:, 0] for y in B0[:, 1] for z in B0[:, 2]]
g = max(abs((a - b).dot(sag)) for a in kose for b in kose) * 1.06; y = (B0[1][1] - B0[0][1]) * 1.04
ek = list(oku(kok + '/sensory.glb')) + list(oku(kok + '/other.glb')) if 'female' not in kok else [x for x in oku(kok + '/sensory.glb') if any(s in x[0] for s in ('sclera', 'cornea', 'iris', 'pupil'))]
ek = [x for x in ek if x[0] in DIS or 'HRA' in x[0]]
ic = [(p, i, m) for s, m in (('muscular', KAS), ('skeletal', KEM)) for _, p, i in oku(f'{kok}/{s}.glb')] if os.environ.get('KAS') else []
for n, f in enumerate(deriler):
    kay = np.array(sag * (g * n))
    for k, p, i in oku(f):
        nesne(p, i, KIL if k in ('FMA54237', 'FMA54241', 'FMA54319') else YAG if 'adipose' in k else DERI, kay)
    for k, p, i in ek:
        nesne(p, i, mat((.55, .33, .27), .5) if k.startswith('FMA5') and k in ('FMA52781', 'FMA59816') else mat((.8, .8, .8), .3), kay)
    for p, i, m in ic:
        nesne(p, i, m, kay)
s = bpy.context.scene; s.render.engine = 'CYCLES'; s.cycles.samples = int(os.environ.get('ORN', 24)); s.cycles.use_denoising = False; s.render.threads_mode = 'FIXED'; s.render.threads = 6
s.view_settings.view_transform = 'Standard'
s.world = bpy.data.worlds.new('w'); s.world.use_nodes = True; s.world.node_tree.nodes['Background'].inputs[0].default_value = (.17, .18, .2, 1)


def gunes(v, e, a):
    l = bpy.data.objects.new('l', bpy.data.lights.new('l', 'SUN')); l.data.energy = e; l.data.angle = a; l.rotation_euler = v.to_track_quat('Z', 'Y').to_euler(); bpy.context.collection.objects.link(l)


up = Vector((0, 0, 1)); gunes(d * .55 - sag * .8 + up * .75, 3.2, .12); gunes(d * .6 + sag * 1.0 + up * .1, .5, .5); gunes(-d * .5 + sag * .9 + up * .6, 1.6, .2)
cam = bpy.data.objects.new('c', bpy.data.cameras.new('c')); bpy.context.collection.objects.link(cam); s.camera = cam; cam.data.type = 'ORTHO'; cam.data.clip_end = 100
m = B0.mean(0); w = g * len(deriler)
cam.location = Vector((m[0], -m[2], m[1])) + sag * (g * (len(deriler) - 1) / 2) + d * 20; cam.rotation_euler = d.to_track_quat('Z', 'Y').to_euler(); cam.data.ortho_scale = max(w, y)
H = int(os.environ.get('YUK', 1300)); s.render.resolution_y = H; s.render.resolution_x = int(H * w / y); s.render.filepath = out; bpy.ops.render.render(write_still=True)
