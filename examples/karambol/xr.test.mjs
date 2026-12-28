import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
const source = await readFile(new URL('./xr.js', import.meta.url), 'utf8');
const {readInputs, playVR, preferGL} = await import('data:text/javascript;base64,'+Buffer.from(source).toString('base64'));
const matrix = new Float32Array([1,0,0,0,0,1,0,0,0,0,1,0,0,1,0,1]);
const transform = {matrix,position:{x:0,y:1,z:0}};
test('stale or emulated controller never masks two tracked hands',()=>{
    for(const stale of [null, {transform,emulatedPosition:true}]){
        const hands=['left','right'].map(handedness=>({handedness,hand:{get:key=>key}}));
        const source={handedness:'right',gamepad:{buttons:[],axes:[]},gripSpace:{}};
        const frame={session:{inputSources:[...hands,source]},getPose:()=>stale,getJointPose:()=>({transform})};
        const p=new Float32Array(230), c=new Float32Array(10);
        readInputs(frame,{},transform,p,c);
        assert.equal(p[81],1); assert.equal(p[156],1);
        assert.deepEqual([p[31],p[47],c[0],c[1],c[9]],[1,1,1,1,1]);
    }
});
test('immersive session presents both eyes, interrupts tracking and returns to demo',async()=>{
    let calls=[], tick=0;
    const session=Object.assign(new EventTarget(),{
        visibilityState:'visible',inputSources:[],
        updateRenderState: state=>assert.equal(state.layers.length,1),
        requestReferenceSpace: async()=>new EventTarget(),
        requestAnimationFrame(fn){
            queueMicrotask(()=>{
                if (++tick===3) return this.dispatchEvent(new Event('end'));
                fn(tick*11,{session,getViewerPose:()=>tick===1?{transform,views:[{transform},{transform}]}:null});
            });
        }
    });
    Object.defineProperty(globalThis,'navigator',{configurable:true,value:{xr:{requestSession:async(type,options)=>{
        assert.equal(type,'immersive-vr');assert.deepEqual(options.requiredFeatures,['webgpu']);return session;
    }}}});
    globalThis.GPUTextureUsage={RENDER_ATTACHMENT:16};
    globalThis.XRGPUBinding=class{
        createProjectionLayer(){return {}}
        getViewSubImage(){return {getViewDescriptor:()=>({}),viewport:{width:10,height:10}}}
    };
    await playVR({
        backend:()=>'BrowserWebGpu',xr_device:()=>({}),xr_format:()=>'bgra8unorm',
        xr_active:b=>calls.push(b),xr_interrupt:()=>calls.push('interrupt'),
        xr_step:()=>calls.push('step'),xr_eye:(_,m,i)=>calls.push(i),
        xr_present_gpu:images=>calls.push(images.length),xr_finish:()=>calls.push('finish'),impact:()=>0
    },()=>{});
    assert.deepEqual(calls,[true,'step',0,1,2,'finish','interrupt',false]);
});
test('Quest defaults to WebGL without changing the desktop renderer',()=>{
    assert.equal(preferGL(true,null,'Mozilla/5.0 (Linux; Android; Quest 3) OculusBrowser/158'),true);
    assert.equal(preferGL(true,'webgpu','OculusBrowser/158'),false);
    assert.equal(preferGL(false,null,'Chrome Desktop'),false);
    assert.equal(preferGL(true,null,'Other XR Browser'),false);
    assert.equal(preferGL(false,'webgl','Chrome Desktop'),true);
});
test('Quest baseLayer renders both eyes while blurred without accepting a stroke',async()=>{
    const calls=[];
    let tick=0;
    const session=Object.assign(new EventTarget(),{
        visibilityState:'visible-blurred',inputSources:[],
        updateRenderState: state=>assert.equal(state.baseLayer.framebuffer,'xr'),
        requestReferenceSpace: async()=>new EventTarget(),
        requestAnimationFrame(fn){
            queueMicrotask(()=>{
                if (++tick===3) return this.dispatchEvent(new Event('end'));
                if (tick===2) {
                    this.visibilityState='visible';
                    this.dispatchEvent(new Event('visibilitychange'));
                }
                fn(tick*11,{session,getViewerPose:()=>({transform,views:[{transform,x:0},{transform,x:64}]})});
            });
        }
    });
    Object.defineProperty(globalThis,'navigator',{configurable:true,value:{xr:{requestSession:async(type,options)=>{
        assert.equal(type,'immersive-vr');assert.equal(options.requiredFeatures,undefined);return session;
    }}}});
    globalThis.XRWebGLLayer=class{
        constructor(session,gl,options){
            assert.equal(options.antialias,false);
            this.framebuffer='xr';this.framebufferWidth=128;this.framebufferHeight=64;
        }
        getViewport(view){return {x:view.x,y:0,width:64,height:64}}
    };
    const source={width:64,height:64};
    const copies=[], viewports=[];
    const context=new Proxy({
        NO_ERROR:0,
        makeXRCompatible:async()=>calls.push('compat'),
        getShaderParameter:()=>true,getProgramParameter:()=>true,
        getError:()=>0,
        checkFramebufferStatus:()=>assert.fail('opaque FBO must never be inspected'),
        bindFramebuffer:(_,fb)=>assert.ok(!fb || fb==='xr'),
        texSubImage2D:(...args)=>copies.push(args.at(-1)),
        viewport:(...args)=>viewports.push(args),
        drawArrays:()=>calls.push('draw')
    },{get:(obj,key)=>obj[key]??(()=>{})});
    globalThis.document={createElement:()=>({getContext:(kind,opts)=>{
        assert.equal(kind,'webgl2');assert.equal(opts.xrCompatible,true);return context;
    }})};
    await playVR({
        backend:()=>'Gl',
        xr_active:b=>calls.push(b),xr_interrupt:()=>calls.push('interrupt'),
        xr_step:(dt,p,c)=>{calls.push(dt>0?'active':'frozen');assert.equal(p[15],1);assert.equal(c[0],0);},
        xr_eye:(_,m,i)=>calls.push(i),
        xr_finish:()=>calls.push('finish'),impact:()=>0
    },()=>{},source);
    assert.deepEqual(copies,Array(4).fill(source));
    assert.deepEqual(viewports,[[0,0,64,64],[64,0,64,64],[0,0,64,64],[64,0,64,64]]);
    assert.deepEqual(calls,['compat',true,'frozen',0,'draw',1,'draw','finish','interrupt','active',0,'draw',1,'draw','finish',false]);
});
test('Quest projection retries an interrupted first frame and reattaches both eyes',async()=>{
    const seen=[],attachments=[],positions=[];
    let tick=0, pending=0x502;
    const texture={}, target={}, projection={};
    const session=Object.assign(new EventTarget(),{
        visibilityState:'visible',inputSources:[],renderState:{layers:[]},
        updateRenderState(state){this.renderState=state},
        requestReferenceSpace:async()=>new EventTarget(),
        requestAnimationFrame(fn){
            queueMicrotask(()=>{
                if (++tick===3) return this.dispatchEvent(new Event('end'));
                fn(tick*11,{session,getViewerPose:()=>({transform,views:[{transform,x:0},{transform,x:64}]})});
            });
        }
    });
    Object.defineProperty(globalThis,'navigator',{configurable:true,value:{xr:{requestSession:async(type,opts)=>{
        assert.ok(opts.optionalFeatures.includes('layers'));return session;
    }}}});
    const context=new Proxy({
        NO_ERROR:0,RGBA:0x1908,FRAMEBUFFER_COMPLETE:0x8cd5,
        makeXRCompatible:async()=>{},getShaderParameter:()=>true,getProgramParameter:()=>true,
        getError:()=>{const result=pending;pending=0;return result},
        createFramebuffer:()=>target,checkFramebufferStatus:()=>0x8cd5,
        bindFramebuffer:(_,fb)=>assert.ok(!fb || fb===target),
        framebufferTexture2D:(_a,_b,_c,tex)=>attachments.push(tex),
        viewport:(x)=>positions.push(x)
    },{get:(obj,key)=>obj[key]??(()=>{})});
    globalThis.document={createElement:()=>({getContext:()=>context})};
    globalThis.XRWebGLBinding=class {
        createProjectionLayer(opts){
            assert.equal(opts.textureType,'texture');assert.equal(opts.depthFormat,0);return projection;
        }
        getViewSubImage(layer,view){
            assert.equal(layer,projection);
            return {colorTexture:texture,viewport:{x:view.x,y:0,width:64,height:64}};
        }
    };
    await playVR({
        backend:()=>'Gl',xr_active:b=>seen.push(b),xr_interrupt:()=>seen.push('interrupt'),
        xr_step:()=>{},xr_eye:(_,m,i)=>seen.push(i),xr_finish:()=>seen.push('finish'),impact:()=>0
    },()=>{},{width:64,height:64});
    assert.deepEqual(seen,[true,'finish','interrupt',0,1,'finish',false]);
    assert.deepEqual(attachments,[texture,null,texture,null]);
    assert.deepEqual(positions,[0,64]);
});
