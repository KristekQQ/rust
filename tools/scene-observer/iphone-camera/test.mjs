import assert from 'node:assert/strict';
import {execFileSync, spawn} from 'node:child_process';
import {once} from 'node:events';
import {mkdtemp, readFile, rm} from 'node:fs/promises';
import {request} from 'node:https';
import {createServer} from 'node:net';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import test from 'node:test';
import {fileURLToPath} from 'node:url';
import sharp from 'sharp';

async function reservePort() {
  const listener = createServer();
  listener.listen(0, '127.0.0.1');
  await once(listener, 'listening');
  return listener;
}

test('standalone HTTPS uploader serves the MediaPipe assets and both feed formats', {timeout: 20000}, async t => {
  const temp = await mkdtemp(join(tmpdir(), 'scene-observer-iphone-'));
  t.after(() => rm(temp, {recursive: true, force: true}));
  const key = join(temp, 'tls.key');
  const cert = join(temp, 'tls.pem');
  execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1',
    '-subj', '/CN=localhost', '-keyout', key, '-out', cert], {stdio: 'pipe'});
  const ca = await readFile(cert);

  const reserved = await Promise.all([reservePort(), reservePort()]);
  const [capturePort, feedPort] = reserved.map(listener => listener.address().port);
  await Promise.all(reserved.map(listener => new Promise(resolve => listener.close(resolve))));
  const capture = `https://localhost:${capturePort}`;
  const feed = `http://127.0.0.1:${feedPort}`;

  const child = spawn(process.execPath, [fileURLToPath(new URL('server.mjs', import.meta.url)),
    '--origin', capture, '--bind', '127.0.0.1', '--tls-key', key, '--tls-cert', cert, '--feed-port', String(feedPort)]);
  const exited = once(child, 'exit');
  t.after(async () => {
    child.kill();
    await exited;
  });
  let stdout = '', stderr = '';
  child.stderr.setEncoding('utf8').on('data', chunk => {stderr += chunk;});
  const pin = await Promise.race([
    new Promise(resolve => {
      child.stdout.setEncoding('utf8').on('data', chunk => {
        stdout += chunk;
        const match = /\nPIN (\d{6})\n/.exec(stdout);
        if(match) resolve(match[1]);
      });
    }),
    exited.then(([code]) => {throw new Error(`Camera server exited (${code}): ${stderr.trim()}`);}),
  ]);
  assert.match(stdout, /\nFeed http:\/\/127\.0\.0\.1:/);

  function publish(path, {body, method, headers} = {}) {
    return new Promise((resolve, reject) => {
      const req = request(new URL(path, capture), {ca, family: 4, method, headers}, res => {
        const chunks = [];
        res.on('data', chunk => chunks.push(chunk));
        res.on('end', () => resolve({status: res.statusCode, headers: res.headers, bytes: Buffer.concat(chunks)}));
        res.on('error', reject);
      });
      req.on('error', reject);
      req.end(body);
    });
  }

  const paired = await publish('/pair', {method: 'POST', body: `code=${pin}`,
    headers: {Origin: capture, 'Content-Type': 'application/x-www-form-urlencoded'}});
  assert.equal(paired.status, 303);
  const Cookie = paired.headers['set-cookie'][0].split(';')[0];
  const wasm = await publish('/package/selfie_segmentation_solution_wasm_bin.wasm', {headers: {Cookie}});
  assert.equal(wasm.status, 200);
  assert.equal(wasm.headers['content-type'], 'application/wasm');
  assert.equal(wasm.bytes.readUInt32BE(), 0x0061736d);
  const model = await publish('/package/selfie_segmentation.tflite', {headers: {Cookie}});
  assert.equal(model.status, 200);
  assert.equal(model.bytes.toString('ascii', 4, 8), 'TFL3');

  const rgb = await sharp({create: {width: 8, height: 6, channels: 3, background: 'tomato'}}).jpeg().toBuffer();
  const mask = await sharp({create: {width: 4, height: 3, channels: 4, background: {r: 255, g: 255, b: 255, alpha: 0.4}}}).png().toBuffer();
  const header = Buffer.alloc(32);
  header.writeUInt32BE(rgb.length);
  const started = Date.now() - 150;
  header.writeDoubleBE(started, 24);
  const upload = (id, full = false) => {
    header.writeUInt32BE(id, 16);
    return publish('/api/matte', {method: 'POST', body: Buffer.concat([header, rgb, mask]),
      headers: {Cookie, Origin: capture, 'Content-Type': 'application/octet-stream', 'X-Full-View': full ? '1' : '0'}});
  };

  assert.equal((await upload(1)).status, 204);
  const packed = await fetch(feed + '/packed');
  assert.equal(packed.headers.get('Content-Type'), 'application/x-neon-matte');
  assert.deepEqual(Buffer.from(await packed.arrayBuffer()), Buffer.concat([header.subarray(0, 4), rgb, mask]));
  const frame = await fetch(feed + '/frame');
  assert.equal(frame.headers.get('Content-Type'), 'image/png');
  const {data, info} = await sharp(Buffer.from(await frame.arrayBuffer())).raw().toBuffer({resolveWithObject: true});
  assert.deepEqual([info.width, info.height, info.channels], [8, 6, 4]);
  assert.equal(data[3], 102);

  assert.equal((await fetch(feed + '/raw.jpg')).status, 204);
  const full = await upload(2, true);
  assert.equal(full.status, 204);
  assert.equal(full.headers['x-need-view'], '1');
  assert.deepEqual(Buffer.from(await (await fetch(feed + '/raw.jpg')).arrayBuffer()), rgb);
  assert.equal((await fetch(feed + '/packed')).headers.get('Content-Type'), 'image/png');
});
