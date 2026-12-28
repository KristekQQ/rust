// Device plumbing only. Rust owns the tracked origin, cue, ball physics and both cameras.
/** @typedef {import('./karambol_web.js').Demo} Demo */
/** @typedef {import('./xr-types.js').XRFrame} XRFrame */
/** @typedef {import('./xr-types.js').XRInputSource} XRInputSource */
/** @typedef {import('./xr-types.js').XRPose} XRPose */
/** @typedef {import('./xr-types.js').XRView} XRView */
/** @typedef {import('./xr-types.js').XRViewport} XRViewport */
/** @typedef {import('./xr-types.js').XRLayer} XRLayer */
/** @typedef {import('./xr-types.js').XRWebGLLayer} BaseLayer */
/** @typedef {import('./xr-types.js').XRWebGLProjectionLayer} GLProjectionLayer */
/** @typedef {import('./xr-types.js').XRGPUProjectionLayer} GPUProjectionLayer */
/** @typedef {import('./xr-types.js').XRWebGLBinding} GLBinding */
/** @typedef {import('./xr-types.js').XRGPUBinding} GPUBinding */
/** @typedef {import('./xr-types.js').XRWebGLContext} XRWebGLContext */

// WebXR joint order equals OpenXR indices 1..25 (OpenXR adds a palm).
const fingerJoints = ['wrist','thumb-metacarpal','thumb-phalanx-proximal',
    'thumb-phalanx-distal','thumb-tip',
    ...['index','middle','ring','pinky'].flatMap(finger =>
        ['metacarpal','phalanx-proximal','phalanx-intermediate','phalanx-distal','tip']
            .map(part => finger+'-finger-'+part))];
/**
 * @param {XRFrame} frame
 * @param {import('./xr-types.js').XRSpace} space
 * @param {import('./xr-types.js').XRRigidTransform} head
 * @param {Float32Array} poses
 * @param {Float32Array} controls
 */
export function readInputs(frame, space, head, poses, controls) {
    poses.fill(0);
    controls.fill(0);
    poses.set(head.matrix);
    const sources = [...frame.session.inputSources].filter(s => s.handedness !== 'none');
    /** @type {Map<XRInputSource, XRPose>} */
    const tracked = new Map();
    for (const source of sources) {
        if (source.hand || !source.gamepad || !source.gripSpace) continue;
        const grip = frame.getPose(source.gripSpace, space);
        if (grip && !grip.emulatedPosition) tracked.set(source, grip);
    }
    const optical = sources.some(s => s.hand) && !tracked.size;
    controls[9] = +optical;
    if (optical) poses.fill(NaN,80);
    for (const source of sources) {
        if (!!source.hand !== optical) continue;
        const i = source.handedness === 'left' ? 0 : 1;
        const base = (1 + i) * 16;
        if (optical) {
            const joints = fingerJoints.map((name,j)=>{
                const key = /** @type {NonNullable<typeof source.hand>} */ (source.hand).get(name);
                const joint = key && frame.getJointPose(key, space)?.transform;
                const start = 80 + i*75 + j*3;
                const v = joint?.position;
                poses[start] = v?.x ?? NaN;
                poses[start+1] = v?.y ?? NaN;
                poses[start+2] = v?.z ?? NaN;
                return joint;
            });
            const thumb = joints[4], index = joints[9];
            if (!thumb || !index) continue;
            const a = thumb.position, b = index.position;
            const distance = Math.hypot(a.x-b.x, a.y-b.y, a.z-b.z);
            // Live::squeeze supplies the grab/release hysteresis.
            controls[i] = Math.max(0, Math.min(1, (.045-distance)/.029));
            const wrist = joints[0], knuckle = joints[11];
            if (i && (!wrist || !knuckle)) continue;
            const p = i ? /** @type {NonNullable<typeof wrist>} */ (wrist).position : a,
                q = i ? /** @type {NonNullable<typeof knuckle>} */ (knuckle).position : b;
            poses.set(index.matrix, base);
            poses.set([(p.x+q.x)/2, (p.y+q.y)/2, (p.z+q.z)/2], base+12);
            continue;
        }
        const pad = source.gamepad;
        if (!pad || !source.gripSpace) continue;
        const grip = tracked.get(source);
        if (!grip) continue;
        poses.set(grip.transform.matrix, base);
        const ray = source.targetRaySpace && frame.getPose(source.targetRaySpace, space);
        if (ray) poses.set(ray.transform.matrix, base+32);
        controls[i] = pad.buttons[1]?.value || 0;
        controls[i+2] = pad.buttons[0]?.value || 0;
        const axis = pad.axes.length >= 4 ? 2 : 0;
        if (i === 0) {
            controls[4] = pad.axes[axis] || 0;
            controls[5] = pad.axes[axis+1] || 0;
        } else {
            controls[6] = pad.axes[axis] || 0;
            controls[7] = pad.buttons[4]?.value || 0;
            controls[8] = pad.buttons[5]?.value || 0;
        }
    }
}

