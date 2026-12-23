import assert from 'node:assert/strict';
import {once} from 'node:events';
import {createServer} from 'node:http';
import test from 'node:test';
import {createCameraHandlers} from '../tools/scene-observer/iphone-camera/server.mjs';

async function open(t, handler) {
  const server = createServer(handler);
  server.listen(0, '127.0.0.1');
  t.after(() => new Promise(resolve => {
    server.close(resolve);
    server.closeAllConnections();
  }));
  await once(server, 'listening');
  return `http://127.0.0.1:${server.address().port}`;
}

test('iPhone pairing gates upload and the loopback feed keeps the latest packet', async t => {
  // Exercise the HTTP handlers without TLS fixtures or optional npm dependencies.
  let handlers;
  const camera = await open(t, (req, res) => handlers.publishing(req, res));
  const origin = camera.replace('http:', 'https:');
  const sharp = () => ({metadata: async () => ({width: 8, height: 6})});
  handlers = createCameraHandlers({origin, sharp});
  const {loopback, pin} = handlers;
  const feed = await open(t, loopback);
  const publish = (path, options = {}) => fetch(camera + path, {...options, redirect: 'manual'});
  const imageHeaders = {Origin: origin, 'Content-Type': 'application/octet-stream'};
  const pair = (code, requestOrigin = origin) => publish('/pair?start=1', {
    method: 'POST',
    headers: {Origin: requestOrigin, 'Content-Type': 'application/x-www-form-urlencoded'},
    body: new URLSearchParams({code}),
  });
  assert.match(await (await publish('/capture')).text(), /Šestimístný kód/);
  assert.equal((await publish('/api/clock')).status, 401);
  assert.equal((await pair(pin, 'https://other.test')).status, 403);
  assert.equal((await pair(pin === '000000' ? '000001' : '000000')).status, 401);
  const paired = await pair(pin);
  assert.equal(paired.status, 303);
  assert.equal(paired.headers.get('Location'), '/capture#start');
  const cookie = paired.headers.get('Set-Cookie');
  assert.match(cookie, /Secure; HttpOnly; SameSite=Strict/);
  const Cookie = cookie.split(';')[0];
  const authenticated = {headers: {Cookie}};
  assert.match(await (await publish('/capture', authenticated)).text(), /room-matte\.js/);
  assert.match(await (await publish('/api/clock', authenticated)).text(), /^\d{13}$/);
  assert.equal((await publish('/raw.jpg', authenticated)).status, 404);
  assert.equal((await fetch(feed + '/status', {headers: {Origin: 'https://other.test'}})).status, 403);

  const rgb = Buffer.from([255, 216, 255, 217]);
  const mask = Buffer.alloc(32);
  mask.writeBigUInt64BE(0x89504e470d0a1a0an);
  mask.writeUInt32BE(4, 16);
  mask.writeUInt32BE(3, 20);
  const header = Buffer.alloc(32);
  header.writeUInt32BE(rgb.length);
  const capturedAt = Date.now() - 70;
  header.writeUInt32BE(50, 4);
  header.writeDoubleBE(capturedAt, 8);
  header.writeUInt32BE(2, 16);
  header.writeUInt16BE(8, 20);
  header.writeUInt16BE(17, 22);
  header.writeDoubleBE(Date.now() - 200, 24);
  const upload = () => publish('/api/matte', {
    method: 'POST',
    headers: {...imageHeaders, Cookie},
    body: Buffer.concat([header, rgb, mask]),
  });

  assert.equal((await fetch(feed + '/packed')).status, 204);
  assert.equal((await upload()).status, 204);
  header.writeUInt32BE(1, 16);
  assert.equal((await upload()).status, 202);
  const status = await (await fetch(feed + '/status')).json();
  assert.equal(status.sequence, 1);
  assert.equal(status.capturedAt, capturedAt);
  assert.equal(status.timing.clockBoundMs, 8);
  assert.deepEqual([status.width, status.height], [8, 6]);
  const response = await fetch(feed + '/packed');
  assert.equal(response.headers.get('Content-Type'), 'application/x-neon-matte');
  assert.equal(response.headers.get('X-Capture-Time-Ms'), String(capturedAt));
  assert.equal(response.headers.get('X-Frame-Sequence'), '1');
  assert.equal(response.headers.get('X-Clock-Bound-Ms'), '8');
  assert.equal(response.headers.get('X-Camera-Id'), 'iphone-rear-1x');
  assert.deepEqual(Buffer.from(await response.arrayBuffer()), Buffer.concat([header.subarray(0, 4), rgb, mask]));
  assert.equal((await fetch(feed + '/packed?after=1')).status, 204);
  assert.equal((await fetch(feed + '/raw.jpg')).status, 204);
  header.writeUInt32BE(3, 16);
  assert.equal((await upload()).headers.get('X-Need-View'), '1');
  assert.equal((await publish('/api/stop', {method: 'POST', headers: {Origin: origin, Cookie}})).status, 204);
  assert.equal((await fetch(feed + '/packed')).status, 204);
  assert.equal((await pair(pin)).status, 303);
  assert.equal((await publish('/api/clock', authenticated)).status, 401);
});
