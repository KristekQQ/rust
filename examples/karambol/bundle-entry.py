"""Publish a matched WebXR, JS and WASM set across CDN caches."""
import hashlib
import sys
from pathlib import Path

root = Path(__file__).resolve().parent
output = Path(sys.argv[1])

def emit(stem, data, ext="js"):
    name = f'{stem}-{hashlib.sha256(data).hexdigest()[:12]}.{ext}'
    (output / name).write_bytes(data)
    return name

def module(name, changes):
    text = (output / name).read_text()
    for previous, replacement in changes.items():
        assert text.count(previous) == 1, previous
        text = text.replace(previous, replacement)
    return text.encode()

wasm = emit('club', (output / 'karambol_web_bg.wasm').read_bytes(), 'wasm')
bind = emit('club', module('karambol_web.js', {"'karambol_web_bg.wasm'": f"'{wasm}'"}))
scene = emit('scene', module('scene.js', {"'./karambol_web.js'": f"'./{bind}'"}))
xr = emit('xr', (output / 'xr.js').read_bytes())
script = emit('main', module('main.js', {"'./xr.js'": f"'./{xr}'", "'./scene.js'": f"'./{scene}'"}))
html = (root / 'index.html').read_text()
assert html.count('src="./main.js"') == 1
(output / 'index.html').write_text(html.replace('src="./main.js"', f'src="./{script}"'))
print(wasm, bind, scene, xr, script)