// ADB reverse loopback test only. No pose, controller or session data leaves
// the game on the public site.
/** @param {string} event @param {unknown} detail */
export function reportXR(event, detail='') {
    if (typeof location === 'undefined' || location.hostname !== 'localhost' ||
        !new URLSearchParams(location.search).has('trace')) return;
    try { navigator.sendBeacon('/xr-event', JSON.stringify([event,String(detail).slice(0,320)])); } catch {}
}

/** @param {boolean} capable @param {string | null} requested @param {string} agent */
export function preferGL(capable, requested, agent) {
    // On Quest prefer the established baseLayer path. Leave WebGPU available
    // explicitly, and keep it as the default for the desktop spectator.
    return requested === 'webgl' || (capable && requested !== 'webgpu' &&
        /OculusBrowser|Quest|MetaBrowser/i.test(agent));
}

// Use the engine's canvas-transfer path. With WebXR Layers, attach each
// transient view texture to our own FBO instead of borrowing the baseLayer FBO.
class PresentationError extends Error {}
/**
 * @param {WebGL2RenderingContext} gl
 * @param {HTMLCanvasElement} canvas
 * @param {GLBinding | null} projection
 */
export function canvasPresenter(gl, canvas, projection=null) {
    const target=projection ? gl.createFramebuffer() : null;
    let first=true;
    /** @type {WebGLFramebuffer | null} */
    let destination;
    /** @param {string} stage */
    function check(stage) {
        if (!first) return;
        const code=gl.getError();
        if (code!==gl.NO_ERROR) throw new PresentationError(stage+' GL 0x'+code.toString(16));
    }
    const program = /** @type {WebGLProgram} */ (gl.createProgram());
    /** @type {{texture: WebGLTexture | null, w: number, h: number}[]} */
    const images = [];
    const vao = gl.createVertexArray();
    function dispose() {
        for (const image of images) if (image) gl.deleteTexture(image.texture);
        if (target) gl.deleteFramebuffer(target);
        gl.deleteVertexArray(vao);
        gl.deleteProgram(program);
    }
    /** @param {GLenum} type @param {string} source */
    function attach(type, source) {
        const shader = /** @type {WebGLShader} */ (gl.createShader(type));
        try {
            gl.shaderSource(shader, source);
            gl.compileShader(shader);
            if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw Error(/** @type {string} */ (gl.getShaderInfoLog(shader)));
            gl.attachShader(program, shader);
        } finally { gl.deleteShader(shader); }
    }
    try {
        attach(gl.VERTEX_SHADER, `#version 300 es
            out vec2 uv;
            void main(){
                uv=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));
                gl_Position=vec4(uv*2.-1.,0.,1.);
            }`);
        attach(gl.FRAGMENT_SHADER, `#version 300 es
            precision highp float;
            in vec2 uv;
            uniform sampler2D image;
            out vec4 color;
            void main(){color=texture(image,uv);}`);
        gl.linkProgram(program);
        if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw Error(/** @type {string} */ (gl.getProgramInfoLog(program)));
        gl.useProgram(program);
        gl.bindVertexArray(vao);
        gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
    } catch (error) { dispose(); throw error; }

    return {
        dispose,
        /** @param {XRLayer} layer */
        begin(layer) {
            check('context setup');
            if (projection) return;
            const base = /** @type {BaseLayer} */ (layer);
            if (!base.framebuffer) throw new PresentationError('baseLayer not ready');
            destination=base.framebuffer;
            gl.bindFramebuffer(gl.FRAMEBUFFER, destination);
            check('bind baseLayer');
            gl.clearColor(.02,.08,.07,1);
            gl.clear(gl.COLOR_BUFFER_BIT);
            check('clear baseLayer');
        },
        /** @param {XRLayer} layer @param {XRView} view */
        viewport(layer,view) {
            if (!projection) return /** @type {BaseLayer} */ (layer).getViewport(view);
            let sub;
            try { sub=projection.getViewSubImage(/** @type {GLProjectionLayer} */ (layer),view); }
            catch (e) { throw new PresentationError('getViewSubImage '+e); }
            destination=target;
            gl.bindFramebuffer(gl.FRAMEBUFFER,target);
            gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,sub.colorTexture,0);
            check('attach projection');
            if (first) {
                const status=gl.checkFramebufferStatus(gl.FRAMEBUFFER);
                if (status!==gl.FRAMEBUFFER_COMPLETE) throw new PresentationError('projection FBO 0x'+status.toString(16));
                reportXR('view',[view.eye,sub.viewport.width,sub.viewport.height]);
            }
            return sub.viewport;
        },
        /** @param {number} i @param {XRViewport} viewport */
        eye(i, viewport) {
            gl.bindFramebuffer(gl.FRAMEBUFFER,null);
            let image = images[i];
            if (!image) {
                image = images[i] = {texture:gl.createTexture(),w:0,h:0};
                gl.bindTexture(gl.TEXTURE_2D,image.texture);
                gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR);
                gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.LINEAR);
                gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);
                gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
            } else gl.bindTexture(gl.TEXTURE_2D,image.texture);
            const {width,height}=canvas;
            if (width!==image.w || height!==image.h) {
                gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,width,height,0,gl.RGBA,gl.UNSIGNED_BYTE,null);
                image.w=width;
                image.h=height;
            }
            check('texture storage');
            gl.texSubImage2D(gl.TEXTURE_2D,0,0,0,gl.RGBA,gl.UNSIGNED_BYTE,canvas);
            check('upload eye');
            gl.bindFramebuffer(gl.FRAMEBUFFER,destination);
            check('restore target');
            gl.useProgram(program);
            gl.bindVertexArray(vao);
            gl.viewport(viewport.x,viewport.y,viewport.width,viewport.height);
            gl.drawArrays(gl.TRIANGLES,0,3);
            check('draw eye '+i);
            if (projection) {
                gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,null,0);
                check('detach projection');
            }
            if (i===1) first=false;
        }
    };
}

