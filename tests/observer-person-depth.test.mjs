import test from 'node:test';
import assert from 'node:assert/strict';
import {torsoDepthPlane} from '../tools/scene-observer/person-depth.mjs';
import {cameraViewport,matchesCameraAspect,personFrameReadback,TV_ASPECT} from '../tools/scene-observer/external-camera-viewport.mjs';

test('a blade crossing the player plane is visible only on the camera side',()=>{
    const camera={eye:[0,1.3,3],forward:[0,0,-1],up:[0,1,0],aspect:1.5,yfov:1};
    const [person,x,y]=torsoDepthPlane(camera,[0,1.7,0]);
    assert.ok(x===0 && y===0);
    const depth=distance=>1-.01/distance;
    assert.ok(depth(2.5)<person && depth(3.5)>person);
    assert.equal(torsoDepthPlane(camera,null),null);
    assert.equal(torsoDepthPlane(camera,[0,1.7,4]),null);
});

test('projected depth varies across a vertical body on a tilted and rolled camera',()=>{
    const forward=[0,-.6,-.8], up=[.6,.64,-.48],right=[.8,-.48,.36];
    const camera={eye:[0,2,3],forward,up,yfov:1,aspect:1.5};
    const [center,sx,sy]=torsoDepthPlane(camera,[0,1.7,0]);
    for(const [x,y] of [[-.7,.4],[.6,-.8],[0,0]]){
        const rayZ=forward[2]+Math.tan(.5)*(x*1.5*right[2]+y*up[2]);
        const t=-3/rayZ;
        assert.ok(Math.abs(center+x*sx+y*sy-(1-.01/t))<1e-10);
    }
});

test('TV projection keeps the source framing inside the wider render and matte',()=>{
    for(const source of [[540,960],[1080,1920],[2048,720]]){
        const [width,height]=source,camera={aspect:width/height,yfov:1};
        const viewport=cameraViewport(camera,TV_ASPECT);
        const sourceTan=Math.tan(camera.yfov/2),tvTan=Math.tan(viewport.yfov/2);
        assert.ok(Math.abs(sourceTan/tvTan-viewport.imageHeight)<1e-10);
        assert.ok(Math.abs(sourceTan*camera.aspect/(tvTan*TV_ASPECT)-viewport.imageWidth)<1e-10);
        const [x,y,w,h]=personFrameReadback(width,height,viewport);
        assert.ok(x<=0&&y<=0&&w>=width&&h>=height);
        assert.ok(Math.abs(-x+width/2-w/2)<=.5&&Math.abs(-y+height/2-h/2)<=.5);
        assert.ok(matchesCameraAspect(w,h,TV_ASPECT));
    }
    assert.equal(matchesCameraAspect(960,540,540/960),false);
});
