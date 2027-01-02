// @ts-nocheck -- WebXR browser interfaces are not yet part of TypeScript lib.dom.
import {PresentationProfile} from './xr-presentation-profile.js';
const MISSING_POSE = new Float32Array();
const PHYSICS_START_TIMEOUT_MS = 10_000;
const PHYSICS_JOB_TIMEOUT_MS = 1_000;
// Platform adapter only: XR scheduling and canvas transfer. Rust computes views and scene state.
/** Logical tracked person. Scene objects are equipment, never built-in weapons or body meshes. */
export class XRPlayer {
    #engine; #host; #owns; #object; #alive;
    constructor(engine, host, owns, object, alive) {
        this.#engine=engine;this.#host=host;this.#owns=owns;this.#object=object;this.#alive=alive;
    }
    #check(object) {
        if(!this.#alive())throw new Error('WebXR byl ukončen.');
        if(object!==undefined&&object!==null&&!this.#owns(object))throw new Error('Objekt musí patřit tomuto enginu.');
    }
    get state() {
        this.#check();
        const state=JSON.parse(this.#engine.xr_player_state());
        for(const key of ['head','leftHand','rightHand'])state[key]={...state[key],object:state[key].object===null?null:this.#object(state[key].object)};
        return {...state,inventory:state.inventory.map(this.#object)};
    }
    configureLocomotion(options){
        this.#check(options?.marker);
        if(options && !options.marker)throw new Error('Teleport vyžaduje marker cíle.');
        this.#engine.xr_configure_locomotion(JSON.stringify(options?{...options,marker:options.marker.id}:null));return this;
    }
    get head(){return this.state.head;}
    get leftHand(){return this.state.leftHand;}
    get rightHand(){return this.state.rightHand;}
    get inventory(){return this.state.inventory;}
    bindHead(object,options={}){
        this.#check(object);
        const {offset=[0,0,0],anchor='head'}=options;
        if(!['head','feet'].includes(anchor)||offset.length!==3||!offset.every(v=>Number.isFinite(v)&&Math.abs(v)<=10))throw new Error('Neplatné ukotvení panelu.');
        if(options.offset||anchor==='feet')this.#engine.xr_bind_head_offset(object?.id??0xffffffff,...offset,anchor==='feet');
        else this.#engine.xr_bind_head(object?.id??0xffffffff);
        return this;
    }
    addItem(object){this.#check(object);if(!object)throw new Error('Chybí objekt.');this.#engine.xr_add_item(object.id);return this;}
    removeItem(object){
        this.#check(object);if(!object)throw new Error('Chybí objekt.');
        const state=this.state;
        for(const [hand,key] of [['left','leftHand'],['right','rightHand']])if(state[key].object?.id===object.id)this.equip(hand,null);
        this.#engine.xr_remove_item(object.id);return this;
    }
    equip(hand,object,options={}){this.#check(object);this.#host.bindController(hand,object,options);return this;}
    bindPetHand(hand,object){
        this.#check(object);
        const index=hand==='left'?0:hand==='right'?1:-1;
        if(index<0)throw new Error('Neplatná ruka.');
        this.#engine.xr_bind_pet_hand(index,object?.id??0xffffffff);return this;
    }
    unequip(hand){return this.equip(hand,null);}
}

export class WebXRHost extends EventTarget {
    #simulationHandler=null;
    #simulationReset=false;
    #simulationSample=new Float32Array(88);
    setSimulationFrameHandler(handler) {
        if(handler!==null&&typeof handler!=='function')throw new TypeError('Invalid simulation frame handler');
        this.#simulationHandler=handler;
    }
    pulseHaptics(strengths) {
        for(let i=0;i<2;i++) {
            const value=Math.max(0,Math.min(1,Number(strengths[i])||0));
            if(value>0)void this.#sources[i]?.gamepad?.hapticActuators?.[0]?.pulse?.(value,20)?.catch?.(()=>{});
        }
    }
    #gpuErrorDevice=null;
    #onGpuError=event=>this.dispatchEvent(new CustomEvent('gpuerror',{detail:{message:event.error.message,type:event.error.constructor.name}}));
    #player;
    get player(){return this.#player;}
    #engine; #canvas; #session = null; #pending = false; #disposed = false;
    #physicsAssets;
    #physicsTransport = null;
    /** @type {import('./engine.d.ts').WebXRHost['physicsWorkerStatus']} */
    #physicsState = {status:'disabled', jobsSent:0, jobsCompleted:0};
    get physicsWorkerStatus(){return {...this.#physicsState};}
    #gpuBinding = null; #gpuLayer = null; #gpuSessionUnavailable = false;
    #sharedGl = false;
    #sceneFoveationBinding = null;
    #sceneFoveationState = {status:'disabled'};
    get sceneFoveation(){return this.#sceneFoveationBinding?this.#engine.xr_scene_foveation_stats():{...this.#sceneFoveationState};}
    setSceneFoveation(level){
        if(!Number.isFinite(level)||level<0||level>1)throw new RangeError('Scene foveation must be between 0 and 1.');
        if(!this.#session||!this.#sceneFoveationBinding)throw new Error('Scene texture foveation is not available in this session.');
        this.#engine.xr_set_scene_foveation(this.#sceneFoveationBinding,level);
    }
    #profile = null; #lastProfile = null; #presentation = 'canvas-transfer';
    get presentationProfile(){return this.#profile?.snapshot()??this.#lastProfile;}
    /** @returns {'canvas-transfer'|'shared-framebuffer'|'webgpu'} */
    get presentationMode(){return this.#gpuBinding?'webgpu':this.#presentation;}
    #onGlLost = event => {
        event.preventDefault();
        if(!this.#session)return;
        this.lastError=new Error(this.#sharedGl?'Renderer WebGL context lost; dispose/reinitialize the engine before retrying XR.':'XR WebGL context lost.');
        void this.#session.end().catch(()=>{});this.#cleanup();this.dispatchEvent(new Event('error'));
    };
    #gl; #program; #textures = []; #vao; #frame = null; #size; #previous = null;
    #pressed = [null, null];
    #sources = [null, null];
    #space = null;
    #trackingActive = false;
    #roundEnded = false;
    #button = null;
    #buttonPoints = [undefined, undefined];
    #controllerObjects = [null, null];
    #bladePoses = [null, null];
    #buttonTouch = [false, false];
    #haptics = [false, false];
    #contactActive = [false, false];
    #resetInputs = () => {
        if(this.#simulationHandler)this.#simulationReset=true;
        this.#engine.xr_cancel_locomotion?.();
        this.#pressed = [null, null];
        this.#bladePoses = [null, null];
        this.#buttonTouch = [false, false];
        this.#buttonPoints = [undefined, undefined];
        this.#sources = [null, null];
        this.#contactActive = [false, false];
        if (this.#session && this.#trackingActive && !this.#disposed) {
            this.#engine.xr_update_head(new Float32Array());
            for (let index=0; index<2; index++) this.#engine.xr_update_controller(index,new Float32Array(),false);
        }
    };
    #visibilityChanged = () => { this.#previous = null; this.#resetInputs(); };
    #requireTrigger = [true, true];
    #owns; #object;
    #onEnd = () => this.#cleanup();
    /** @param {any} engine @param {HTMLCanvasElement} canvas
     * @param {(object: object) => boolean} owns @param {(id: number) => any} object
     * @param {{module?:WebAssembly.Module,bindingsUrl:URL,wasmUrl:URL}} [physicsAssets] */
    constructor(engine, canvas, owns = () => false, object = id => id, physicsAssets) {
        super();
        this.#engine = engine;
        this.#canvas = canvas;
        this.#owns = owns;
        this.#object = object;
        this.#physicsAssets = physicsAssets;
        this.#player = new XRPlayer(engine, this, owns, object, () => !this.#disposed);
    }
    bindController(hand, object, {cutting = false, requireTrigger = true, haptics = false} = {}) {
        if (this.#disposed) throw new Error('WebXR byl ukončen.');
        const index = hand === 'left' ? 0 : hand === 'right' ? 1 : -1;
        if (index < 0 || (object !== null && !this.#owns(object))) throw new Error('Ovladač vyžaduje left/right a objekt tohoto enginu.');
        this.#engine.xr_bind_controller(index, object === null ? 0xffffffff : object.id, cutting);
        this.#requireTrigger[index] = requireTrigger;
        this.#controllerObjects[index] = object;
        this.#haptics[index] = !!object && haptics;
        this.#contactActive[index] = false;
        this.#bladePoses[index] = null;
        this.#buttonTouch[index] = false;
    }
    bindButton(object) {
        if (this.#disposed || (object !== null && !this.#owns(object))) throw new Error('Tlačítko musí patřit tomuto enginu.');
        this.#button = object;
        this.#bladePoses = [null, null];
        this.#buttonTouch = [false, false];
        this.#buttonPoints = [undefined, undefined];
    }
    #locomotionSource=null;
    #updateLocomotion(session, frame, space, pose, tracked, dt) {
        if(!this.#engine.xr_update_locomotion)return;
        const sources=[...(session.inputSources??[])];
        const left=sources.find(s=>s.handedness==='left'&&s.gamepad?.mapping==='xr-standard');
        const right=sources.find(s=>s.handedness==='right'&&s.gamepad?.mapping==='xr-standard');
        const changed=right!==this.#locomotionSource;this.#locomotionSource=right;
        const leftPose=tracked&&left?.gripSpace?frame.getPose(left.gripSpace,space):null;
        const ray=tracked&&right?.targetRaySpace?frame.getPose(right.targetRaySpace,space):null;
        this.#engine.rim_xr_buttons?.(!!ray&&!!right?.gamepad?.buttons[0]?.pressed,!!ray&&!!right?.gamepad?.buttons[4]?.pressed);
        const axes=source=>source?.gamepad?.axes??[];
        const l=leftPose?axes(left):[],r=ray?axes(right):[];
        // xr-standard thumbstick uses axes 2/3; two-axis generic sticks use 0/1.
        this.#engine.xr_update_locomotion(tracked?pose.transform.matrix:new Float32Array(),ray?ray.transform.matrix:new Float32Array(),
            [l[l.length>=4?2:0]??0,l[l.length>=4?3:1]??0,r[r.length>=4?2:0]??0],
            !!ray&&!!right.gamepad.buttons[4]?.pressed,changed||!!right?.gamepad?.buttons[5]?.pressed,dt);
    }
    #combatControls = new Float32Array(11);
    #updateTrackedCombat(session, frame, space, head, dt) {
        const sources = [...(session.inputSources ?? [])];
        const hands = ['left', 'right'].map((hand, index) => {
            const source = sources.find(s => s.handedness === hand && s.gamepad?.mapping === 'xr-standard');
            // Treat a replacement as a break in tracking, including all button holds.
            const tracked = !!head && source === this.#sources[index];
            const locate = inputSpace => {
                const pose = tracked && inputSpace ? frame.getPose(inputSpace, space) : null;
                return pose?.emulatedPosition ? null : pose;
            };
            return {source, tracked, grip: locate(source?.gripSpace), ray: locate(source?.targetRaySpace)};
        });
        const [left, right] = hands;
        const axes = ({source, grip}) => grip ? source.gamepad.axes : [];
        const leftAxes = axes(left), rightAxes = axes(right);
        const lx = leftAxes.length >= 4 ? 2 : 0;
        const rx = rightAxes.length >= 4 ? 2 : 0;
        const button = ({source, grip}, index) => grip ? source.gamepad.buttons[index] : undefined;
        const digital = (hand, index) => {
            const value = button(hand, index);
            return value ? Number(value.pressed) : -1;
        };
        const controls = this.#combatControls;
        controls[0] = leftAxes[lx] ?? 0;
        controls[1] = leftAxes[lx + 1] ?? 0;
        controls[2] = rightAxes[rx] ?? 0;
        // Preserve the grip switch through a brief pose-only gap. Rust can
        // release an existing line without either grip or ray coordinates.
        const squeeze = ({source, tracked}) => tracked ? source?.gamepad.buttons[1]?.value ?? -1 : -1;
        controls[3] = squeeze(left);
        controls[4] = squeeze(right);
        controls[5] = button(left, 0)?.value ?? -1;
        controls[6] = button(right, 0)?.value ?? -1;
        controls[7] = digital(right, 3);
        controls[8] = digital(right, 4);
        controls[9] = digital(right, 5);
        controls[10] = digital(left, 4);
        const matrix = pose => pose?.transform.matrix ?? MISSING_POSE;
        this.#engine.rim_update_tracked_xr(matrix(head), matrix(left.grip), matrix(right.grip),
            matrix(left.ray), matrix(right.ray), controls, dt);
        this.#sendPhysicsJob();
        return hands;
    }
    #updatePhysicsWorker(session, trackedCombat) {
        if (!trackedCombat) {
            if (this.#physicsTransport) this.#stopPhysicsWorker();
            return;
        }
        if (this.#physicsState.status !== 'disabled') return;
        if (!this.#physicsAssets || typeof Worker !== 'function' ||
            !this.#engine.rim_physics_start || !this.#engine.rim_physics_take ||
            !this.#engine.rim_physics_accept || !this.#engine.rim_physics_stop) {
            this.#stopPhysicsWorker('Tracked RIM physics worker is unavailable');
            return;
        }
        const {module, bindingsUrl, wasmUrl} = this.#physicsAssets;
        try {
            const url = new URL('./xr-physics-worker.js', import.meta.url);
            url.search = bindingsUrl.search;
            const worker = new Worker(url, {type:'module', name:'rim-xr-physics'});
            const transport = {worker, pendingId:null, timeout:null};
            this.#physicsTransport = transport;
            this.#physicsState.status = 'starting';
            const isCurrent = () => this.#session === session && this.#physicsTransport === transport;
            const fail = error => {
                if (isCurrent()) this.#stopPhysicsWorker(error);
            };
            worker.onerror = event => {
                event.preventDefault();
                fail(event.message || 'Tracked RIM physics worker crashed');
            };
            worker.onmessageerror = () => fail('Could not read the tracked RIM physics worker message');
            worker.onmessage = ({data}) => {
                if (!isCurrent()) return;
                try {
                    if (data?.kind === 'error') throw new Error(data.error);
                    if (!this.#engine.rim_tracked_xr_enabled()) {
                        this.#stopPhysicsWorker();
                    } else if (data?.kind === 'ready' && this.#physicsState.status === 'starting') {
                        clearTimeout(transport.timeout);
                        this.#engine.rim_physics_start();
                        this.#physicsState.status = 'ready';
                    } else if (data?.kind === 'result' && transport.pendingId !== null &&
                        data.id === transport.pendingId && data.bytes instanceof Uint8Array && data.bytes.length) {
                        clearTimeout(transport.timeout);
                        this.#engine.rim_physics_accept(data.bytes);
                        transport.pendingId = null;
                        this.#physicsState.jobsCompleted++;
                    } else {
                        throw new Error('Invalid tracked RIM physics worker response');
                    }
                } catch (error) {
                    fail(error?.message ?? String(error));
                }
            };
            transport.timeout = setTimeout(() => fail('Tracked RIM physics worker startup timed out'), PHYSICS_START_TIMEOUT_MS);
            const init = {kind:'init', bindingsUrl:bindingsUrl.href, wasmUrl:wasmUrl.href};
            try {
                worker.postMessage({...init, module});
            } catch (error) {
                if (!module || error?.name !== 'DataCloneError') throw error;
                worker.postMessage(init);
            }
        } catch (error) {
            this.#stopPhysicsWorker(error?.message ?? String(error));
        }
    }
    #sendPhysicsJob() {
        const transport = this.#physicsTransport;
        if (!transport || this.#physicsState.status !== 'ready' || transport.pendingId !== null) return;
        try {
            const bytes = this.#engine.rim_physics_take();
            if (!bytes.length) return;
            const id = this.#physicsState.jobsSent + 1;
            transport.pendingId = id;
            transport.worker.postMessage({kind:'solve', id, bytes}, [bytes.buffer]);
            this.#physicsState.jobsSent = id;
            transport.timeout = setTimeout(() => {
                if (this.#physicsTransport === transport && transport.pendingId === id) {
                    this.#stopPhysicsWorker('Tracked RIM physics worker job timed out');
                }
            }, PHYSICS_JOB_TIMEOUT_MS);
        } catch (error) {
            this.#stopPhysicsWorker(error?.message ?? String(error));
        }
    }
    #stopPhysicsWorker(error) {
        const transport = this.#physicsTransport;
        this.#physicsTransport = null;
        if (transport) {
            clearTimeout(transport.timeout);
            transport.worker.terminate();
            try { this.#engine.rim_physics_stop(); }
            catch { /* The owning WASM instance may already be disposed. */ }
        }
        this.#physicsState.status = error ? 'fallback' : 'disabled';
        if (error) this.#physicsState.error = error;
    }
    #updateControllers(session, frame, space, tracking, sample=null, combat=null) {
        const sources = combat ? [] : [...(session.inputSources ?? [])];
        for (let index = 0; index < 2; index++) {
            const hand = index === 0 ? 'left' : 'right';
            const source = combat ? combat[index].source : sources.find(source => source.handedness === hand && source.gripSpace);
            if (source !== this.#sources[index]) {
                this.#engine.xr_update_controller(index,new Float32Array(),false);
                this.#pressed[index] = null;
                this.#bladePoses[index] = null;
                this.#buttonTouch[index] = false;
                this.#sources[index] = source;
                this.#contactActive[index] = false;
            }
            const pose = combat ? combat[index].grip : tracking && source ? frame.getPose(source.gripSpace, space) : null;
            if(sample&&source) {
                if(pose){sample[1]|=index===0?2:4;sample.set(pose.transform.matrix,index===0?24:40);}
                const aim=combat?combat[index].ray:tracking&&source.targetRaySpace?frame.getPose(source.targetRaySpace,space):null;
                if(aim){sample[1]|=index===0?8:16;sample.set(aim.transform.matrix,index===0?56:72);}
                if(pose&&source.gamepad?.buttons?.[0]?.pressed)sample[2]|=1<<index;
                if(index===1&&pose&&source.gamepad?.buttons?.[4]?.pressed)sample[3]|=1;
                if(index===0&&pose&&source.gamepad?.buttons?.[5]?.pressed)sample[7]=1;
                const axes=source.gamepad?.axes??[];
                if(index===0){sample[4]=axes[axes.length>=4?2:0]??0;sample[5]=axes[axes.length>=4?3:1]??0;}
                else sample[6]=axes[axes.length>=4?2:0]??0;
            }
            const pressed = !!pose && !!source.gamepad?.buttons[0]?.pressed;
            const report = JSON.parse(this.#engine.xr_update_controller(index, pose ? pose.transform.matrix : new Float32Array(), !!pose && (pressed || !this.#requireTrigger[index])));
            const contact = !!pose && report.bladeContacts > 0;
            if (pose && this.#haptics[index]) {
                if (report.spriteHits?.length) this.#pulse(source, 0.6, 35);
                else if (report.removed.length) this.#pulse(source, 0.45, 35);
                else if (contact && !this.#contactActive[index]) this.#pulse(source, 0.2, 20);
            }
            this.#contactActive[index] = contact;
            if (report.removed.length || report.spriteHits?.length) this.dispatchEvent(new CustomEvent('cut', {detail: {...report, pieces: report.pieces.map(this.#object), handedness: hand}}));
            let point = null;
            if (this.#button && pose && source?.targetRaySpace) {
                const ray = combat ? combat[index].ray : frame.getPose(source.targetRaySpace, space);
                if (ray) {
                    const hit = this.#engine.xr_panel_hit(this.#button.id, ray.transform.matrix);
                    if (hit.length === 3) point = Array.from(hit);
                }
            }
            if (this.#button) {
                const previous=this.#buttonPoints[index];
                if (point===null ? previous!==null : !previous || point.some((v,i)=>v!==previous[i])) {
                    this.#buttonPoints[index]=point;
                    this.dispatchEvent(new CustomEvent('buttonhover', {detail: {handedness: hand, point}}));
                }
            }
            if (pressed && this.#pressed[index] === false) this.dispatchEvent(new CustomEvent('select', {detail: {handedness: hand, target: point ? this.#button : null}}));
            const tool = this.#controllerObjects[index];
            if (this.#button && tool && pose) {
                const hit = this.#engine.xr_panel_blade_hit(this.#button.id, tool.id,
                    this.#bladePoses[index] ?? new Float32Array(), pose.transform.matrix);
                const strikes = hit[0] === 1, touches = hit[1] === 1;
                if (strikes && !this.#buttonTouch[index]) this.dispatchEvent(new CustomEvent('buttonpress', {
                    detail: {handedness: hand, target: this.#button}
                }));
                this.#buttonTouch[index] = strikes || touches;
                this.#bladePoses[index] = new Float32Array(pose.transform.matrix);
            } else {
                this.#bladePoses[index] = null;
                this.#buttonTouch[index] = false;
            }
            this.#pressed[index] = pose ? pressed : null;
        }
    }
    #pulse(source, intensity, milliseconds) {
        const actuator = source?.gamepad?.hapticActuators?.[0] ?? source?.gamepad?.vibrationActuator;
        if (typeof actuator?.pulse !== 'function') return;
        try { Promise.resolve(actuator.pulse(intensity, milliseconds)).catch(() => {}); }
        catch { /* Haptics are optional platform feedback. */ }
    }
    get isPresenting() { return this.#session !== null; }
    get roundState() { return JSON.parse(this.#engine.xr_round_state()); }
    /** Bind a Rust-owned spatial triple display; no JS animation or score state.
     * @param {import('./engine.d.ts').ComboDisplayOptions} options */
    configureComboDisplay({timerPanel,scorePanel,awardPanels,stackScorePanel=undefined,stockScorePanels=undefined,...options}) {
        if(this.#disposed||!this.#owns(timerPanel)||!this.#owns(scorePanel)||!Array.isArray(awardPanels)||awardPanels.length!==3||awardPanels.some(panel=>!this.#owns(panel))||(stackScorePanel!==undefined&&!this.#owns(stackScorePanel))||(stockScorePanels!==undefined&&(!Array.isArray(stockScorePanels)||stockScorePanels.length!==2||stockScorePanels.some(panel=>!this.#owns(panel)))))
            throw new Error('Panely combo ukazatele musí patřit tomuto enginu.');
        if(!this.#engine.configure_combo_display(JSON.stringify({...options,timerPanel:timerPanel.id,scorePanel:scorePanel.id,awardPanels:awardPanels.map(panel=>panel.id),...(stackScorePanel?{stackScorePanel:stackScorePanel.id}:{}),...(stockScorePanels?{stockScorePanels:stockScorePanels.map(panel=>panel.id)}:{})})))
            throw new Error('Rust odmítl nastavení combo ukazatele.');
    }
    /** Bank one Rust-owned chain and release its fruit-kind slot. */
    bankChain(hand) {
        if (this.#disposed || !this.#session) throw new Error('Ulozeni serie vyzaduje aktivni VR.');
        if (hand !== 'left' && hand !== 'right') throw new Error('Zasobnik vyzaduje left nebo right.');
        return this.#engine.xr_bank_chain(hand === 'left' ? 0 : 1);
    }
    clearComboDisplay() {
        if(this.#disposed)throw new Error('WebXR byl ukončen.');
        this.#engine.clear_combo_display();
    }
    get comboDisplayState() {
        if(this.#disposed)throw new Error('WebXR byl ukončen.');
        return JSON.parse(this.#engine.combo_display_state());
    }

    startRound(seconds = 30) {
        if (this.#disposed || !this.#session) throw new Error('Kolo vyžaduje aktivní VR.');
        this.#engine.xr_start_round(seconds);
        this.#roundEnded = false;
    }
    async isSupported() {
        return !!globalThis.isSecureContext && !!navigator.xr && (this.#engine.renderer_backend() === 'Gl' || (!this.#gpuSessionUnavailable && typeof globalThis.XRGPUBinding === 'function' && this.#engine.xr_gpu_supported())) && await navigator.xr.isSessionSupported('immersive-vr');
    }
    async enter({resolutionScale=.75,depthFar=100,fixedFoveation,targetFrameRate,sceneFoveation=false,webglPresentation='canvas-transfer',presentationDiagnostics=false}={}) {
        if(!['canvas-transfer','shared-framebuffer'].includes(webglPresentation))throw new RangeError('Unknown WebGL XR presentation path.');
        if(typeof presentationDiagnostics!=='boolean')throw new TypeError('presentationDiagnostics must be boolean.');
        if(typeof sceneFoveation!=='boolean')throw new TypeError('sceneFoveation must be boolean.');
        if(targetFrameRate!==undefined&&(!Number.isFinite(targetFrameRate)||targetFrameRate<=0))throw new RangeError('Invalid XR frame rate.');
        if(!Number.isFinite(depthFar)||depthFar<=.05)throw new RangeError('XR depthFar must exceed 0.05 m.');
        if(!Number.isFinite(resolutionScale)||resolutionScale<.5||resolutionScale>1.5)throw new RangeError('XR resolutionScale must be between 0.5 and 1.5.');
        if(fixedFoveation!==undefined&&(!Number.isFinite(fixedFoveation)||fixedFoveation<0||fixedFoveation>1))throw new RangeError('XR fixedFoveation must be between 0 and 1.');
        if (this.#disposed) throw new Error('WebXR byl ukončen.');
        if (this.#pending || this.#session) throw new Error('WebXR již běží nebo se spouští.');
        if (!globalThis.isSecureContext) throw new Error('WebXR potřebuje důvěryhodné HTTPS nebo localhost přes ADB.');
        if (!navigator.xr) throw new Error('Tento prohlížeč nemá WebXR. Otevřete stránku v Meta Quest Browser.');
        const gpu = this.#engine.renderer_backend() === 'BrowserWebGpu';
        if(sceneFoveation&&(gpu||webglPresentation!=='shared-framebuffer'))throw new Error('Scene texture foveation requires opt-in shared WebGL presentation.');
        if(gpu&&(webglPresentation!=='canvas-transfer'||presentationDiagnostics))throw new Error('WebGL presentation controls require the WebGL backend.');
        this.#lastProfile=null;this.#sharedGl=false;this.#presentation='canvas-transfer';
        if (gpu && typeof globalThis.XRGPUBinding !== 'function') throw new Error('Prohlížeč nemá WebGPU pro WebXR (XRGPUBinding). Použijte odkaz WebGL.');
        if (gpu && this.#gpuSessionUnavailable) throw new Error('Tento prohlížeč odmítl WebGPU ve VR. Aktualizujte Meta Quest Browser, nebo použijte odkaz WebGL / WebXR.');
        if (gpu && !this.#engine.xr_gpu_supported()) throw new Error('WebGPU XR vyžaduje kompatibilní adaptér. Použijte WebGL.');
        this.lastError = undefined;
        this.#physicsState = {status:'disabled', jobsSent:0, jobsCompleted:0};
        this.#pending = true;
        let session;
        try {
            // Request immediately in the click gesture, before any asynchronous support probe.
            try {
                session = await navigator.xr.requestSession('immersive-vr', { optionalFeatures: ['local-floor'], ...(gpu ? {requiredFeatures:['webgpu']} : {}) });
            } catch (error) {
                if (gpu && error?.name === 'NotSupportedError') {
                    this.#gpuSessionUnavailable = true;
                    throw Object.assign(new Error('WebGPU náhled funguje, ale tento prohlížeč nepovoluje WebGPU ve VR. Aktualizujte Meta Quest Browser, nebo použijte odkaz WebGL / WebXR.', {cause:error}), {name:'NotSupportedError'});
                }
                throw error;
            }
            if (this.#disposed) throw new Error('Spuštění WebXR bylo zrušeno.');
            this.#session = session;
            session.addEventListener('end', this.#onEnd);
            this.#size = [this.#canvas.width, this.#canvas.height];
            let gl = null, layer = null;
            let sceneFoveationState=/** @type {{status:string,error?:string}} */({status:sceneFoveation?'unavailable':'disabled'});
            if (gpu) {
                const device=this.#engine.xr_gpu_device();
                if(this.#gpuErrorDevice!==device){
                    this.#gpuErrorDevice?.removeEventListener('uncapturederror',this.#onGpuError);
                    this.#gpuErrorDevice=device;
                    device.addEventListener('uncapturederror',this.#onGpuError);
                    const owner=new WeakRef(this);
                    void device.lost.then(info=>{
                        const host=owner.deref();
                        if(host&&!host.#disposed&&host.#gpuErrorDevice===device&&info.reason!=='destroyed')host.dispatchEvent(new CustomEvent('gpulost',{detail:{message:info.message,reason:info.reason}}));
                    });
                }
                this.#gpuBinding = new XRGPUBinding(session, device);
                this.#gpuLayer = this.#gpuBinding.createProjectionLayer({
                    colorFormat:this.#engine.xr_gpu_color_format(), depthStencilFormat:'depth32float', textureUsage:GPUTextureUsage.RENDER_ATTACHMENT, scaleFactor:resolutionScale,
                });
                if(fixedFoveation!==undefined&&typeof this.#gpuLayer.fixedFoveation==='number')this.#gpuLayer.fixedFoveation=fixedFoveation;
                session.updateRenderState({layers:[this.#gpuLayer],depthNear:0.05,depthFar});
            } else {
                const sceneFoveationAvailable=typeof globalThis.XRWebGLBinding==='function'&&typeof globalThis.XRWebGLBinding.prototype.foveateBoundTexture==='function';
                if(webglPresentation==='shared-framebuffer'&&sceneFoveation&&!sceneFoveationAvailable) {
                    this.dispatchEvent(new CustomEvent('presentationfallback',{detail:{requested:webglPresentation,selected:'canvas-transfer',reason:'Scene texture foveation API unavailable'}}));
                }
                if(webglPresentation==='shared-framebuffer'&&(!sceneFoveation||sceneFoveationAvailable)) {
                    try {
                        if(!this.#engine.xr_gl_context||!this.#engine.xr_render_gl_eye||!this.#engine.xr_present_gl_frame)throw new Error('Pinned renderer does not expose WebGL XR framebuffer interop.');
                        gl=this.#engine.xr_gl_context();this.#sharedGl=true;this.#presentation='shared-framebuffer';
                    } catch(error) {
                        this.dispatchEvent(new CustomEvent('presentationfallback',{detail:{requested:webglPresentation,selected:'canvas-transfer',reason:String(error)}}));
                    }
                }
                if(!gl){const canvas = document.createElement('canvas');gl = canvas.getContext('webgl2', { xrCompatible: true, alpha: false, antialias: false });}
                if (!gl) throw new Error('WebGL2 není dostupné.');
                this.#gl = gl;
                gl.canvas?.addEventListener('webglcontextlost',this.#onGlLost);
                await gl.makeXRCompatible();
                if (this.#disposed || this.#session !== session) throw new Error('Spuštění WebXR bylo zrušeno.');
                layer = new XRWebGLLayer(session, gl, { alpha: false, depth: false, antialias: false, framebufferScaleFactor: resolutionScale });
                if(fixedFoveation!==undefined&&typeof layer.fixedFoveation==='number')layer.fixedFoveation=fixedFoveation;
                if(this.#sharedGl&&(layer.antialias!==false||gl.getContextAttributes?.()?.antialias!==false||gl.isContextLost()))throw new Error('Shared WebGL XR requires a live single-sampled context and layer.');
                session.updateRenderState({ baseLayer: layer, depthNear: 0.05, depthFar });
                if(sceneFoveation&&this.#sharedGl) {
                    try {
                        const Binding=globalThis.XRWebGLBinding;
                        if(typeof Binding==='function'&&typeof Binding.prototype.foveateBoundTexture==='function') {
                            const binding=new Binding(session,gl);
                            this.#engine.xr_set_scene_foveation(binding,fixedFoveation??1);
                            this.#sceneFoveationBinding=binding;
                            sceneFoveationState={status:'configured'};
                        }
                    } catch(error) {
                        sceneFoveationState={status:'setup-failed',error:String(error)};
                    }
                }
            }
            this.#sceneFoveationState=sceneFoveationState;
            let space;
            try { space = await session.requestReferenceSpace('local-floor'); }
            catch {
                const local = await session.requestReferenceSpace('local');
                space = local.getOffsetReferenceSpace(new XRRigidTransform({ y: -1.6 }));
            }
            if (this.#disposed || this.#session !== session) throw new Error('Spuštění WebXR bylo zrušeno.');
            this.#space = space;
            space.addEventListener?.('reset',this.#resetInputs);
            session.addEventListener('visibilitychange',this.#visibilityChanged);
            if (!gpu && !this.#sharedGl) this.#createBlit();
            if (!gpu && presentationDiagnostics) this.#profile=new PresentationProfile({rendererGl:this.#canvas.getContext('webgl2'),xrGl:gl});
            this.#engine.xr_set_presenting(true);
            this.#trackingActive = true;
            let firstFrame = true, acquisitionMisses = 0;
            // A hint, never a condition for entering VR. Other games keep the system rate.
            if(targetFrameRate && session.frameRate!==targetFrameRate &&
                session.supportedFrameRates?.includes(targetFrameRate) && session.updateTargetFrameRate){
                try { void session.updateTargetFrameRate(targetFrameRate).catch(()=>{}); }
                catch { /* Runtime may withdraw a rate during session setup. */ }
            }
            // Bounded diagnostics: measure delivered XR cadence and CPU submission,
            // never stall the GPU or confuse CPU time with GPU execution time.
            let warmupFrames=60,perfFrames=0,perfElapsed=0,perfCpu=0,perfReports=0;
            const sessionId=Date.now();
            const runtimeSettings=()=>({
                sessionId,
                resolutionScale,depthFar,
                frameRate:Number.isFinite(session.frameRate)?session.frameRate:null,
                supportedFrameRates:session.supportedFrameRates?Array.from(session.supportedFrameRates):null,
                fixedFoveation:(gpu?this.#gpuLayer:layer)?.fixedFoveation??null,
                sceneFoveation:this.sceneFoveation,
                antialias:gpu?false:layer?.antialias??null,
                layerKind:gpu?'XRProjectionLayer':'XRWebGLLayer',
                ...(!gpu?{presentation:this.#presentation,framebuffer:{width:layer.framebufferWidth,height:layer.framebufferHeight},rendererContextAttributes:this.#canvas.getContext?.('webgl2')?.getContextAttributes?.(),xrContextAttributes:gl.getContextAttributes?.(),sharedContext:gl===this.#canvas.getContext?.('webgl2'),depth:false,eyeTargets:eyeViewports.map(v=>({eye:v.eye,width:v.width,height:v.height,colorFormat:'rgba8unorm-srgb',depthFormat:'depth32float',sampleCount:1,ownership:this.#sharedGl?'renderer-owned per-eye stage':'renderer canvas output'})),drawingBufferColorSpace:gl.drawingBufferColorSpace??null}:{}),
            });
            let eyeViewports=[];
            const frame = (time, xrFrame) => {
                this.#frame = null;
                if (this.#session !== session) return;
                if(session.visibilityState==='hidden'){
                    this.#previous=null;
                    this.#frame=session.requestAnimationFrame(frame);
                    return;
                }
                try {
                    this.#profile?.beginFrame(time);
                    const cpuStart=performance.now();
                    const elapsed=this.#previous===null?0:time-this.#previous;
                    const pose = xrFrame.getViewerPose(space);
                    const firstGpuEyes=firstFrame&&gpu?[]:null;
                    const timeStep = Math.max(0, elapsed / 1000);
                    const tracked = !!pose && (!session.visibilityState || session.visibilityState === 'visible');
                    const trackedCombat = this.#engine.rim_tracked_xr_enabled?.();
                    this.#updatePhysicsWorker(session, trackedCombat);
                    const head = tracked && (!trackedCombat || !pose.emulatedPosition) ? pose : null;
                    const combat = trackedCombat ? this.#updateTrackedCombat(session, xrFrame, space, head, timeStep) : null;
                    if (!combat) this.#updateLocomotion(session, xrFrame, space, pose, tracked, timeStep);
                    this.#engine.xr_begin_frame(timeStep);
                    this.#previous = time;
                    const round = trackedCombat ? null : this.roundState;
                    if (round?.finished && !this.#roundEnded) {
                        this.#roundEnded = true;
                        this.dispatchEvent(new CustomEvent('roundend', {detail: round}));
                    }
                    this.#engine.xr_update_head(head?.transform.matrix ?? MISSING_POSE);
                    const sample=this.#simulationHandler?this.#simulationSample:null;
                    if(sample){sample.fill(0);sample[0]=tracked?elapsed/1000:0;sample[3]=this.#simulationReset?4:0;this.#simulationReset=false;if(tracked){sample[1]=1;sample.set(pose.transform.matrix,8);}}
                    this.#updateControllers(session, xrFrame, space, tracked, sample, combat);
                    if(sample)this.#simulationHandler(sample);
                    this.#engine.xr_prepare_gameplay?.();
                    if (gpu) {
                        const images=[];
                        if (pose) for (const view of pose.views) {
                            let image;
                            try {
                                image=this.#gpuBinding.getViewSubImage(this.#gpuLayer,view);
                            } catch(error) {
                                // Quest can briefly withhold the projection texture on wake.
                                // Discard the whole eye pair. No browser image survives this frame.
                                if(error?.name!=='OperationError'||!/acquire.*projection layer texture/i.test(error.message)||++acquisitionMisses>3)throw error;
                                this.#engine.xr_finish_frame();
                                if(firstFrame)eyeViewports.length=0;
                                // Gameplay already ticked. A zero delta on the next pose
                                // would release the held hooks and cancel button edges.
                                perfFrames=0;perfElapsed=0;perfCpu=0;
                                this.#frame=session.requestAnimationFrame(frame);
                                return;
                            }
                            const viewDescriptor=image.getViewDescriptor();
                            if(firstFrame)eyeViewports.push({eye:view.eye,width:image.viewport.width,height:image.viewport.height});
                            try {
                                const attachments={colorTexture:image.colorTexture,depthStencilTexture:image.depthStencilTexture,
                                    viewDescriptor,viewport:image.viewport,ignoreDepthValues:this.#gpuLayer.ignoreDepthValues===true};
                                this.#engine.xr_render_gpu_eye(view.projectionMatrix,view.transform.matrix,attachments);
                                images.push(attachments);
                                if(firstGpuEyes){
                                    const metadata=texture=>texture ? Object.fromEntries(['width','height','depthOrArrayLayers','mipLevelCount','sampleCount','dimension','format','usage'].map(key=>[key,texture[key]])) : null;
                                    firstGpuEyes.push({eye:view.eye,color:metadata(image.colorTexture),depth:metadata(image.depthStencilTexture),
                                        viewDescriptor:{dimension:viewDescriptor.dimension,baseArrayLayer:viewDescriptor.baseArrayLayer,arrayLayerCount:viewDescriptor.arrayLayerCount},
                                        viewport:{x:image.viewport.x,y:image.viewport.y,width:image.viewport.width,height:image.viewport.height}});
                                }
                            } catch(error) {
                                const metadata=texture=>texture ? Object.fromEntries(['width','height','depthOrArrayLayers','mipLevelCount','sampleCount','dimension','format','usage'].map(key=>[key,texture[key]])) : null;
                                const attachment={eye:view.eye,color:metadata(image.colorTexture),depth:metadata(image.depthStencilTexture),viewDescriptor,
                                    viewport:{x:image.viewport.x,y:image.viewport.y,width:image.viewport.width,height:image.viewport.height}};
                                throw new Error(`${error} · XR attachments: ${JSON.stringify(attachment)}`,{cause:error});
                            }
                        }
                        if(images.length){
                            this.#engine.xr_present_gpu_frame(images);
                            acquisitionMisses=0;
                        }
                    } else if(this.#sharedGl) {
                        const viewports=[];
                        if(pose)for(const [index,view] of pose.views.entries()) {
                            const viewport=layer.getViewport(view);if(!viewport)continue;
                            if(firstFrame)eyeViewports.push({eye:view.eye,x:viewport.x,y:viewport.y,width:viewport.width,height:viewport.height});
                            const render=()=>this.#engine.xr_render_gl_eye(view.projectionMatrix,view.transform.matrix,index,viewport.width,viewport.height);
                            if(this.#profile)this.#profile.scope(`eye.${view.eye}`,gl,render);else render();
                            viewports.push([viewport.x,viewport.y,viewport.width,viewport.height]);
                        }
                        if(viewports.length){
                            const present=()=>this.#engine.xr_present_gl_frame(layer.framebuffer,layer.framebufferWidth,layer.framebufferHeight,viewports);
                            if(this.#profile)this.#profile.scope('present.stereo',gl,present);else present();
                        }
                    } else {
                        gl.bindFramebuffer(gl.FRAMEBUFFER, layer.framebuffer);
                        gl.clearColor(0.1, 0.1, 0.3, 1);
                        gl.clear(gl.COLOR_BUFFER_BIT);
                        if (pose) for (const [index, view] of pose.views.entries()) {
                            const viewport = layer.getViewport(view);
                            if (!viewport) continue;
                            if(firstFrame)eyeViewports.push({eye:view.eye,x:viewport.x,y:viewport.y,width:viewport.width,height:viewport.height});
                            const render=()=>this.#engine.xr_render_eye(view.projectionMatrix, view.transform.matrix, viewport.width, viewport.height);
                            if(this.#profile)this.#profile.scope(`eye.${view.eye}`,this.#canvas.getContext('webgl2'),render);else render();
                            if(this.#profile)this.#profile.scope(`transfer.${view.eye}`,gl,()=>this.#uploadCanvas(index));else this.#uploadCanvas(index);
                            const blit=()=>{
                                gl.viewport(viewport.x, viewport.y, viewport.width, viewport.height);
                                gl.useProgram(this.#program);gl.bindVertexArray(this.#vao);gl.drawArrays(gl.TRIANGLES, 0, 3);
                            };
                            if(this.#profile)this.#profile.scope(`blit.${view.eye}`,gl,blit);else blit();
                        }
                    }
                    this.#engine.xr_finish_frame();
                    // Platform clients may transfer bounded jobs after both eyes.
                    // Document RAF can be suspended throughout immersive sessions.
                    this.dispatchEvent(new Event('frame'));
                    if (firstFrame && pose?.views.length) {
                        firstFrame = false;
                        this.dispatchEvent(new CustomEvent('firstframe',{detail:{...runtimeSettings(),enabledFeatures:Array.from(session.enabledFeatures??[]),
                            ...(gpu?{presentation:'stereo-final-submit-v1',usesDepthValues:this.#gpuBinding.usesDepthValues,ignoreDepthValues:this.#gpuLayer.ignoreDepthValues,fixedFoveation:this.#gpuLayer.fixedFoveation,eyes:firstGpuEyes}:{})}}));
                    }
                    if(tracked&&elapsed>0&&elapsed<250&&perfReports<60){
                        if(warmupFrames>0)warmupFrames--;
                        else {
                            perfFrames++;perfElapsed+=elapsed;perfCpu+=performance.now()-cpuStart;
                            if(perfFrames===180){
                                this.dispatchEvent(new CustomEvent('performance',{detail:{...runtimeSettings(),sample:perfReports+1,frames:perfFrames,fps:1000*perfFrames/perfElapsed,frameMs:perfElapsed/perfFrames,cpuSubmitMs:perfCpu/perfFrames,eyeViewports,
                                    headForward:pose?[-pose.transform.matrix[8],-pose.transform.matrix[9],-pose.transform.matrix[10]]:null}}));
                                perfReports++;perfFrames=0;perfElapsed=0;perfCpu=0;
                            }
                        }
                    }else {perfFrames=0;perfElapsed=0;perfCpu=0;}
                    this.#frame = session.requestAnimationFrame(frame);
                } catch (error) {
                    this.lastError = error;
                    void session.end().catch(() => {});
                    this.#cleanup();
                    this.dispatchEvent(new Event('error'));
                } finally { this.#profile?.endFrame(); }
            };
            this.#frame = session.requestAnimationFrame(frame);
            this.dispatchEvent(new Event('start'));
        } catch (error) {
            if (session) await session.end().catch(() => {});
            this.#cleanup();
            throw error;
        } finally { this.#pending = false; }
    }
    async exit() { if (this.#session) await this.#session.end(); }
    dispose() {
        this.#simulationHandler=null;
        if (this.#disposed) return;
        this.#disposed = true;
        this.#gpuErrorDevice?.removeEventListener('uncapturederror',this.#onGpuError);
        this.#gpuErrorDevice=null;
        void this.exit().catch(() => {});
        this.#cleanup();
    }
    #cleanup() {
        const session = this.#session;
        if (!session) return;
        this.#session = null;
        this.#stopPhysicsWorker();
        this.#trackingActive = false;
        if (this.#frame !== null) session.cancelAnimationFrame(this.#frame);
        session.removeEventListener('end', this.#onEnd);
        session.removeEventListener('visibilitychange',this.#visibilityChanged);
        this.#space?.removeEventListener?.('reset',this.#resetInputs);
        this.#space = null;
        this.#sources = [null,null];
        this.#contactActive = [false, false];
        this.#frame = null;
        this.#previous = null;
        this.#pressed = [null, null];
        this.#bladePoses = [null, null];
        this.#buttonTouch = [false, false];
        this.#buttonPoints = [undefined, undefined];
        this.#profile?.dispose();
        this.#lastProfile=this.#profile?.snapshot()??this.#lastProfile;this.#profile=null;
        this.#gl?.canvas?.removeEventListener('webglcontextlost',this.#onGlLost);
        try {
            this.#engine.xr_set_presenting(false);
            if (this.#size && !this.#gpuBinding) this.#engine.resize(...this.#size);
        } catch { /* Engine disposal can precede an asynchronous session end. */ }
        this.#sceneFoveationBinding=null;
        this.#sceneFoveationState={status:'disabled'};
        if (this.#gl) {
            for (const image of this.#textures) if (image) this.#gl.deleteTexture(image.texture);
            this.#gl.deleteProgram(this.#program);
            this.#gl.deleteVertexArray(this.#vao);
            if(!this.#sharedGl)this.#gl.getExtension('WEBGL_lose_context')?.loseContext();
        }
        this.#gpuLayer?.destroy?.();
        this.#gpuBinding = this.#gpuLayer = null;
        this.#textures = [];
        this.#gl = this.#program = this.#vao = null;
        this.#sharedGl=false;
        this.dispatchEvent(new Event('end'));
    }
    #uploadCanvas(index) {
        const gl = this.#gl;
        let image = this.#textures[index];
        if (!image) {
            image = this.#textures[index] = {texture: gl.createTexture(), width: 0, height: 0};
            gl.bindTexture(gl.TEXTURE_2D, image.texture);
            gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
            gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
            gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
            gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
        } else gl.bindTexture(gl.TEXTURE_2D, image.texture);
        const {width, height} = this.#canvas;
        // Each eye retains its storage even when the viewports have different sizes.
        if (image.width !== width || image.height !== height) {
            gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
            image.width = width; image.height = height;
        }
        // Cross-context canvas upload still has browser synchronization/copy costs; no JS pixel readback.
        gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
        gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, this.#canvas);
    }
    #createBlit() {
        const gl = this.#gl;
        const shader = (type, source) => {
            const shader = gl.createShader(type);
            gl.shaderSource(shader, source); gl.compileShader(shader);
            if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
                const error = gl.getShaderInfoLog(shader); gl.deleteShader(shader); throw new Error(error);
            }
            return shader;
        };
        const vertex = shader(gl.VERTEX_SHADER, `#version 300 es
        out vec2 uv;
        void main(){ vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2)); uv=p; gl_Position=vec4(p*2.-1.,0.,1.); }`);
        const fragment = shader(gl.FRAGMENT_SHADER, `#version 300 es
        precision highp float; in vec2 uv; uniform sampler2D image; out vec4 color;
        void main(){color=texture(image,uv);}`);
        this.#program = gl.createProgram();
        gl.attachShader(this.#program, vertex); gl.attachShader(this.#program, fragment); gl.linkProgram(this.#program);
        gl.deleteShader(vertex); gl.deleteShader(fragment);
        if (!gl.getProgramParameter(this.#program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(this.#program));
        this.#vao = gl.createVertexArray();
    }
}