/**
 * @param {Demo} scene
 * @param {import('./xr-types.js').XRViewerPose} pose
 * @param {XRLayer} layer
 * @param {GPUBinding | undefined} binding
 * @param {ReturnType<typeof canvasPresenter> | undefined} presenter
 */
export function renderStereo(scene, pose, layer, binding, presenter) {
    if (!pose.views.length) throw new Error('Chybí pohledy WebXR.');
    const images = [];
    presenter?.begin(layer);
    for (const [i,view] of pose.views.entries()) {
        const image = binding?.getViewSubImage(/** @type {GPUProjectionLayer} */ (layer), view);
        const v = image ? image.viewport : /** @type {ReturnType<typeof canvasPresenter>} */ (presenter).viewport(layer,view);
        if (!v?.width || !v?.height) throw new Error('Chybí obraz pro oko ' + view.eye);
        const target = image ? {
            colorTexture:image.colorTexture, depthStencilTexture:image.depthStencilTexture,
            viewDescriptor:image.getViewDescriptor(), viewport:v, ignoreDepthValues: /** @type {GPUProjectionLayer} */ (layer).ignoreDepthValues === true
        } : null;
        scene.xr_eye(view.projectionMatrix, view.transform.matrix, i, v.width, v.height, target);
        if (target) images.push(target);
        else /** @type {ReturnType<typeof canvasPresenter>} */ (presenter).eye(i,v);
    }
    if (images.length) scene.xr_present_gpu(images);
}

