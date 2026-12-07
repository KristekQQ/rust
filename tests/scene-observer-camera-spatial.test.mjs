import assert from 'node:assert/strict';
import test from 'node:test';
import { fitCameraCapture } from '../tools/scene-observer/calibration-fit.mjs';
import { fitSpatialCamera } from '../tools/scene-observer/calibration-spatial.mjs';

const width = 1280, height = 720;
const dot = (a, b) => a.reduce((sum, value, i) => sum + value * b[i], 0);
const sub = (a, b) => a.map((value, i) => value - b[i]);
const unit = a => a.map(value => value / Math.hypot(...a));
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];

function fixture(noise = []) {
  const eye = [3.4, 2.45, 7.3];
  const forward = unit(sub([0, 0.6, -0.5], eye));
  const right = unit(cross(forward, [0.07, 1, 0]));
  const up = unit(cross(right, forward));
  const fov = 69;
  const fy = width / (2 * Math.tan(fov * Math.PI / 360));
  const world = [
    [-2, 0.2, 1.6], [1.9, 0.2, 1.6], [1.9, 0.2, -2.4], [-2, 0.2, -2.4],
    [-2, 1.8, 1.6], [1.9, 2.2, -2.4], [-2, 1.5, -2.4],
  ];
  const project = (point, [du, dv] = [0, 0], camera = { eye, forward, up, fy }) => {
    const v = sub(point, camera.eye);
    const depth = dot(v, camera.forward);
    const cameraRight = cross(camera.forward, camera.up);
    return [width / 2 + camera.fy * dot(v, cameraRight) / depth + du, height / 2 - camera.fy * dot(v, camera.up) / depth + dv];
  };
  const observations = world.map((point, i) => ({ world: point, pixel: project(point, noise[i]) }));
  const base = fitCameraCapture({
    width, height, horizontalFov: 75,
    capture: { points: world.slice(0, 4) }, pixels: observations.slice(0, 4).map(point => point.pixel),
  });
  return { eye, forward, up, fov, fy, base, points: observations.slice(0, -1), validation: observations.at(-1), project };
}

function closeVector(actual, expected, tolerance) {
  assert.ok(Math.hypot(...sub(actual, expected)) < tolerance, `${actual} should be within ${tolerance} of ${expected}`);
}

test('refines pose and focal length from distinct elevated targets and checks a held-out target', () => {
  const data = fixture();
  const fit = fitSpatialCamera(data);
  closeVector(fit.eye, data.eye, 1e-5);
  closeVector(fit.forward, data.forward, 1e-6);
  closeVector(fit.up, data.up, 1e-6);
  assert.ok(Math.abs(fit.fov - data.fov) < 1e-5);
  assert.ok(Math.abs(fit.fy - data.fy) < 1e-3);
  assert.ok(fit.rmsPx < 1e-5);
  assert.ok(fit.maxErrorPx < 1e-5);
  assert.ok(fit.spatial.fitRmsPx < 1e-5);
  assert.ok(fit.spatial.baseValidationPx > 1);
  assert.ok(fit.spatial.validationPx < 1e-5);
  assert.equal(fit.checkErrorPx, fit.spatial.validationPx);
  assert.equal(fit.fovRange, null);
});

test('tolerates click noise and keeps the held-out observation out of the fit', () => {
  const data = fixture([[0.7, -0.9], [-0.5, 0.4], [-0.4, 0.8], [0.8, -0.7], [-0.6, 0.6], [0.4, -0.8]]);
  const fit = fitSpatialCamera(data);
  const [u, v] = data.validation.pixel;
  const shifted = fitSpatialCamera({ ...data, validation: { ...data.validation, pixel: [u + 1, v] } });
  assert.deepEqual(shifted.eye, fit.eye);
  assert.deepEqual(shifted.forward, fit.forward);
  assert.equal(shifted.fy, fit.fy);
  assert.notEqual(shifted.spatial.validationPx, fit.spatial.validationPx);
  closeVector(fit.eye, data.eye, 0.1);
  assert.ok(Math.abs(fit.fov - data.fov) < 1);
  assert.ok(fit.rmsPx < 2);
  assert.ok(fit.spatial.validationPx < fit.spatial.baseValidationPx);
});

test('can lock the focal length while refining the pose', () => {
  const data = fixture();
  const base = { ...data.base, fy: data.fy, eye: data.eye.map(value => value + 0.03) };
  const fit = fitSpatialCamera({ ...data, base, refineFocal: false });
  assert.equal(fit.fy, base.fy);
  closeVector(fit.eye, data.eye, 1e-6);
  closeVector(fit.forward, data.forward, 1e-6);
  closeVector(fit.up, data.up, 1e-6);
});

test('rejects missing, invalid and non-independent observations', () => {
  const data = fixture();
  assert.throws(() => fitSpatialCamera({ ...data, points: data.points.slice(0, 5) }), /dva zvednuté body/);
  assert.throws(() => fitSpatialCamera({ ...data, validation: data.points[4] }), /Kontrolní bod se překrývá/);
  assert.throws(() => fitSpatialCamera({ ...data, validation: { ...data.validation, pixel: [NaN, 0] } }), /nemá platné souřadnice/);
  assert.throws(() => fitSpatialCamera({ ...data, validation: { ...data.validation, pixel: [width + 1, 0] } }), /mimo snímek/);
  const samePillar = [-2, 2.2, 1.6];
  assert.throws(() => fitSpatialCamera({ ...data, points: [...data.points.slice(0, 5), { world: samePillar, pixel: data.project(samePillar) }] }), /různých sloupcích/);
});

test('rejects a bad held-out click and a fit that worsens floor alignment', () => {
  const data = fixture();
  const [u, v] = data.validation.pixel;
  assert.throws(() => fitSpatialCamera({ ...data, validation: { ...data.validation, pixel: [u + 40, v] } }), /Nezávislý kontrolní bod nesedí/);
  const points = data.points.map((point, i) => i >= 4 ? { ...point, pixel: [point.pixel[0] + 45, point.pixel[1]] } : point);
  assert.throws(() => fitSpatialCamera({ ...data, points }), /zhoršilo shodu podlahových rohů/);
});

test('rejects a held-out regression even when its error stays below the absolute limit', () => {
  const data = fixture();
  const pixel = data.project(data.validation.world, [0, 0], data.base);
  assert.throws(() => fitSpatialCamera({ ...data, validation: { ...data.validation, pixel } }),
    /Nezávislý kontrolní bod nesedí \(0\.0 → 6\.2 px\)/);
});
