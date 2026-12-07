import test from 'node:test';
import assert from 'node:assert/strict';
import {solveFloorCameraPose} from '../tools/scene-observer/calibration-solver.mjs';

const intrinsics={fx:810,fy:790,cx:640,cy:360}, width=1280,height=720;
const unit=v=>{const n=Math.hypot(...v);return v.map(x=>x/n);};
const dot=(a,b)=>a.reduce((s,x,i)=>s+x*b[i],0);
function fixture(eye,target) {
  const forward=unit(target.map((x,i)=>x-eye[i]));
  const right=unit([forward[2],0,-forward[0]]);
  const cameraUp=unit([right[1]*forward[2]-right[2]*forward[1],right[2]*forward[0]-right[0]*forward[2],right[0]*forward[1]-right[1]*forward[0]]);
  const worlds=[[-1.4,0,-0.8],[1.1,0,-1.2],[1.6,0,1.3],[-0.7,0,1.8]];
  const points=worlds.map(world=>{
    const rel=world.map((x,i)=>x-eye[i]), depth=dot(rel,forward);
    return {world,pixel:[intrinsics.fx*dot(rel,right)/depth+intrinsics.cx, intrinsics.cy-intrinsics.fy*dot(rel,cameraUp)/depth]};
  });
  return {points,forward,cameraUp,eye};
}
function closeVector(actual,expected,tol=1e-5) { assert.ok(Math.hypot(...actual.map((x,i)=>x-expected[i]))<tol,`${actual} != ${expected}`); }

test('decomposes an oblique calibrated floor homography with unequal corner spacing',()=>{
  const expected=fixture([0.35,2.6,4.4],[-0.15,0.1,0.2]);
  const pose=solveFloorCameraPose({...expected,intrinsics,width,height,maxRmsPx:0.1});
  closeVector(pose.eye,expected.eye,1e-4);
  closeVector(pose.forward,expected.forward,1e-4);
  closeVector(pose.up,expected.cameraUp,1e-4);
  assert.ok(pose.rmsPx<1e-4); assert.ok(pose.maxErrorPx<1e-4);
});

test('rejects degenerate, mirrored, and non-metric/noisy observations descriptively',()=>{
  const good=fixture([0.1,2.2,3.7],[0,0,0]);
  const collinear=good.points.map((p,i)=>({...p,world:[i,0,0]}));
  assert.throws(()=>solveFloorCameraPose({points:collinear,intrinsics,width,height}),/collinear|degenerate/i);
  const mirrored=good.points.map(p=>({...p,pixel:[width-p.pixel[0],p.pixel[1]]}));
  assert.throws(()=>solveFloorCameraPose({points:mirrored,intrinsics,width,height}),/mirrored|below|behind/i);
  const noisy=good.points.map((p,i)=>({...p,pixel:[p.pixel[0]+(i===0?36:0),p.pixel[1]+(i===0?-27:0)]}));
  assert.throws(()=>solveFloorCameraPose({points:noisy,intrinsics,width,height,maxRmsPx:0.2}),/reprojection RMS/i);
});

import {fitCameraCapture} from '../tools/scene-observer/calibration-fit.mjs';
test('fits unknown zoom with uneven tape and checks a point above the measured plane',()=>{
  const data=fixture([.3,2.4,4],[0,.1,0]);
  const right=unit([data.forward[2],0,-data.forward[0]]);
  const fc=width/(2*Math.tan(36*Math.PI/180));
  function pixel(world){
    const rel=world.map((x,i)=>x-data.eye[i]);
    return [width/2+fc*dot(rel,right)/dot(rel,data.forward),height/2-fc*dot(rel,data.cameraUp)/dot(rel,data.forward)];
  }
  const corners=data.points.map(p=>p.world),checkPoint=[.1,.9,.2];
  const pixels=[...corners,checkPoint].map(pixel);
  const raise=p=>[p[0],p[1]+.035,p[2]];
  const options={width,height,capture:{points:corners.map(raise),checkPoint:raise(checkPoint)},pixels};
  const fit=fitCameraCapture(options);
  assert.ok(Math.abs(fit.fov-72)<.01);
  assert.ok(fit.checkErrorPx<.01);
  closeVector(fit.eye,raise(data.eye));
  assert.throws(()=>fitCameraCapture({...options,pixels:[...pixels.slice(0,4),[100,100]]}),/Zvednutý bod/);
});

test('refines the pose from the four noisy Canon floor measurements',()=>{
  const capture={points:[[-.366881,0,-.417686],[.392679,0,-.417686],[.404839,0,.426015],[-.430638,0,.409358]]};
  const pixels=[[201.18816,506.13696],[379.51296,506.13696],[324.64416,623.49632],[86.876544,623.49632]];
  const options={capture,pixels,width:960,height:640};
  const pose=fitCameraCapture(options);
  assert.ok(pose.rmsPx<1.53 && pose.maxErrorPx<1.8);
  assert.ok(pose.eye[1]>0 && pose.up[1]>.95 && pose.forward[2]<-.9);
  assert.ok(pose.fovRange[0]<50 && pose.fovRange[1]>55);
  assert.equal(pose.checkErrorPx,null);

  const fixed=fitCameraCapture({...options,horizontalFov:55});
  assert.ok(fixed.rmsPx<1.8 && fixed.maxErrorPx<2.1);
  assert.equal(fixed.fov,55);
  assert.equal(fixed.fovRange,null);
});