// Resolves on exit, including if the user leaves during layer setup.
/**
 * @param {Demo} scene
 * @param {(index: number, strength: number) => void} impact
 * @param {HTMLCanvasElement} canvas
 */
export async function playVR(scene, impact, canvas) {
    const gpu = scene.backend() !== 'Gl';
    reportXR('request',scene.backend());
    const session = await /** @type {Navigator & {xr: import('./xr-types.js').XRSystem}} */ (navigator).xr.requestSession('immersive-vr', {
        optionalFeatures:['local-floor','hand-tracking',...(gpu ? [] : ['layers'])],
        ...(gpu ? {requiredFeatures:['webgpu']} : {})
    });
    reportXR('session',session.visibilityState);
    let ended = false, active = false;
    /** @type {() => void} */
    let finish;
    /** @type {unknown} */
    let failure;
    /** @type {ReturnType<typeof setTimeout> | undefined} */
    let watchdog;
    /** @type {ReturnType<typeof canvasPresenter> | undefined} */
    let presenter;
    /** @type {XRWebGLContext | null | undefined} */
    let gl;
    let frames = 0;
    /** @type {Promise<void>} */
    const done = new Promise(resolve => finish = resolve);
    session.addEventListener('end', () => { ended = true; finish(); }, {once:true});
    try {
        /** @type {GPUBinding | undefined} */
        let binding;
        /** @type {XRLayer} */
        let layer;
        /** @type {GLBinding | null | undefined} */
        let projection;
        let attempts=0;
        function useBaseLayer() {
            const next=new XRWebGLLayer(session,/** @type {XRWebGLContext} */ (gl),{alpha:false, antialias:false, framebufferScaleFactor:.78});
            session.updateRenderState({...clip,baseLayer:next});
            presenter?.dispose();
            projection=null;
            layer=next;
            presenter=canvasPresenter(/** @type {XRWebGLContext} */ (gl),canvas);
            reportXR('base-layer',[layer.framebufferWidth,layer.framebufferHeight]);
        }
        const clip = {depthNear:.04,depthFar:100};
        if (gpu) {
            binding = new XRGPUBinding(session, /** @type {GPUDevice} */ (scene.xr_device()));
            layer = binding.createProjectionLayer({
                colorFormat:/** @type {GPUTextureFormat} */ (scene.xr_format()), depthStencilFormat:'depth32float',
                textureUsage:GPUTextureUsage.RENDER_ATTACHMENT, scaleFactor:.78
            });
            session.updateRenderState({...clip,layers:[layer]});
        } else {
            gl = /** @type {XRWebGLContext | null} */ (document.createElement('canvas').getContext('webgl2', {
                xrCompatible:true, alpha:false, antialias:false, depth:false
            }));
            if (!gl) throw new Error('WebGL 2 pro WebXR není dostupné.');
            await gl.makeXRCompatible();
            if (ended) return;
            if (typeof globalThis.XRWebGLBinding==='function' && session.renderState && 'layers' in session.renderState) {
                try {
                    const api=new XRWebGLBinding(session,gl);
                    const next=api.createProjectionLayer({
                        textureType:'texture',colorFormat:gl.RGBA,depthFormat:0,scaleFactor:.78
                    });
                    session.updateRenderState({...clip,layers:[next]});
                    presenter=canvasPresenter(gl,canvas,api);
                    projection=api;
                    layer=next;
                    reportXR('projection-layer',[layer.textureWidth,layer.textureHeight]);
                } catch (error) { reportXR('projection-error',error); }
            }
            if (!projection) useBaseLayer();
        }
        reportXR('layer',gpu ? 'gpu' : projection ? 'projection' : 'base');
        const space = await session.requestReferenceSpace('local-floor').catch(async () => {
            const local = await session.requestReferenceSpace('local');
            return local.getOffsetReferenceSpace(new XRRigidTransform({y:-1.6}));
        });
        if (ended) return;
        const poses = new Float32Array(230), controls = new Float32Array(10);
        reportXR('space',session.visibilityState);
        let last = 0;
        function armWatchdog(){
            clearTimeout(watchdog);
            if (!frames && session.visibilityState !== 'hidden') {
                watchdog=setTimeout(()=>{
                    failure=new Error('WebXR neposlalo první obraz.');
                    finish();
                }, 8000);
            }
        }
        armWatchdog();
        scene.xr_active(true);
        active = true;
        space.addEventListener('reset', () => { if (!ended) scene.xr_recenter(); });
        session.addEventListener('visibilitychange', () => {
            if (!ended) {
                last = 0; scene.xr_interrupt();
                reportXR('visibility',session.visibilityState);
                armWatchdog();
            }
        });
        /** @param {number} time @param {XRFrame} frame */
        function tick(time, frame) {
            if (ended) return;
            try {
                // A render state update is applied at a frame boundary. Never draw
                // to an inactive framebuffer during the transition.
                if (!gpu && session.renderState && (projection ?
                    !session.renderState.layers?.includes(layer) : session.renderState.baseLayer !== layer)) {
                    session.requestAnimationFrame(tick);
                    return;
                }
                // Quest can start visible-blurred while the shell still has input
                // focus. Submit both eyes then, but keep the cue disarmed.
                const pose = session.visibilityState !== 'hidden' && frame.getViewerPose(space);
                if (pose) {
                    const focused = !session.visibilityState || session.visibilityState === 'visible';
                    const dt = last ? (time-last)/1000 : 1/90;
                    if (focused) {
                        readInputs(frame, space, pose.transform, poses, controls);
                        last = time;
                    } else {
                        poses.fill(0); poses.set(pose.transform.matrix);
                        controls.fill(0);
                        last = 0;
                    }
                    try {
                        scene.xr_step(focused ? dt : 0, controls[9] ? poses : poses.subarray(0,80), controls);
                        renderStereo(scene, pose, layer, binding, presenter);
                    } finally { scene.xr_finish(); }
                    if (++frames === 1) {
                        clearTimeout(watchdog);
                        reportXR('first-frame',scene.backend()+' '+pose.views.length+' '+session.visibilityState);
                    } else if (frames === 90 || frames === 450 || frames % 1800 === 0) {
                        reportXR('frames',frames);
                    }
                    for (let i=0; i<3; i++) {
                        const strength = scene.impact(i);
                        impact(i,strength);
                        if (!i && strength > 0) {
                            for (const source of session.inputSources) {
                                if (source.handedness !== 'right') continue;
                                const motor = source.gamepad?.hapticActuators?.[0];
                                motor?.pulse?.(Math.min(1,.17+strength*.14),35)?.catch(()=>{});
                            }
                        }
                    }
                } else if (last) {
                    last = 0;
                    scene.xr_interrupt();
                }
                session.requestAnimationFrame(tick);
            } catch (error) {
                if (!frames && error instanceof PresentationError && attempts++<6) {
                    reportXR('retry '+attempts,error.message);
                    try {
                        if (projection && attempts===3) useBaseLayer();
                        scene.xr_interrupt();
                        last=0;
                        session.requestAnimationFrame(tick);
                        return;
                    } catch (retryError) { error=retryError; }
                }
                failure = error; finish();
            }
        }
        session.requestAnimationFrame(tick);
        await done;
        if (failure) throw failure;
    } finally {
        clearTimeout(watchdog);
        reportXR('exit',failure || frames);
        if (!ended) await session.end().catch(()=>{});
        presenter?.dispose();
        gl?.getExtension('WEBGL_lose_context')?.loseContext();
        if (active) scene.xr_active(false);
    }
}
