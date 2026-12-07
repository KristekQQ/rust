const MIN_DEPTH = 1e-6;
const MIN_POINT_DISTANCE = 0.01;
const MIN_ELEVATION = 0.05;
const MAX_ITERATIONS = 60;
const GRADIENT_TOLERANCE = 1e-6;

const dot = (a, b) => a.reduce((sum, value, i) => sum + value * b[i], 0);
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const scale = (v, s) => v.map(value => value * s);
const sub = (a, b) => a.map((value, i) => value - b[i]);
const norm = v => Math.hypot(...v);
const vector = (v, n) => Array.isArray(v) && v.length === n && Array.from(v).every(Number.isFinite);
const transpose = m => m[0].map((_, i) => m.map(row => row[i]));
const focalFor = (width, fov) => width / (2 * Math.tan(fov * Math.PI / 360));

function validateObservations(points, validation, width, height) {
  if (!Array.isArray(points) || points.length < 6 || !validation) {
    throw Error('Pro zpřesnění jsou potřeba čtyři rohy, dva zvednuté body a samostatný kontrolní bod.');
  }
  const observations = [...points, validation];
  for (const [i, point] of observations.entries()) {
    const label = i === points.length ? 'Kontrolní bod' : `Bod ${i + 1}`;
    if (!vector(point?.world, 3) || !vector(point?.pixel, 2)) throw Error(`${label} nemá platné souřadnice.`);
    const [u, v] = point.pixel;
    if (u < 0 || u > width || v < 0 || v > height) throw Error(`${label} leží mimo snímek.`);
    if (observations.slice(0, i).some(other => norm(sub(point.world, other.world)) < MIN_POINT_DISTANCE ||
      norm(sub(point.pixel, other.pixel)) < 1)) throw Error(`${label} se překrývá s dříve zadaným bodem.`);
  }

  const floor = points.slice(0, 4);
  const heights = floor.map(point => point.world[1]);
  const floorY = Math.max(...heights);
  if (floorY - Math.min(...heights) > MIN_ELEVATION) throw Error('První čtyři body musí ležet na podlaze.');
  const floorOffsets = floor.slice(1).map(point => sub(point.world, floor[0].world));
  const floorArea = Math.max(...floorOffsets.flatMap(a => floorOffsets.map(b => Math.abs(a[0] * b[2] - a[2] * b[0]))));
  if (floorArea < MIN_POINT_DISTANCE ** 2) throw Error('Podlahové body musí vymezovat plochu.');
  const elevated = points.slice(4);
  if (elevated.some(point => point.world[1] - floorY < MIN_ELEVATION)) throw Error('Zvednuté body musí být nad podlahou.');
  if (validation.world[1] - floorY < MIN_ELEVATION) throw Error('Kontrolní bod musí být nad podlahou.');
  const [x, , z] = elevated[0].world;
  if (!elevated.some(({ world }) => Math.hypot(world[0] - x, world[2] - z) >= MIN_POINT_DISTANCE)) {
    throw Error('Zvednuté body musí být alespoň na dvou různých sloupcích.');
  }
  return floorY;
}

function initialPose(base, minFocal, maxFocal) {
  const { eye, forward, up, fy } = base;
  if (![eye, forward, up].every(v => vector(v, 3)) || norm(forward) < MIN_DEPTH ||
    norm(cross(forward, up)) < MIN_DEPTH || !(fy >= minFocal && fy <= maxFocal)) {
    throw Error('Výchozí kalibrace kamery má neplatnou polohu, orientaci nebo ohnisko.');
  }
  const f = scale(forward, 1 / norm(forward));
  const right = cross(f, up);
  const r = scale(right, 1 / norm(right));
  const rows = [r, cross(f, r), f];
  return { columns: transpose(rows), t: rows.map(row => -dot(row, eye)), fy };
}

function eyeOf(pose) {
  return pose.columns.map(column => -dot(column, pose.t));
}

function project(pose, points, width, height, derivatives = false) {
  const errors = [], residuals = [], jacobian = [];
  for (const { world, pixel } of points) {
    const [x, y, z] = pose.t.map((t, i) => t + dot(world, pose.columns.map(column => column[i])));
    if (!(z > MIN_DEPTH)) return null;
    const u = x / z, v = y / z, f = pose.fy;
    const dx = width / 2 + f * u - pixel[0];
    const dy = height / 2 + f * v - pixel[1];
    errors.push(Math.hypot(dx, dy));
    if (derivatives) {
      // Rotation and translation act in camera coordinates. The final parameter is log(focal length).
      residuals.push(dx, dy);
      jacobian.push(
        [-f * u * v, f * (1 + u * u), -f * v, f / z, 0, -f * u / z, f * u],
        [-f * (1 + v * v), f * u * v, f * u, 0, f / z, -f * v / z, f * v],
      );
    }
  }
  const sum = dot(errors, errors);
  if (!Number.isFinite(sum)) return null;
  return { sum, rmsPx: Math.sqrt(sum / points.length), maxErrorPx: Math.max(...errors), residuals, jacobian };
}

function movedPose(pose, delta) {
  const axis = delta.slice(0, 3);
  const angle = norm(axis);
  const sin = angle < MIN_DEPTH ? 1 : Math.sin(angle) / angle;
  const cos = angle < MIN_DEPTH ? 0.5 : 2 * (Math.sin(angle / 2) / angle) ** 2;
  const rotate = v => {
    const first = cross(axis, v), second = cross(axis, first);
    return v.map((value, i) => value + sin * first[i] + cos * second[i]);
  };
  return {
    columns: pose.columns.map(rotate),
    t: rotate(pose.t).map((value, i) => value + delta[i + 3]),
    fy: pose.fy * Math.exp(delta[6] ?? 0),
  };
}

