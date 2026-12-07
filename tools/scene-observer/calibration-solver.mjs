const EPS = 1e-10;

function fail(message) { throw new Error(`Floor camera calibration: ${message}`); }
function dot(a, b) { return a[0]*b[0] + a[1]*b[1] + a[2]*b[2]; }
function norm(a) { return Math.hypot(...a); }
function scale(a, s) { return a.map(x => x*s); }
function sub(a, b) { return a.map((x, i) => x-b[i]); }
function cross(a, b) { return [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]]; }
function unit(a, label) {
  const n = norm(a);
  if (!Number.isFinite(n) || n < EPS) fail(`${label} is degenerate`);
  return scale(a, 1/n);
}

function solveLinear(a, b) {
  const n = b.length;
  const m = a.map((row, i) => [...row, b[i]]);
  for (let c = 0; c < n; c++) {
    let pivot = c;
    for (let r = c+1; r < n; r++) if (Math.abs(m[r][c]) > Math.abs(m[pivot][c])) pivot = r;
    if (Math.abs(m[pivot][c]) < EPS) fail('correspondences are degenerate');
    [m[c], m[pivot]] = [m[pivot], m[c]];
    const d = m[c][c];
    for (let j = c; j <= n; j++) m[c][j] /= d;
    for (let r = 0; r < n; r++) if (r !== c) {
      const f = m[r][c];
      for (let j = c; j <= n; j++) m[r][j] -= f*m[c][j];
    }
  }
  return m.map(row => row[n]);
}

function vector3(value, label) {
  if (!Array.isArray(value) || value.length !== 3 || !value.every(Number.isFinite)) fail(`${label} must contain three finite numbers`);
  return value;
}

function eyeOf({cX,cY,cZ,t}) {
  return [-dot(cX,t),-dot(cY,t),-dot(cZ,t)];
}

function reproject(pose, points, {fx,fy,cx,cy}, withJacobian = false) {
  let sum = 0, maxErrorPx = 0;
  const residuals = [], jacobian = [];
  for (const q of points) {
    const [x,y,z] = pose.t.map((t,i) => pose.cX[i]*q.x + pose.cZ[i]*q.z + t);
    if (z <= EPS) return null;
    const u = x/z, v = y/z;
    const du = fx*u+cx-q.pixel[0], dv = fy*v+cy-q.pixel[1];
    const error = Math.hypot(du,dv);
    sum += error*error;
    maxErrorPx = Math.max(maxErrorPx,error);
    if (withJacobian) {
      // Pose increments rotate the camera-space point, then translate it.
      residuals.push(du,dv);
      jacobian.push(
        [-fx*u*v, fx*(1+u*u), -fx*v, fx/z, 0, -fx*u/z],
        [-fy*(1+v*v), fy*u*v, fy*u, 0, fy/z, -fy*v/z],
      );
    }
  }
  return {sum,maxErrorPx,residuals,jacobian};
}

function movePose(pose, delta) {
  const axis = delta.slice(0,3);
  const angle = norm(axis);
  const a = angle < EPS ? 1 : Math.sin(angle)/angle;
  const b = angle < EPS ? 0.5 : 2*(Math.sin(angle/2)/angle)**2;
  const rotate = v => {
    const first = cross(axis,v), second = cross(axis,first);
    return v.map((x,i) => x + a*first[i] + b*second[i]);
  };
  return {
    cX:rotate(pose.cX), cY:rotate(pose.cY), cZ:rotate(pose.cZ),
    t:rotate(pose.t).map((x,i) => x + delta[i+3]),
  };
}

function refinePose(pose, points, intrinsics) {
  let fit = reproject(pose,points,intrinsics,true);
  let damping = 1e-3;
  for (let iteration = 0; iteration < 50 && fit.sum > 1e-16; iteration++) {
    const {jacobian,residuals} = fit;
    const normal = Array.from({length:6}, () => Array(6).fill(0));
    const gradient = Array(6).fill(0);
    for (let row = 0; row < jacobian.length; row++) {
      const j = jacobian[row];
      for (let i = 0; i < 6; i++) {
        gradient[i] -= j[i]*residuals[row];
        for (let k = 0; k < 6; k++) normal[i][k] += j[i]*j[k];
      }
    }
    for (let i = 0; i < 6; i++) normal[i][i] += damping*Math.max(1,normal[i][i]);
    const delta = solveLinear(normal,gradient);
    if (norm(delta) < 1e-9) break;
    const candidate = movePose(pose,delta);
    const next = eyeOf(candidate)[1] > EPS && reproject(candidate,points,intrinsics,true);
    if (next && next.sum < fit.sum) {
      pose = candidate;
      fit = next;
      damping = Math.max(1e-9,damping/3);
    } else {
      damping *= 10;
    }
  }
  return {pose,rmsPx:Math.sqrt(fit.sum/points.length),maxErrorPx:fit.maxErrorPx};
}

