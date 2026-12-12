import base64
import json
import pathlib
import struct
import sys
import zipfile


BIRDS = ('blue', 'duck', 'cock', 'green', 'pistachio', 'flight')
GOLD_BIRDS = ('gold-cock', 'gold-green')
BONUS_ICONS = ('ammo-infinity', 'reload-arrow')
BIRD_FRAMES = 16
FEATHER_ASSETS = (
    pathlib.Path(__file__).resolve().parents[1] / 'neon/assets/examples/neon-arena/assets'
)
FEATHER_ATLAS = 'slot-bird-feathers.png'
FEATHER_COLUMNS = 8
FEATHER_ROWS = 5


def append_feather_scenes(model, buffers, flight_root, species):
    original = json.loads((FEATHER_ASSETS / f'slot-bird-feathers-{species}.gltf').read_text())
    material, = original['materials']
    texture, = original['textures']
    sampler, = original['samplers']
    image, = original['images']
    if image['uri'] != FEATHER_ATLAS:
        raise ValueError(f'{species}: unexpected feather atlas URI')

    material_index = len(model['materials'])
    material['pbrMetallicRoughness']['baseColorTexture']['index'] = len(model['textures'])
    texture['sampler'] = len(model['samplers'])
    texture['source'] = len(model['images'])
    model['materials'].append(material)
    model['textures'].append(texture)
    model['samplers'].append(sampler)
    model['images'].append(image)

    quad, = model['meshes'][model['nodes'][flight_root]['mesh']]['primitives']
    uv_buffer = bytearray(buffers[0])
    for frame in range(FEATHER_COLUMNS * FEATHER_ROWS):
        row, column = divmod(frame, FEATHER_COLUMNS)
        left, right = column / FEATHER_COLUMNS, (column + 1) / FEATHER_COLUMNS
        top, bottom = row / FEATHER_ROWS, (row + 1) / FEATHER_ROWS
        # Match the original glTF quad: lower left, lower right, upper right, upper left.
        uv = struct.pack('<8f', left, bottom, right, bottom, right, top, left, top)
        accessor = len(model['accessors'])
        model['accessors'].append({
            'bufferView': len(model['bufferViews']), 'componentType': 5126,
            'count': 4, 'type': 'VEC2',
        })
        model['bufferViews'].append({
            'buffer': 0, 'byteOffset': len(uv_buffer), 'byteLength': len(uv),
        })
        uv_buffer.extend(uv)
        primitive = {
            **quad,
            'attributes': {**quad['attributes'], 'TEXCOORD_0': accessor},
            'material': material_index,
        }
        model['scenes'].append({'nodes': [len(model['nodes'])]})
        model['nodes'].append({'mesh': len(model['meshes'])})
        model['meshes'].append({'primitives': [primitive]})

    buffer = model['buffers'][0]
    uri_prefix = buffer['uri'].split(',', 1)[0]
    buffer['uri'] = uri_prefix + ',' + base64.b64encode(uv_buffer).decode('ascii')
    buffer['byteLength'] = len(uv_buffer)


def native_bird(path):
    model = json.loads(path.read_text())
    clip, = model.pop('animations')
    buffers = [base64.b64decode(buf['uri'].split(',', 1)[1]) for buf in model['buffers']]
    frames = [[] for _ in range(BIRD_FRAMES)]

    def float_keys(index, shape, layout):
        accessor = model['accessors'][index]
        view = model['bufferViews'][accessor['bufferView']]
        if accessor['type'] != shape or accessor['componentType'] != 5126:
            raise ValueError(f'{path}: unexpected bird animation accessor')
        offset = view.get('byteOffset', 0) + accessor.get('byteOffset', 0)
        stride = view.get('byteStride', layout.size)
        return [
            layout.unpack_from(buffers[view['buffer']], offset + key * stride)
            for key in range(accessor['count'])
        ]

    for channel in clip['channels']:
        sampler = clip['samplers'][channel['sampler']]
        target = channel['target']
        times = float_keys(sampler['input'], 'SCALAR', struct.Struct('<f'))
        scales = float_keys(sampler['output'], 'VEC3', struct.Struct('<3f'))
        if (
            target['path'] != 'scale' or sampler['interpolation'] != 'STEP'
            or times != [(i / BIRD_FRAMES,) for i in range(BIRD_FRAMES + 1)]
            or len(scales) != len(times)
            or any(scale not in ((0., 0., 0.), (1., 1., 1.)) for scale in scales)
        ):
            raise ValueError(f'{path}: unexpected bird animation')
        for roots, scale in zip(frames, scales):
            if scale == (1., 1., 1.):
                roots.append(target['node'])

    if any(len(roots) != 1 for roots in frames):
        raise ValueError(f'{path}: each bird frame must contain one visible quad')
    for node in model['nodes']:
        node.pop('scale', None)
    hidden_root = len(model['nodes'])
    model['nodes'].append({'name': 'Hidden'})
    model['scenes'] = [{'nodes': roots} for roots in frames] + [{'nodes': [hidden_root]}]
    model['scene'] = BIRD_FRAMES  # Empty until the game selects a visible pose.
    species = 'vulture' if path.stem == 'flight' else path.stem.removeprefix('gold-')
    append_feather_scenes(model, buffers, frames[0][0], species)
    return json.dumps(model, separators=(',', ':'))


assets,target,loader,archive=map(pathlib.Path,sys.argv[1:])
with zipfile.ZipFile(archive,'a') as apk, zipfile.ZipFile(loader) as aar:
    library='libkristek_bird_hunt.so'
    apk.write(target/'aarch64-linux-android/release'/library,'lib/arm64-v8a/'+library)
    apk.writestr('lib/arm64-v8a/libopenxr_loader.so',aar.read('prefab/modules/openxr_loader/libs/android.arm64-v8a/libopenxr_loader.so'))
    apk.writestr('assets/licenses/openxr-loader.txt',aar.read('META-INF/LICENSE'))
    apk.write(FEATHER_ASSETS / FEATHER_ATLAS, 'assets/slot-birds/' + FEATHER_ATLAS)
    for name in sorted((*BIRDS, *GOLD_BIRDS, *BONUS_ICONS, 'meadow', 'mill-scale-body', 'mill-scale-pan', 'mill-scale-needle', 'mill-scale-flag', 'mill-shutter', 'sails', 'blaster', 'sunset-sky')):
        filename = name + '.gltf'
        path = assets / filename
        entry = 'assets/slot-birds/' + filename
        if name in (*BIRDS, *GOLD_BIRDS):
            apk.writestr(entry, native_bird(path), compress_type=zipfile.ZIP_DEFLATED)
        else:
            apk.write(path, entry, compress_type=zipfile.ZIP_DEFLATED)