function normalizedSystem(fit, size) {
  const columns = transpose(fit.jacobian).slice(0, size);
  const factors = columns.map(column => Math.sqrt(dot(column, column)));
  if (factors.some(factor => !Number.isFinite(factor) || factor < MIN_DEPTH)) return null;
  const normalized = columns.map((column, i) => scale(column, 1 / factors[i]));
  return {
    factors,
    normal: normalized.map(a => normalized.map(b => dot(a, b))),
    gradient: normalized.map(column => -dot(column, fit.residuals)),
  };
}

function solveStep(normal, gradient, damping) {
  const m = normal.map((row, i) => [...row, gradient[i]]);
  const size = gradient.length;
  for (let i = 0; i < size; i++) m[i][i] += damping;
  for (let col = 0; col < size; col++) {
    let pivot = col;
    for (let row = col + 1; row < size; row++) {
      if (Math.abs(m[row][col]) > Math.abs(m[pivot][col])) pivot = row;
    }
    if (Math.abs(m[pivot][col]) < 1e-10) return null;
    [m[col], m[pivot]] = [m[pivot], m[col]];
    const diagonal = m[col][col];
    for (let j = col; j <= size; j++) m[col][j] /= diagonal;
    for (let row = 0; row < size; row++) {
      if (row === col) continue;
      const factor = m[row][col];
      for (let j = col; j <= size; j++) m[row][j] -= factor * m[col][j];
    }
  }
  return m.map(row => row[size]);
}

function refine(pose, fit, points, limits) {
  const { width, height, floorY, minFocal, maxFocal, size } = limits;
  let damping = 1e-3;
  for (let iteration = 0; iteration < MAX_ITERATIONS; iteration++) {
    const system = normalizedSystem(fit, size);
    if (!system) break;
    const { gradient, normal, factors } = system;
    if (Math.max(...gradient.map(Math.abs)) <= GRADIENT_TOLERANCE) {
      if (!solveStep(normal, gradient, 0)) throw Error('Z těchto bodů nelze jednoznačně určit prostorovou kalibraci.');
      return { pose, fit };
    }
    const step = solveStep(normal, gradient, damping);
    if (!step || damping > 1e12) break;
    const candidate = movedPose(pose, step.map((value, i) => value / factors[i]));
    const next = candidate.fy >= minFocal && candidate.fy <= maxFocal && eyeOf(candidate)[1] > floorY &&
      project(candidate, points, width, height, true);
    if (next && next.sum < fit.sum) {
      pose = candidate;
      fit = next;
      damping = Math.max(1e-10, damping / 3);
    } else {
      damping *= 10;
    }
  }
  throw Error('Prostorová kalibrace nenašla stabilní řešení. Zkontroluj polohu a přiřazení bodů.');
}

/** Refine the saved floor pose using elevated targets and one held-out observation. */
export function fitSpatialCamera({ base, points, validation, refineFocal = true } = {}) {
  const { width, height } = base ?? {};
  if (!Number.isFinite(width) || width <= 0 || !Number.isFinite(height) || height <= 0) {
    throw Error('Výchozí kalibrace nemá platné rozměry snímku.');
  }
  const floorY = validateObservations(points, validation, width, height);
  const minFocal = focalFor(width, 150);
  const maxFocal = focalFor(width, 10);
  const start = initialPose(base, minFocal, maxFocal);
  const baseFit = project(start, points, width, height, true);
  const baseFloor = project(start, points.slice(0, 4), width, height);
  const baseCheck = project(start, [validation], width, height);
  if (!baseFit || !baseFloor || !baseCheck || !(base.eye[1] > floorY)) {
    throw Error('Výchozí kamera je pod podlahou nebo nevidí všechny kalibrační body.');
  }
  const { pose, fit } = refine(start, baseFit, points, { width, height, floorY, minFocal, maxFocal, size: refineFocal ? 7 : 6 });
  const floor = project(pose, points.slice(0, 4), width, height);
  const check = project(pose, [validation], width, height);

  // Image-scaled limits with a few pixels of tolerance for repeated manual clicks.
  const maxFitError = Math.max(4, width * 0.012);
  if (floor.maxErrorPx > maxFitError || floor.rmsPx > baseFloor.rmsPx + Math.max(2, width * 0.0015) ||
    floor.maxErrorPx > baseFloor.maxErrorPx + Math.max(3, width * 0.0025)) {
    throw Error('Zpřesnění zhoršilo shodu podlahových rohů. Zkontroluj zvednuté body.');
  }
  if (fit.maxErrorPx > maxFitError) throw Error('Kalibrační body nesedí. Zkontroluj jejich pořadí a kliknutí.');
  const validationPx = check?.rmsPx ?? Infinity;
  const baseValidationPx = baseCheck.rmsPx;
  if (validationPx > Math.max(6, width * 0.01) || validationPx > baseValidationPx + Math.max(2, width * 0.0015)) {
    const errors = Number.isFinite(validationPx) ? ` (${baseValidationPx.toFixed(1)} → ${validationPx.toFixed(1)} px)` : ' (bod je mimo dosah kamery)';
    throw Error(`Nezávislý kontrolní bod nesedí${errors}. Zkontroluj jeho polohu a kliknutí.`);
  }
  const [, down, forward] = transpose(pose.columns);
  return {
    ...base,
    eye: eyeOf(pose), forward, up: scale(down, -1), fy: pose.fy,
    fov: Math.atan(width / (2 * pose.fy)) * 360 / Math.PI,
    fovRange: null,
    rmsPx: floor.rmsPx, maxErrorPx: floor.maxErrorPx, checkErrorPx: validationPx,
    spatial: { fitRmsPx: fit.rmsPx, baseValidationPx, validationPx },
  };
}