/** Recover a calibrated camera pose from four floor-plane point observations. */
export function solveFloorCameraPose({ points, intrinsics, width, height, maxRmsPx = Infinity } = {}) {
  if (!Array.isArray(points) || points.length !== 4) fail('exactly four correspondences are required');
  if (!intrinsics || !['fx','fy','cx','cy'].every(k => Number.isFinite(intrinsics[k]))) fail('intrinsics fx, fy, cx, and cy must be finite');
  const {fx,fy,cx,cy} = intrinsics;
  if (fx <= 0 || fy <= 0) fail('focal lengths must be positive');
  if (!(Number.isFinite(width) && width > 0 && Number.isFinite(height) && height > 0)) fail('image width and height must be positive');
  if (!(Number.isFinite(maxRmsPx) && maxRmsPx >= 0) && maxRmsPx !== Infinity) fail('maxRmsPx must be nonnegative');

  const p = points.map((point, i) => {
    const w = vector3(point?.world, `point ${i} world`);
    if (!Array.isArray(point?.pixel) || point.pixel.length !== 2 || !point.pixel.every(Number.isFinite)) fail(`point ${i} pixel must contain two finite numbers`);
    if (Math.abs(w[1]) > 1e-5) fail('world points must lie on the horizontal XZ floor plane (Y=0)');
    const [u,v] = point.pixel;
    if (u < 0 || u > width || v < 0 || v > height) fail(`point ${i} pixel lies outside the image`);
    return {x:w[0], z:w[2], u:(u-cx)/fx, v:(v-cy)/fy, pixel:point.pixel};
  });
  // Reject collinear/collapsed floor layouts before solving the projective system.
  let maxArea = 0;
  for (let i=1;i<4;i++) for (let j=i+1;j<4;j++) {
    maxArea = Math.max(maxArea, Math.abs((p[i].x-p[0].x)*(p[j].z-p[0].z)-(p[j].x-p[0].x)*(p[i].z-p[0].z)));
  }
  if (maxArea < EPS) fail('floor points are collinear or collapsed');

  const a=[], b=[];
  for (const q of p) {
    a.push([q.x,q.z,1, 0,0,0, -q.u*q.x,-q.u*q.z]); b.push(q.u);
    a.push([0,0,0, q.x,q.z,1, -q.v*q.x,-q.v*q.z]); b.push(q.v);
  }
  const h = [...solveLinear(a,b), 1];
  const hx=[h[0],h[3],h[6]], hz=[h[1],h[4],h[7]], ht=[h[2],h[5],h[8]];
  const lambda = 2/(norm(hx)+norm(hz));

  let chosen=null;
  for (const sign of [1,-1]) {
    const cX = unit(scale(hx,lambda*sign),'X rotation column');
    const rawZ = scale(hz,lambda*sign);
    const cZ = unit(sub(rawZ,scale(cX,dot(cX,rawZ))),'Z rotation column');
    const cY = unit(cross(cZ,cX),'Y rotation column');
    const t = scale(ht,lambda*sign);
    const pose = {cX,cY,cZ,t};
    const depths = p.map(q => cX[2]*q.x+cZ[2]*q.z+t[2]);
    if (depths.every(d=>d>EPS) && eyeOf(pose)[1]>EPS) { chosen=pose; break; }
  }
  if (!chosen) fail('pose is mirrored, behind the camera, or places the camera below the floor');

  // Four noisy corners still define a homography, but its decomposed pose
  // need not minimize the image error under the calibrated camera model.
  const {pose,rmsPx,maxErrorPx} = refinePose(chosen,p,intrinsics);
  if (rmsPx > maxRmsPx) fail(`reprojection RMS ${rmsPx.toFixed(3)} px exceeds maxRmsPx ${maxRmsPx}`);
  return {
    eye:eyeOf(pose),
    forward:unit([pose.cX[2],pose.cY[2],pose.cZ[2]],'forward vector'),
    up:unit([-pose.cX[1],-pose.cY[1],-pose.cZ[1]],'up vector'),
    rmsPx,
    maxErrorPx,
  };
}
