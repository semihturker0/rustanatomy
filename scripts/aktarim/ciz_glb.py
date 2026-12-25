"""Önce/sonra çizimi (Blender, ekransız), .glb'den:
  blender --python ciz_glb.py -- <çıktı.png> <assets> <erkek|kadin> <sistemler,virgüllü> <onden|arkadan|yandan> <x0,y0,z0,x1,y1,z1|tam> [kesit]
Kutu glTF metre (Y yukarı). kesit = kutunun kamera tarafını atar (yakın kırpma), içi görünür."""
import bpy, sys, json, struct, colorsys
import numpy as np
from mathutils import Vector
out, assets, beden, sis, yon, kutu, *ek = sys.argv[sys.argv.index('--') + 1:]
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)
RENK = dict(skeletal=(.82, .77, .62), muscular=(.55, .13, .1), nervous=(.85, .75, .2), cardiovascular=(.75, .05, .08), respiratory=(.85, .5, .5), digestive=(.75, .45, .25),
            urinary=(.5, .25, .5), reproductive=(.9, .5, .65), sensory=(.3, .55, .85), endocrine=(.3, .65, .35), integumentary=(.85, .68, .56), other=(.45, .35, .7))
B = None if kutu == 'tam' else np.array(list(map(float, kutu.split(',')))).reshape(2, 3)
lo, hi = [], []
for s in sis.split(','):
    b = open(f"{assets}/models/{'female/' if beden == 'kadin' else ''}{s}.glb", 'rb').read()
    n = struct.unpack('<I', b[12:16])[0]; j = json.loads(b[20:20 + n]); v = b[28 + n:]
    for m_i, m in enumerate(j['meshes']):
        h = (m_i * .381966) % 1
        c = np.array(RENK[s]) * (.75 + .5 * h)
        mt = bpy.data.materials.new('m'); mt.use_nodes = True
        q = mt.node_tree.nodes['Principled BSDF']; q.inputs['Base Color'].default_value = (*np.clip(c, 0, 1), 1); q.inputs['Roughness'].default_value = .55
        for pr in m['primitives']:
            def al(i, t, k):
                a = j['accessors'][i]; w = j['bufferViews'][a['bufferView']]
                return np.frombuffer(v, t, a['count'] * k, w.get('byteOffset', 0) + a.get('byteOffset', 0))
            p = al(pr['attributes']['POSITION'], '<f4', 3).reshape(-1, 3)
            if B is not None and ((p.max(0) < B[0]) | (p.min(0) > B[1])).any():
                continue
            i = al(pr['indices'], {5121: 'u1', 5123: '<u2', 5125: '<u4'}[j['accessors'][pr['indices']]['componentType']], 1).astype(np.int32)
            me = bpy.data.meshes.new('x'); r = np.stack([p[:, 0], -p[:, 2], p[:, 1]], 1)
            me.vertices.add(len(r)); me.vertices.foreach_set('co', r.ravel()); me.loops.add(len(i)); me.loops.foreach_set('vertex_index', i)
            T = len(i) // 3; me.polygons.add(T); me.polygons.foreach_set('loop_start', np.arange(0, len(i), 3, dtype=np.int32)); me.polygons.foreach_set('loop_total', np.full(T, 3, np.int32))
            me.polygons.foreach_set('use_smooth', np.ones(T, bool)); me.update(); me.materials.append(mt)
            bpy.context.collection.objects.link(bpy.data.objects.new('x', me)); lo.append(p.min(0)); hi.append(p.max(0))
if B is None:
    B = np.array([np.min(lo, 0), np.max(hi, 0)])
s = bpy.context.scene; s.render.engine = 'CYCLES'; s.cycles.samples = 10; s.render.threads_mode = 'FIXED'; s.render.threads = 3
s.world = bpy.data.worlds.new('w'); s.world.use_nodes = True; s.world.node_tree.nodes['Background'].inputs[0].default_value = (.5, .5, .55, 1)
L = bpy.data.objects.new('l', bpy.data.lights.new('l', 'SUN')); L.data.energy = 3; bpy.context.collection.objects.link(L)
cam = bpy.data.objects.new('c', bpy.data.cameras.new('c')); bpy.context.collection.objects.link(cam); s.camera = cam; cam.data.type = 'ORTHO'
a = Vector((B[0][0], -B[1][2], B[0][1])); z = Vector((B[1][0], -B[0][2], B[1][1])); m = (a + z) / 2
d = Vector({'onden': (0, -1, 0), 'arkadan': (0, 1, 0), 'yandan': (1, 0, 0)}[yon]); g = (z.x - a.x) if yon != 'yandan' else (z.y - a.y); y = z.z - a.z
s.render.resolution_y = 1000; s.render.resolution_x = int(1000 * g / y)
cam.location = m + d * 3; cam.rotation_euler = d.to_track_quat('Z', 'Y').to_euler(); cam.data.ortho_scale = max(g, y)
if ek:
    cam.data.clip_start = 3.0
L.rotation_euler = (d + Vector((.3, 0, .5))).to_track_quat('Z', 'Y').to_euler()
s.render.filepath = out; bpy.ops.render.render(write_still=True)
