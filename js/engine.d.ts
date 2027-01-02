/// <reference lib="esnext.disposable" />
import type * as wasm from "../pkg/webgpu_wasm.js";

export type Vector3 = readonly [number, number, number];
export interface TriangleMeshOptions {
    /** Flat xyz buffer; indexed watertight, outward oriented, non-self-intersecting solid. */
    positions: readonly number[] | Float32Array;
    indices: readonly number[] | Uint32Array;
    color?: Vector3;
    /** Flat RGB per triangle. Omit for uniform color. */
    triangleColors?: readonly number[] | Float32Array;
    /** Area-weighted shared-vertex skin normals; newly cut caps remain flat. Default false. */
    smooth?: boolean;
}
/** Shared topology; variants contain flat RGB per triangle in identical order.
 * Bright neon seam colors (max RGB >= .25) must match in every variant. */
export interface MeshVariantsOptions {
    positions: readonly number[] | Float32Array;
    indices: readonly number[] | Uint32Array;
    variants: readonly (readonly number[] | Float32Array)[];
    smooth?: boolean;
}
export class MeshVariants {
    private constructor();
    readonly id: number;
    createInstance(variant?: number): SceneObject;
    /** Releases the handle; live instances keep their resources until removed. */
    remove(): void;
}
/** Portable baked glyph schema generated from authorized TTF/OTF sources. */
export interface MeshFontData {
    font: string;
    depth: number;
    license?: string;
    author?: string;
    source?: string;
    glyphs: Record<string,{advance:number;positions:number[];indices:number[];front:number[]}>;
}
export interface Text3DLayout {
    size?: number;
    maxWidth?: number|null;
    align?: 'left'|'center'|'right';
    letterSpacing?: number;
    color?: Vector3;
    sideIntensity?: number;
}
export interface Text3DOptions extends Text3DLayout {position?: Vector3}
export interface Font3DInfo {
    name:string;characters:string;depth:number;license:string;registered:boolean;
    cachedGlyphs:number;liveTexts:number;liveGlyphs:number;
}
export interface Text3DInfo {
    text:string;fontId:number;width:number;height:number;depth:number;glyphCount:number;
    size:number;align:'left'|'center'|'right';letterSpacing:number;color:Vector3;sideIntensity:number;
}
export class Font3D {
    private constructor();
    readonly id:number;
    readonly info:Font3DInfo;
    createText(value:string,options?:Text3DOptions):Text3D;
    /** Existing texts retain their resources until removed. */
    remove():void;
}
export class Text3D extends SceneObject {
    private constructor();
    readonly info:Text3DInfo;
    setText(value:string,options?:Text3DLayout):this;
    setOptions(options:Text3DLayout):this;
}
export interface CutterAimOptions {center:Vector3;yaw?:number;tilt?:number;height?:number;floorY?:number;guides?:readonly SceneObject[]}
export interface CameraViewState {position:Vector3;orbitTarget:Vector3|null}
export interface TriangleMeshInfo {
    scale: Vector3; emission: number;
    triangles: number; vertices: number; volume: number; closed: boolean; cuttable: boolean;
    resident: boolean; cpuMaterialized: boolean;
    /** Fraction of the actual cross-section swept by the sharp edge (0..1). */
    cutProgress: number;
    /** Cutter object ID while fruit is wedged on a blade; otherwise null. */
    jammedBy: number | null;
    /** GPU residents return conservative support (bounds outside the sampled animation path). */
    position: Vector3; rotation: Vector3; bottom: number;
}
export interface TriangleMeshSnapshot {positions:Vector3[];triangles:[number,number,number][];normals:Vector3[];colors:Vector3[]}
export interface GpuMeshSnapshot {positions:Vector3[];normals:Vector3[];colors:Vector3[]}
export interface CutScatterOptions {floorY:number; distance?:number; duration?:number}
export interface CutResult {
    removed: number[]; pieces: SceneObject[];
    objectCandidates: number; bvhNodes: number; triangleTests: number;
}
export interface AsyncCutOptions {motion:Vector3;separation?:number;scatter?:CutScatterOptions;execution?:'auto'|'cpu'|'gpu'|'gpu-resident'}
export interface AsyncCutResult extends CutResult {execution:'cpu'|'webgpu-compute'|'webgpu-resident';gpuMeshes:number;fallbackReason:string|null;totalMs:number;computeMs:number;cpuMs:number;metadataReadbackBytes?:number;geometryReadbackBytes?:number}
export interface CharacterOptions {
    speed?: number;
    runSpeed?: number;
    /** Rotation offset in radians for a model whose forward axis is not +Z. */
    modelForwardYaw?: number;
    animations?: { idle?: string; walk?: string; run?: string };
    /** Opt-in upright box motor, gravity and Space jump. Omit for unconstrained movement. */
    physics?: { halfExtents?: Vector3; gravity?: number; jumpSpeed?: number };
}
export interface CharacterState {
    id: number;
    position: Vector3;
    moving: boolean;
    running: boolean;
    grounded: boolean;
    verticalVelocity: number;
    collisionCandidates: number;
}
export interface RotationOptions { delay?: number; duration?: number }
export interface LightOptions { position?: Vector3; color?: Vector3 }
export interface OrbitOptions {
    radius: number; height: number; speed: number;
    phase?: number; pulse?: number; color?: Vector3;
}
/** Handle to Rust state. Throws when Rust rejects an invalid command. */
export class SceneObject {
    protected constructor();
    readonly id: number;
    readonly exists: boolean;
    bindComboIndicator(kind: string, slot: 0|1|2): this;
    setComboTarget(kind: string, points: number, options?: {wild?: boolean}): this;
    setCuttable(enabled?: boolean, options?: {capColor?: Vector3}): this;
    setCutter(blade: {base: Vector3; tip: Vector3} | null): this;
    setBladeTrail(enabled: boolean): this;
    /** Tracked finite ribbon coverage (0..1); zero restores physical cutting. */
    setCutAssist(coverage: number): this;
    /** Opt-in rigid fruit contacts during assisted cuts; requires setBladePhysics. */
    setBladeContactResponse(enabled: boolean): this;
    setBladePhysics(options: {edge: Vector3; halfWidth?: number; halfThickness?: number}|null): this;
    readonly meshInfo: TriangleMeshInfo;
    readonly meshSnapshot: TriangleMeshSnapshot;
    gpuMeshSnapshot(): Promise<GpuMeshSnapshot>;
    setPosition(position: Vector3): this;
    /** Absolute rotation in radians. */
    setRotation(radians: Vector3): this;
    setScale(scale: Vector3): this;
    /** Local-space solid box. Defaults match a unit cube, then follow its root transform. */
    setCollider(options?: {halfExtents?: Vector3; offset?: Vector3}): this;
    setColliders(boxes: readonly {halfExtents: Vector3; offset?: Vector3}[]): this;
    removeCollider(): this;
    /** Delta rotation in degrees; timing in seconds. Calculated by Rust. */
    rotate(degrees: Vector3, options?: RotationOptions): this;
    /** Vertex-color emission, 0..8; primitive and triangle meshes. */
    setEmission(intensity: number): this;
    /** Live single-value info panel only. Rust keeps its native data source, pose and ID. */
    setFont3D(font:Font3D|null,options?:Text3DLayout):this;
    readonly font3DInfo:Text3DInfo;
    /** Discard fragments below maximum vertex RGB; finite 0..1, zero disables. Triangle meshes show both sides. */
    setColorCutout(threshold: number): this;
    /** Alpha 0..1 for vertex-color meshes, inherited by cut pieces. Facets with max RGB >= opaqueAbove stay opaque (default 8). variation 0..1 gives stable face-based alpha from opacity towards 1 (default 0). Optional coverage 0..1 switches to a sparse/dense near-clear vs solid facet mask; omit for linear variation. glTF keeps its own materials. */
    setOpacity(opacity: number, options?: {opaqueAbove?: number; variation?: number; coverage?: number}): this;
    setRenderOptions(options?: {isStatic?: boolean; castsShadow?: boolean; receivesShadow?: boolean; reflectivity?: number; opaqueReorderable?: boolean}): this;
    spin(radiansPerSecond: Vector3): this;
    /** Rust-owned ballistic motion with ground bounce. */
    projectile(velocity: Vector3, options?: {gravity?: number; bounce?: number}): this;
    removeAfter(seconds: number): this;
    remove(): void;
}
export interface ModelInfo {
    animations: {name: string; duration: number}[];
    nodes: {name: string; mesh: number | null; camera: number | null; morphTargets: number}[];
    scenes: {name: string}[];
    scene: number;
    playback: {clip: number; time: number; speed: number; looping: boolean; playing: boolean} | null;
    primitives: number; materials: number; textures: number; skins: number;
    sprite: Omit<SpriteState,"id"|"position"> | null;
    lastError: string | null;
}
export interface SpriteState {
    id: number; key: number; columns: number; rows: number; frame: number; visible: boolean; position: Vector3;
}
export interface SpriteElevatedView {
    /** Second band offset from the animation frame; duplicate every animation frame. */
    startFrame: number;
    /** Viewer elevation threshold, degrees (-90,0) or (0,90). Negative selects below and overrides directionalView; selection is local to the viewer. */
    elevation: number;
    /** Maximum front-art tilt magnitude in degrees, between zero and abs(elevation). */
    maxFrontPitch: number;
    /** Selected-art tilt: same sign as elevation, magnitude [abs(elevation),90]. Below views continue towards -90 degrees directly underneath. Defaults to +65; set explicitly for below views. */
    pitch?: number;
}
export interface SpriteDirectionalView {
    /** Walking semantic frame count, equal to SpriteConfig.frames. */
    frames: number;
    frontStartFrame: number;
    frontObliqueStartFrame: number;
    sideStartFrame: number;
    rearObliqueStartFrame: number;
    rearStartFrame: number;
}
export interface SpriteAtlasBand {
    firstFrame: number; frameCount: number; columns: number;
    /** Normalized UV origin and one tile's size. */
    origin: readonly [number, number]; tileSize: readonly [number, number];
    firstTile?: number;
    /** Defaults to frameCount, or tileMap.length when present. */
    repeat?: number;
    /** Up to eight local tile offsets in [0,15], repeated across the band. */
    tileMap?: readonly number[];
}
export interface SpriteConfig {
    key: number; columns: number; rows: number; frames: number; fps: number;
    duration: number; ambientInterval: number; cooldown: number; travel: Vector3; combo?: boolean;
    /** Quadratic Bézier control point OFFSET from the origin; absent keeps linear travel.
     * The authoritative sprite retraces the same path on return. */
    travelControl?: Vector3;
    /** Optional bounded world-axis drift (meters), zero at both ends. Phase in radians;
     * cycles 0..64 over one traversal. Omit to preserve the original path/heading. */
    travelSway?: { amplitude: Vector3; cycles: number; phase: number };
    /** Optional bonus sword target; reachHeight is relative to tracked head. */
    swordTarget?: { points: number; radius: number; reachHeight?: number };
    /** Opt-in falling ground deposits; shared scene pool is capped at 15. */
    cutEffectKey?: number;
    groundDrop?: { interval: number; floorY: number };
    /** One airborne traversal over duration, then hide. No endpoint/start/arrival pauses or petting. */
    oneWay?: boolean;
    /** First ambient wait in seconds; defaults to ambientInterval. Later waits use ambientInterval. */
    ambientDelay?: number;
    /** Join the scene flock. After its last flight, add up to this many seconds to ambientInterval. */
    flockJitter?: number;
    /** Mirror a right-facing atlas with the path tangent in world X (normal player view). */
    flipWithTravel?: boolean;
    /** Hold the destination position for these seconds, included in duration. */
    endpointPause?: number;
    /** Visible hold at the origin with the first walking frame, included in duration. */
    startPause?: number;
    /** Reach the calm endpoint and enable grip contact this many seconds earlier; return timing stays unchanged. */
    arrivalPoseLead?: number;
    /** First atlas frame of the endpoint-pause animation; defaults to zero. */
    idleStartFrame?: number;
    /** Endpoint-pause frame count; zero keeps the held walking pose. */
    idleFrames?: number;
    /** Endpoint-pause playback speed; defaults to fps. Must be finite and positive. */
    idleFps?: number;
    /** Allow tracked grip contact near the head to hold the endpoint and cuddle. */
    pettable?: boolean;
    elevatedView?: SpriteElevatedView;
    /** Camera-relative walking artwork; overrides flipWithTravel and keeps root X scale positive.
     * Oblique/side artwork faces image right; idle artwork keeps existing front/top selection. */
    directionalView?: SpriteDirectionalView;
    /** Up to eight nonoverlapping semantic frame bands; unmatched frames use columns/rows. */
    atlasBands?: readonly SpriteAtlasBand[];
}
export class ModelObject extends SceneObject {
    private constructor();
    /** New default pose/root sharing immutable asset/GPU resources; independent animation/physics. */
    createInstance(): ModelObject;
    readonly info: ModelInfo;
    configureSprite(options: SpriteConfig): this;
    triggerSprite(): boolean;
    /** World-space contact and shared viewer head position; returns true on a petting hit. */
    petSprite(contact: Vector3, viewer: Vector3): boolean;
    bindSprite(key: number): this;
    playAnimation(clip?: number | string, options?: {loop?: boolean; speed?: number}): this;
    pauseAnimation(paused?: boolean): this;
    seekAnimation(seconds: number): this;
    stopAnimation(): this;
    selectScene(index: number): this;
    setMorphWeights(node: number, weights: readonly number[]): this;
    /** Explicitly activates a glTF camera node; importing never changes the view. */
    useCamera(node: number): this;
}
export class SceneLight {
    private constructor();
    readonly id: number;
    readonly exists: boolean;
    set(position: Vector3, color: Vector3): this;
    orbit(options: OrbitOptions): this;
    stopOrbit(): this;
    removeAfter(seconds: number): this;
    remove(): void;
}
export interface TableTennisState {score:[number,number];server:number;winner:number|null;phase:'ready'|'rally'|'point'|'finished';event:string;rallyHits:number;practice:boolean;ballSpin:Vector3;ballRadius:number;paddleFacePosition:Vector3;paddleNormal:Vector3;paddleVelocity:Vector3;ballPosition:Vector3;ballVelocity:Vector3;}
export interface MeleeOptions {
    enemies: ModelObject[]; swords: [SceneObject,SceneObject]; spawns: Vector3[];
    bounds: [number,number,number,number]; obstacles?: [number,number,number,number][];
}
export interface MeleeState {active:number; id:number; phase:string; kills:number; position:Vector3; hp:number}
/** Commands to the Rust SceneManager. Contains no JS scene or animation state. */
export class Scene {
    spriteState(key: number): SpriteState | null;
    bindAttackDuel(definition:DuelDefinition|ColonyDefinition):{step(seconds:number):DuelState;playFrame(seconds:number,rate?:number):DuelState;setHitEffects(hunter:boolean,boss:boolean):void;debugShapes(mask:number,width:number,height:number,x?:number,y?:number):DuelShapes;dispose():void};
    bindAttack(actor:ModelObject,effect:ModelObject|null,definition:AttackDefinition):{rebind(effect:ModelObject|null,definition:AttackDefinition):void;sample(seconds:number,clock?:number,portrait?:boolean,seed?:number):void;hitPoints(seconds:number):number;barrier(seconds:number):number;dispose():void};
    configureRim(options:RimOptions|null):void;
    rimInput(input:RimInput):void;
    readonly rimState:RimState|null;
    rimTakeCutJob():Uint8Array;
    rimAcceptCut(bytes:Uint8Array):void;
    rimCutFailed():void;

    configureMelee(options:MeleeOptions|null):void;
    configureTableTennis(options:{ball:SceneObject;player:SceneObject;opponent:SceneObject;scorePanel:SceneObject}|null):void;
    tableTennisCommand(command:'move'|'serve'|'reset'|'practice'|'match',x?:number,y?:number):void;
    readonly tableTennisState:TableTennisState|null;
    readonly meleeState:MeleeState|null;
    private constructor();
    readonly objectCount: number;
    readonly lightCount: number;
    getObject(id: number): SceneObject;
    createCube(position?: Vector3): SceneObject;
    createPlane(position?: Vector3): SceneObject;
    createSphere(position?: Vector3): SceneObject;
    createMesh(options: TriangleMeshOptions): SceneObject;
    createMeshVariants(options: MeshVariantsOptions): MeshVariants;
    registerFont3D(data:MeshFontData):Font3D;
    loadFont3D(url:string|URL):Promise<Font3D>;
    builtinFont3D(name?:'pixel'):Font3D;
    /** Actual world-space text mesh; width/height in metres, facing local +Z. */
    createInfoPanel(kind: 'scene'|'round'|'restart'|'diagnostics'|'countdown'|'score'|'combo-award'|'debug-text', options?: {position?: Vector3; width?: number; height?: number}): SceneObject;
    /** Static inscription of 1..32 ASCII digits using shared 3D tube meshes. */
    createNumericText(value: string, options?: {position?: Vector3; width?: number; height?: number}): SceneObject;
    createTextPanel(options: {title: string; lines: string[]; position?: Vector3; width?: number; height?: number}): SceneObject;
    playCutFeedback(pieces: SceneObject[], options?: {mirrorText?: boolean; /** Native hit reward or current chain bonus sum, sampled at the hit. */ scoreLabel?:'pending-bonus'|'hit-points'|'stock-total'; /** Gentle hit size multiplier, 0.01..2; fast tracked attacks retain full size. */ size?: number; /** Contact-free ballistic debris; native smoothstep fade, then removal. Seconds. */ fadePieces?: {delay?:number;duration?:number;style?:'fade'|'dissolve'}}): {objects: SceneObject[]; duration: number};
    clearCutFeedback(): void;
    cutWithAsync(cutter:SceneObject,options:AsyncCutOptions):Promise<AsyncCutResult>;
    aimCutter(cutter:SceneObject,options:CutterAimOptions):Vector3;
    cutWith(cutter: SceneObject, options: {motion: Vector3; separation?: number; scatter?:CutScatterOptions}): CutResult;
    /** glTF2/GLB asset; decoding, PBR, hierarchy and animation are owned by Rust. */
    loadModel(url: string | URL): Promise<ModelObject>;
    createLight(options?: LightOptions): SceneLight;
    clear(): void;
    setMirror(object: SceneObject): void;
}
export type RawEngine = Pick<typeof wasm,
    "add_cube" | "add_plane" | "add_sphere" | "remove_object" | "clear_scene" |
    "set_object_transform" | "set_cube_transform" | "add_light" | "remove_light" |
    "clear_lights" | "set_light" | "set_light_orbit" | "clear_light_orbit" |
    "schedule_rotate" | "schedule_remove_object" | "schedule_remove_light" |
    "set_projectile" |
    "set_camera_mode" | "set_grid_visible" | "set_light_helpers_visible" | "resize" | "renderer_backend" | "set_frustum_culling" | "set_render_effects" | "set_simulation_paused"> & {screenToPlane(point:readonly [number,number],height?:number):Vector3;worldToScreen(point:Vector3):readonly[number,number]|null;/** Built-in desktop view orientation; default left. XR matrices are independent. */ setCameraHandedness(handedness:"left"|"right"):void;setFixedCamera(eye:Vector3,forward:Vector3,up:Vector3,yfov:number,aspect:number):void;setOrbitView(position:Vector3,target:Vector3):void;adjustOrbit(dx:number,dy:number,zoom?:number):void;cameraViewState():CameraViewState};
export interface RenderStats {
    total: number; visible: number; culled: number;
    /** Legacy object-batch estimate after object culling; excludes helpers and does not account for glTF primitive culling/instancing. Use debugStats().mainDrawCalls for actual main-view commands. */
    drawCalls: number;
    uploadBytes: number;
    /** Rust simulation and preparation/encoding/submission of all passes; excludes GPU execution. */
    prepareMs: number;
    /** Averaged browser RAF rate, calculated in Rust; not GPU timestamp timing. */
    fps: number;
    frameMs: number;
}
export interface EffectStats {
    shadowLightCount:number; staticUpdatesByLight:readonly number[]; dynamicUpdatesByLight:readonly number[];
    staticUpdates:number; dynamicUpdates:number; reflectionUpdates:number;
    staticVisible:number; dynamicVisible:number; reflectionVisible:number;
    passes:number; shadowResolution:number; reflectionWidth:number; reflectionHeight:number;
}
export interface DebugStats {
    /** Cached mesh-font halo resources; null when disabled. */
    fontGlowAtlas: null | {prewarmedSources:number;bakes:number;cachedGlyphs:number;readyGlyphs:number;eligibleGlyphs:number;eligibleInstances:number;drawnInstances:number;textureBytes:number;resolution:number;maxGlyphs:number};
    /** Actual original-selector policy, including backend default and diagnostic override. */
    overlaySelectionReference:boolean;
    panelBufferReuse:boolean;
    panelMeshes:{events:{updates:number;buffersCreated:number;createdBytes:number;replacements:number;growths:number;shrinks:number;writeCalls:number;writeBytes:number;indexUploadReuses:number;initialPayloadBytes:number;byKind:Record<string,number>};liveBuffers:number;capacityBytes:number;payloadBytes:number;indexShadowBytes:number;inactivePoolBytes:number};
    /** Detailed work/stage totals only when profiling is enabled; calls always cumulative. */
    overlaySelection:{calls:number;diagnosticCalls:number;gltfModelsVisited:number;gltfPrimitivesVisited:number;gltfActiveTests:number;gltfImmutableRejects:number;gltfNoPoseRejects:number;meshBatchesVisited:number;meshImportedVisited:number;meshInstancesVisited:number;neonPreparationCalls:number;ringPreparationCalls:number;withGltf:number;withMesh:number;withNeon:number;withRings:number;withHelpers:number;stageMs:number[]};
    /** Cumulative glTF work and currently live shared asset resources. */
    gltfDraws: {enabled:boolean;limit:number;draws:{object:number;node:number;primitive:number;indices:number;instances:number;objects:number[];viewSlot:number;shadow:boolean;reflected:boolean;blend:boolean;materialMask:boolean}[]};
    gltf: {publication:{enabled:boolean;frames:number;modelVisits:number;fullScans:number;idleFrames:number;pendingIds:number;queueCapacityBytes:number};indices:{enabled:boolean;uint16Primitives:number;uint32Primitives:number;bufferBytes:number;payloadBytes:number;paddingBytes:number;uploadBytes:number;allocatedBytes:number;memoryScope:string};vertexColors:{enabled:boolean;colorlessShaders:number;coloredShaders:number;colorlessPipelines:number;rigidVertexBufferBytes:number;rigidPrimitives:number;colorlessPrimitives:number;rigidVertexUploadBytes:number;omittedColorBytes:number;memoryScope:string};instancePool:{byteLimit:number;resourceLimit:number;streamByteLimit:number;ownedBytes:number;activeBytes:number;inactiveBytes:number;liveBytes:number;retiredBytes:number;peakLiveBytes:number;activePages:number;inactivePages:number;activeStreams:number;inactiveStreams:number;buffersCreated:number;buffersReleased:number;bindGroupsCreated:number;bindGroupsReleased:number;createdBytes:number;releasedBytes:number;liveBuffers:number;liveBindGroups:number;reuses:number;evictions:number;overBudgetEvents:number;createReasons:number[];createReasonBytes:number[];reasonNames:string[];memoryScope:string;releaseScope:string};fineGroupsVisited:number;fineGroupMembershipHits:number;fineGroupMembershipMisses:number;finePreparedRowsReused:number;finePreparedRowsCreated:number;finePayloadGroupsReused:number;finePayloadGroupsRebuilt:number;finePayloadRecordsWritten:number;finePayloadBytesWritten:number;fineBasisComparisons:number;fineWorldDataUpdates:number;fineFullRecordPacks:number;fineCompatibilityHits:number;fineCacheBudgetFallbacks:number;fineDynamicFallbacks:number;fineNoInstanceFallbacks:number;fineCacheBytes:number; fineLayoutActiveBytes: number; fineLayoutReservedBytes: number;preparedPlanCache:{enabled:boolean;hits:number;misses:number;reasons:number[];reasonNames:string[];retainedBytes:number;byteLimit:number;slotLimit:number;retainedSlots:number;inputEpoch:number;contentEpoch:number;memoryScope:string};prepareEligibleRebuilds:number;prepareGroupRebuilds:number;prepareOpaqueGroupRebuilds:number;preparePayloadRebuilds:number;prepareRecordRebuilds:number;prepareTimedCalls:number;prepareStageMs:null|{eligible:number;groups:number;basis:number;payload:number;records:number;resources:number};primitiveTests:number;primitiveCulled:number;rootBoundsTests:number;rootFullyInside:number;activeDrawIndexBytes:number;instancedDrawCalls:number;translatedDrawCalls:number;translatedInstances:number;instancesDrawn:number;trianglesDrawn:number;overlapTests:number;overlapNodeTests:number;batchBreaks:{rootBlend:number;rootUnsupported:number;rootBounds:number;rootAsset:number;rootOverlap:number;rootSpatial:number;drawCap:number;drawOrdinal:number;drawAsset:number;drawDeformed:number;drawMirror:number;drawMaterial:number;drawPrimitive:number;drawOptions:number};instancePagesCreated:number;instanceBuffersCreated:number;instanceBindGroupsCreated:number;instancePagesActive:number;instancePagesRetained:number;instanceUploadBytes:number;instanceBufferBytes:number;queueScratchGrowths:number;queueScratchBytes:number;cpuDeformedVertices:number;rigidUploadBytes:number;skinUploadBytes:number;uniformUploadBytes:number;bufferUploadCalls:number;skinPaletteUploadBytes:number;geometryCacheHits:number;materialCacheHits:number;geometryResources:number;materialResources:number;cachedAssets:number;drawCalls:number;pipelineChanges:number;bindGroupChanges:number};
    font3d: {
        runtime:{fonts:number;texts:number;cachedGlyphs:number;liveGlyphs:number;layoutRebuilds:number;syncUpdates:number};
        geometryBytes:number;instanceGeometryBytes:number;
    };
    /** Pooled imported-mesh instance buffers across render passes. */
    instanceUploadPages: number;
    numericFont: {glyphMeshes:number;liveGlyphs:number;panels:number;geometryBytes:number;instanceGeometryBytes:number};
    sharedMeshes: {assets:number;liveInstances:number;gpuMeshes:number;colorTableBytes:number;geometryBytes:number;instanceGeometryBytes:number};
    /** Alpha index subsets; index counts cover the same frame span as drawCalls. */
    translucency: {cachedMeshes:number;indexBufferBytes:number;submittedIndices:number;fullIndices:number;draws:number};
    neonGlow: {enabled:boolean;draws:number;segments:number;cachedMeshes:number;bufferBytes:number};
    halfGlow: {requestedScale:number;activeScale:number;draws:number;width:number;height:number;effectivePath:string;fallbackReason:string|null;cachedViews:number};
    enabled: boolean; fps: number; frameMs: number; frameP95Ms: number; cpuMs: number;
    /** Main-view extraction only, not GPU execution. Cached frames do not run culling. */
    cullMs: number; cullCached: boolean;
    total: number; visible: number; culled: number;
    /** Actual commands this frame, including shadows/reflection/postprocessing/HUD/presentation. */
    drawCalls: number;
    /** Main-view geometry, transparency and grid/light helpers; excludes HUD/postprocessing. */
    mainDrawCalls: number;
    mainViewCache: {slot:number;hits:number;misses:number;instanceUploadBytes:number;slots:number};
    bvhNodes: number; objectTests: number; staticRebuilds: number; dynamicRebuilds: number;
    /** Cumulative counters, unchanged while the HUD is disabled. */
    hudFrames: number; hudRefreshes: number;
    xrCuts: number; xrRoundRemaining: number|null;
}
export type PostEffectName = "ssr" | "godRays" | "bloom" | "fxaa";
export interface FrameProfile {
    enabled: boolean;
    frame: number|null;
    cpu: Record<string,{lastMs:number;meanMs:number;p95Ms:number;p99Ms:number;maxMs:number;samples:number}>;
    gpu: {supported:boolean;available:boolean;sampleEveryFrames?:number;skippedSamples?:number;sampleFrame:number|null;ageFrames:number|null;passesMs:Record<string,number>|null;error?:string|null};
}
export interface FrameGraphStats {
    active:boolean; passes:string[]; transientTextures:number; transientBuffers:number; transientBytesEstimate?:number;
    prunedPassCount?:number; slots?:string[]; packedDepth?:boolean; sceneColorAttachments?:number;
    resources?:Array<{name:string;lifetime:string;slot:number|null;firstUse:number|null;lastUse:number|null}>;
}
export interface PostProcessing {
    /** Six square sRGB RGBA8 faces packed +X,-X,+Y,-Y,+Z,-Z, size 1..2048. RGB emission adds before LDR bloom; intensity 0..8 (default 1.2). Pass null to release uploaded maps and disable their background/reflection fallback. */
    setEnvironmentCubeMap(options: { size: number; color: Uint8Array; emission: Uint8Array; intensity?: number; projection?: { center: Vector3; halfExtents: Vector3 } | null } | null): void;
    setEnvironmentIntensity(intensity: number): void;
    configureEnvironment(options?: {enabled?: boolean; center?: Vector3; halfExtents?: Vector3}): void;
    environmentCaptures(): number;
    /** Compiled native pass/resource plan. Reading never rebuilds it. */
    graph(): FrameGraphStats;
    /** Strength 0..1. Unknown effects and invalid values throw. Computed in Rust/WGSL. */
    enable(name: PostEffectName, options?: { strength?: number }): void;
    /** Volume density 0..1 and exposure 0..100; independent of surface lighting. */
    configureGodRays(options?: { density?: number; exposure?: number }): void;
    /** Trace reflections at half width/height; full scene and depth remain unchanged. 1 selects the reference path. */
    configureSSR(options?: { resolutionScale?: .5 | 1; receiverBounds?: {min:Vector3;max:Vector3}|null; }): void;
    disable(name: PostEffectName): void;
    /** Grayscale mask on world XZ: 0 dry, 255 reflective. Uploaded once. */
    setReflectionMask(options: { width: number; height: number; pixels: Uint8Array; center?: readonly [number, number]; size?: readonly [number, number] }): void;
    stats(): { passes: number; width: number; height: number; targets: number; frames: number; ssrWidth:number; ssrHeight:number; ssrPixels:number; ssrTracePixels:number; ssrViewportPixels:number };
}
export interface XRCutReport extends CutResult { spriteHits?: {original:number;points:number}[]; handedness: 'left'|'right'; bladeContacts?: number; /** Actual native score increase per original in this cut. */ scoreAwards?: {original:number;points:number;totalPoints:number}[] }
export interface FruitChainState {kind:string;count:number;points:number;potential:number}
export interface XRRoundState { mode?:'legacy'|'chains'; chains?:(FruitChainState|null)[]; rejected?:number; pendingBonus?:number; duration: number; remaining: number; finished: boolean; cuts: number; score: number; streak: number; fruit: string; triples: number }
export interface XRHandOptions {cutting?: boolean; requireTrigger?: boolean; haptics?: boolean}
export interface XRTrackedPose {
    readonly tracked: boolean;
    readonly position: Vector3|null;
    /** Quaternion [x,y,z,w], in the XR reference space. */
    readonly orientation: readonly [number,number,number,number]|null;
    readonly matrix: readonly number[]|null;
    /** Filtered grip translation in m/s. Head currently reports zero. */
    readonly speed: number;
    readonly object: SceneObject|null;
}
export interface XRLocomotionOptions {
    /** Walkable head-centre limits [minX,maxX,minZ,maxZ]. Legacy mode uses floor y=0. */
    bounds: readonly [number,number,number,number];
    /** Solid footprints; Rust adds 0.4m player clearance. */
    obstacles?: readonly (readonly [number,number,number,number])[];
    /** Use the shared static scene collider BVH for elevated surfaces and gravity. */
    sceneCollisions?: boolean;
    /** Arc launch speed in m/s, 1..30 (default 9). */
    teleportSpeed?: number;
    speed?: number; teleportRange?: number; slowScale?: number;
    marker: SceneObject;
}
export interface XRLocomotionState {enabled:boolean;origin:readonly number[];aiming:boolean;target:Vector3|null;timeScale:number}
export interface XRPlayerState {head:XRTrackedPose;leftHand:XRTrackedPose;rightHand:XRTrackedPose;inventory:SceneObject[];locomotion:XRLocomotionState}

/** Engine-owned person with generic equipment. No avatar geometry or weapons are spawned. */
export class XRPlayer {
    protected constructor();
    readonly state: XRPlayerState;
    readonly head: XRTrackedPose;
    readonly leftHand: XRTrackedPose;
    readonly rightHand: XRTrackedPose;
    readonly inventory: SceneObject[];
    configureLocomotion(options: XRLocomotionOptions|null): this;
    bindHead(object: SceneObject|null, options?: {offset?:[number,number,number],anchor?:'head'|'feet'}): this;
    addItem(object: SceneObject): this;
    /** Unregister/unequip without deleting the scene object. */
    removeItem(object: SceneObject): this;
    /** Equip any scene object; a cutting role is explicit and optional. Null empties the hand. */
    equip(hand:'left'|'right',object:SceneObject|null,options?:XRHandOptions): this;
    bindPetHand(hand:'left'|'right',object:SceneObject|null): this;
    unequip(hand:'left'|'right'): this;
}
export interface ComboDisplayOptions {
    mode?: 'legacy'|'chains';
    symbols: readonly {kind:string;asset:number;variant:number}[];
    frameAsset: number;
    origin: Vector3; spacing: number; rowGap: number; fruitScale: number;
    frameScale?: Vector3;
    historySeconds?: number;
    stockScorePanels?: readonly SceneObject[];
    stackScorePanel?: SceneObject; timerPanel: SceneObject; scorePanel: SceneObject; awardPanels: readonly SceneObject[];
}
export interface ComboDisplayRow {
    kind: string; count: number; icons: number[]; frames: number[];
}
export interface ComboDisplayState {
    mode?:'legacy'|'chains';
    pendingBonus?:number; stackScorePanel?:number|null; stockScorePanels?:number[]|null;
    retiring?:{age:number;earnedBonus:number;earnedPoints:number;scoreLabel:number|null;objects:number[]}|null;
    chains?:(FruitChainState & {earnedPoints:number;icons:number[];frames:number[];label:number})[];
    current: ComboDisplayRow|null;
    history: (ComboDisplayRow & {success:boolean;points:number;age:number;opacity:number;label:number})[];
}
/** Emits frame after the native stereo frame completes, including when document RAF is suspended. */
export interface WebXRHost extends EventTarget {
    /** Optional transport hook; borrowed packed sample is valid only during this call. */
    setSimulationFrameHandler(handler:((sample:Float32Array)=>void)|null):void;
    pulseHaptics(strengths:ArrayLike<number>):void;
    readonly player: XRPlayer;
    /** Select a scene button with target ray + trigger or a bound blade strike. Emits buttonhover, select.detail.target and buttonpress. */
    bindButton(object: SceneObject|null): void;
    /** Optional Rust-owned round clock and score; emits roundend at zero. */
    startRound(seconds?: number): void;
    readonly roundState: XRRoundState|null;
    configureComboDisplay(options: ComboDisplayOptions): void;
    bankChain(hand: 'left'|'right'): boolean;
    clearComboDisplay(): void;
    readonly comboDisplayState: ComboDisplayState|null;
    /** Grip pose is applied in Rust. requireTrigger defaults to true; false enables natural swings. Null unbinds. */
    bindController(hand: 'left'|'right', object: SceneObject|null, options?: XRHandOptions): void;
    readonly isPresenting: boolean;
    readonly lastError?: unknown;
    isSupported(): Promise<boolean>;
    /** Call directly from a click. Requires WebGL backend and secure context. */
    enter(options?: {resolutionScale?:number;depthFar?:number;targetFrameRate?:number;fixedFoveation?:number;sceneFoveation?:boolean;webglPresentation?:'canvas-transfer'|'shared-framebuffer';presentationDiagnostics?:boolean}): Promise<void>;
    /** Opt-in bounded WebGL-only CPU/query diagnostics; application intervals, not GPU busy/compositor time. */
    readonly presentationProfile: unknown|null;
    readonly presentationMode: 'canvas-transfer'|'shared-framebuffer'|'webgpu';
    /** Tracked RIM worker transport. Completed jobs have reached the Rust result validator. */
    readonly physicsWorkerStatus: {
        status: 'disabled'|'starting'|'ready'|'fallback';
        jobsSent: number;
        jobsCompleted: number;
        error?: string;
    };
    /** Experimental owned-texture FFR. Configured/calls do not prove hardware shading reduction. */
    readonly sceneFoveation: {status:string;level?:number;calls?:number;failures?:number;trackedTextures?:number;error?:string|null;rollbackError?:string|null;hardwareEffect?:string};
    setSceneFoveation(level:number):void;
    exit(): Promise<void>;
    dispose(): void;
}
/** Debug WASM only. Coordinates are normalized CSS viewport coordinates.
 * Parts and glow eligibility describe geometry, never measured draws or GPU cost. */
export interface DebugSceneBounds {
    entries: {id:string;kind:string;layer:string;edges:[number,number,number,number][];label:[number,number];parts:number}[];
    truncated: boolean;
}
export type Engine = Readonly<RawEngine & {
    /** Upload a top-first sRGB frame with straight RGBA alpha for the desktop person layer. */
    setPersonFrame(width: number, height: number, rgba: Uint8Array): void;
    /** Set depth and opacity in [0,1]. Slopes offset depth per unit of clip X/Y. Zero opacity disables the layer. */
    setPersonLayer(depthNdc: number, opacity: number, slopeX?: number, slopeY?: number): void;
    /** Experimental ordered worker publications, Rust-owned scene validation. */
    applySimulationPublication(bytes:Uint8Array,localObjects?:SceneObject[],spawns?:{id:number;parentId:number}[]):void;
    setSceneAuthoringPaused(paused:boolean):void;
    /** Opt-in render-only remote transform smoothing; duration0 disables. Source topology/removal remains immediate. */
    setSceneInterpolation(options?:{durationMs?:number;maxDistance?:number}):void;
    /** Source timestamp timeline; zero delay resets. Enabled delay updates preserve the clock. */
    setScenePlayback(options?:{delayMs?:number;maxExtrapolationMs?:number;maxDistance?:number}):void;
    /** Ordered deltas; overflow rejects atomically. Retry the same packet or reset the session. */
    enqueueScenePublication(bytes:Uint8Array,sampledAtMs:number,localObjects?:SceneObject[]):void;
    setBladeExposure(sourceMs:number|null,keepHistory?:boolean):void;
    scenePlaybackState():{matchedBlades:number;enabled:boolean;timeMs:number|null;sequence:string;extrapolating:boolean;queued:number;bufferBytes:number;underruns:number;rebufferings:number;error:string|null};
    /** Render-only prediction for dynamic cuttable wire meshes/lineage children. Default disabled; max 300ms. */
    setScenePrediction(options?:{horizonMs?:number}):void;
    /** Strictly increasing authoritative session timestamp. Reset with prediction disabled between sessions. */
    setScenePredictionSampleTime(sampledAtMs:number):void;
    /** Available in debug WASM builds. */
    debugSceneBounds?: () => DebugSceneBounds;
    setBackgroundColor(color: Vector3): void;
    /** Opt-in hemisphere/sun lighting, ACES exposure, fog and directional shadow volume. Linear RGB. Null restores legacy appearance. */
    setSceneAppearance(options: {sky: Vector3; ground: Vector3; sunDirection: Vector3; exposure: number; fogColor: Vector3; fogNear: number; fogFar: number; shadowExtent: number; shadowTarget: Vector3; shadowNear: number; shadowFar: number; shadowNormalBias?: number; specularAA: boolean} | null): void;
    /** Override automatic cached font halos; retains solid glyphs and falls back at oblique angles. */
    setFontGlowAtlas(enabled?:boolean): void;
    /** Call after fonts/styles load, before gameplay; unknown styles use ordinary glow. */
    prewarmFontGlowAtlas(characters?:string): void;
    /** Soft halos default to .5 where supported; 1 selects the full-resolution reference. */
    setNeonGlowResolution(scale?:0.5|1): void;
    setNeonGlow(options?: {strength?:number;radius?:number}): void; readonly xr: WebXRHost; readonly scene: Scene; projectileContacts(): number; readonly postprocessing: PostProcessing; /** Idempotently cancels loads and releases RAF, input and GPU resources. Old handles throw afterwards. */ dispose(): void; setCameraView(position: Vector3, target: Vector3): void; /** WASD + Shift and a chase camera. Mouse works with pointer lock requested by the application, otherwise left-drag. Motion and clip selection run in Rust. Switching camera mode releases control. */ controlCharacter(model: ModelObject, options?: CharacterOptions): void; characterState(): CharacterState | null; /** Optional Rust/WGSL output overlay; initially disabled. */ setDebugOverlay(enabled: boolean): void; /** Diagnostic only:0 production,1 cheap fragment (quality reduced),3 stable ordinal merge. */ setRendererExperiment(mode:0|1|3):boolean; gltfIndexLayouts():{primitive:number;format:"Uint16"|"Uint32";topology:string;count:number;max:number|null;payloadBytes:number;bufferBytes:number}[]; setGltfCompactIndicesEnabled(enabled:boolean):boolean; gltfVertexLayouts():{primitive:number;stride:number;bufferBytes:number;omitColor:boolean}[]; /** Reference control; rejects layout changes while GPU assets are live. */ setGltfWhiteColorOmissionEnabled(enabled:boolean):boolean; configureGltfInstancePool(options?:{byteLimit?:number;resourceLimit?:number;streamByteLimit?:number}):boolean; /** Diagnostic main-view controls; auxiliary pass culling is unchanged. */ setMainViewCulling(roots:boolean,primitives:boolean):void; setModelPublicationReuseEnabled(enabled:boolean):void; setPreparedPlanCacheEnabled(enabled: boolean): void; setOverlaySelectionReference(enabled:boolean):void; /** Diagnostic only:0 union,1 coalesced,2 full active span; exact byte accounting is expensive. */ setInstanceUploadPolicy(mode:0|1|2,gapBytes?:number,diagnostic?:boolean):boolean; setPanelBufferReuse(enabled:boolean):void; diagnosticPanelText(id:number,value:string):void; debugStats(): DebugStats; frameProfile(): FrameProfile; set_output_mode(mode: "canvas" | "texture"): boolean; effects_stats(): EffectStats; renderer_stats(): RenderStats }>;
/** One canvas with id gpu-canvas per page. Await before issuing commands. */
export function initEngine(canvas: HTMLCanvasElement, options?: { backend?: "auto" | "webgl"; profiling?: boolean }): Promise<Engine>;

/** Aurelia scene-authored Rust simulation. JSON collision data is exported offline. */
export type RimSkill =
    | {kind:'nextHit';bonus:number}
    | {kind:'permanent';multiplier:number}
    | {kind:'timed';multiplier:number;seconds:number};
export interface RimLoadouts {
    activeCharacter:string;
    characters:Record<string,{hooks:string;weapon:string;skills:{a:string;b:string}}>;
    hooks:Record<string,{shotMps:number;returnMps:number;wallRatio:number;accelerationScale:number;rampSeconds:number}>;
    weapons:Record<string,{body:number;dive:number;critical:number;diveCritical:number;ranged:number;rangedCritical:number}>;
    skills:Record<string,RimSkill>;
}
export interface DuelHunter {
    hero:ModelObject;blades:[ModelObject,ModelObject];ropes:[ModelObject,ModelObject];feedback:ModelObject;
}
export interface ColonyDefinition {
    queen:ModelObject;pool:ModelObject;pulse:ModelObject;
    guards:ModelObject[];nurses:ModelObject[];links:ModelObject[];hunters:DuelHunter[];
    /** Per nurse. Interval and cooldown in seconds, range in scene units. */
    nurseHeal?:{hp:number;interval:number;pulses:number;cooldown:number;range:number};
    hunterColors:readonly [Vector3,Vector3,Vector3,Vector3];
    scenery:{shapes:RimOptions['shapes'];anchors:Vector3[]};
    loadout:RimLoadouts;chains:boolean;seed:number;radius:number;heroHp:number;bossHp:number;
}
export interface DuelDefinition {
    /** Optional static convex scene. Anchors are aim hints, never guaranteed hits. */
    scenery?:{shapes:RimOptions['shapes'];anchors:Vector3[];blocks?:{model:ModelObject;pool:ModelObject[];first:number;count:number;at:Vector3}[]};
    /** Enable the shared left-hand nape defense. The weapon must stay on the right wrist. */
    handThrow?:boolean;
    /** Additional hunters. Supply zero, one or three. bossHp is the solo value. */
    partners?:DuelHunter[];
    /** Four sRGB byte triplets for the team costumes, in player order. */
    hunterColors?:readonly [Vector3,Vector3,Vector3,Vector3];
    /** Single partner shorthand. */
    partner?:DuelHunter;
    boss:ModelObject;hero:ModelObject;weapon:AttackDefinition['weapon'];
    weaponModel?:AttackDefinition['weaponModel'];
    blades:[ModelObject,ModelObject];
    /** Two separate chain rigs, each with a root and 48 links. */
    ropes:[ModelObject,ModelObject];pulse:ModelObject;feedback:ModelObject;seal:ModelObject;
    loadout:RimLoadouts;chains:boolean;seed:number;radius:number;heroHp:number;bossHp:number;
    moves:{id:string;clip:AttackDefinition['clip'];effect:ModelObject|null;damage:number;range:number;cooldown:number}[];
}
/** Optional projected debug layers. Bits 1 bodies, 2 anchors, 4 weapons, 8 skills, 16 AABB, 32 BVH. */
export interface DuelShapes {
    paths:[string,string,string][];
    trace:[number,number,number,number,number]|null;pick:boolean;
    measure:[number,number,number]|null;
}
export interface DuelState {
    colony?:{nurses:number;guards:number;guardMaxHp:number;nurseMaxHp:number;rate:number;healed:number;casting:number;recentHeal:number;nextReady:number;vaults:number;topHits:number;turns:number;counterHits:number};
    wide:{target:Vector3;span:number;yaw:number;tilt:number};
    buildingHooks:number;
    team?:{hp:number;hits:number;weakHits:number;charge:boolean;empower:boolean;hookUses:number;position:Vector3}[];
    focusHunter:number;bossTarget?:number;bossMax:number;
    time:number;round:number;over:number;hero:number;boss:number;shield:number;charge:boolean;empower:boolean;
    brace:number;opening:boolean;early:number;dashes:number;airHits:number;airHit:number|null;
    grip:number|null;grips:(number|null)[];gripAge:number;grippedSeal:boolean;speed:number;tugging:boolean;tugs:number;escaping:boolean;escapes:number;
    action:string;heroAction:string;arc:number;cables:['idle'|'out'|'attached'|'back',number,number][];phase:number;heroHits:number;bossHits:number;destroyedBlocks:number;weakHits:number;weakHit:boolean;hookUses:number;dodgeCount:number;grappling:boolean;
    hunter:Vector3;target:Vector3;span:number;yaw:number;nape:number;slow:number;hurt:number;cut:number;bank:number;tilt:number;
    wipe:number;lettering:[right:boolean,scale:number,opacity:number]|null;
    quip:[right:boolean,scale:number,opacity:number]|null;
    retort:[right:boolean,scale:number,opacity:number]|null;
}
export interface AttackDefinition {
    weapon:'doubleAxe'|'hookAxe'|'staff'|'sword'|'tachi';
    /** A separate rigid model in metres, with its origin at the upper hand, +Y toward the tip and +X toward the edge. */
    weaponModel?:ModelObject;
    initial?:{hp:number;maxHp:number;shield?:number;shieldLeft?:number};
    clip:{
        keys:{t:number;hip:[number,number,number,number];torso:[number,number,number,number];grip:Vector3;balance?:Vector3;axis:Vector3;left:[number,number,number,number];right:[number,number,number,number]}[];
        strikes:{start:number;at:number;end:number;kind:'slam'|'slash'|'thrust'|'cast'|'heal'|'ward'|'bolt'|'nova'|'meteor';strength:number;points?:number;seconds?:number}[];
        flight?:[number,number,number];
    }
}
/** Optional tracked encounters use the same rigs, authored clips and collisions as a spectator duel. */
export interface TrackedHud {
    bars: [SceneObject,SceneObject][];
    /** Each hand supplies beam/dot pairs for ready, busy and miss, in that order. */
    pointers: [SceneObject,SceneObject,SceneObject,SceneObject,SceneObject,SceneObject][];
    skills: [SceneObject,SceneObject];
}
export interface TrackedOpponent {
    weapon: DuelDefinition['weapon'];
    weaponModel?: ModelObject;
    seal: ModelObject;
    moves: DuelDefinition['moves'];
    hp: number;
    radius: number;
    blocks?: NonNullable<DuelDefinition['scenery']>['blocks'];
}
export interface RimOptions {
 duel?:{warden:SceneObject;shield:SceneObject;pistol:SceneObject;ropes:[SceneObject,SceneObject];pulse:SceneObject;origin:Vector3;
   scale?:number;checkpoints?:Vector3[];
   tracked?:TrackedOpponent;
   colony?:Pick<ColonyDefinition,'guards'|'nurses'|'links'|'pool'|'nurseHeal'>&{hp:number};
   xrHud?:TrackedHud;
   /** Start beside a passive, repeatable grapple target. Excludes patrol and checkpoints. */
   trainingSpawn?:Vector3;
   /** Enable winched swinging on scenery. Points are hints, never through-wall anchors. */
   swingTargets?:Vector3[];
   court?:[number,number,number,number];
   streetGrid?:[number,number,number,number,number];
   /** Instance and its authored [x, vertical scale, z] in a destructible city. */
   cityBlocks?:[SceneObject,Vector3][];
   loadouts?:RimLoadouts;
   patrol?:{throne:Vector3;seated:SceneObject;far:SceneObject;guards:{model:SceneObject;far:SceneObject;position:Vector3;hunter:boolean}[]}};
 /** Movement and swords only. Supply empty enemy, effect, HUD and navigation pools. */
 practice?:boolean;
 enemies:{model:ModelObject;kind:string;height:number;offset:Vector3;scale:Vector3}[];
 swords:[SceneObject,SceneObject];bolts:SceneObject[];beams:SceneObject[];charges:SceneObject[];healthBars?:[SceneObject,SceneObject][];healthDrops?:[SceneObject,SceneObject,SceneObject][]|null;stagePanel?:SceneObject|null;/** Optional Rust-owned ground shadow blobs, one per enemy when supplied. */blobShadows?:SceneObject[]|null;hud:SceneObject[];marker:SceneObject;
 shapes:{bounds:{minX:number;maxX:number;minY:number;maxY:number;minZ:number;maxZ:number};planes:{x:number;y:number;z:number;d:number}[]}[];
 obstacles:[number,number,number,number][];
}
export interface RimInput{hook?:[number,boolean];swap?:number;guard?:boolean;wake?:boolean;start?:boolean;pause?:boolean;reset?:boolean;movement?:[number,number];sprint?:boolean;aim?:boolean;dash?:boolean;slash?:number;look?:[number,number];teleport?:Vector3;death_mode?:'cut'|'dissolve';stress_count?:number}
export interface RimGuardHealth{id:number;hunter:boolean;hp:number;maxHp:number}
export interface RimState{duel?:{skills:{charged:boolean;empowered:boolean;impact:boolean};character:string;weapon:string;shotMps:number;returnMps:number;hooks:[Vector3|null,Vector3|null];returning:[boolean,boolean];bossPosition:Vector3;bossTravel:number;bossScale:number;destroyedBlocks:number;anchor:Vector3|null;assist:[boolean,boolean];swinging:boolean;speed:number;dive:boolean;shield:boolean;pistol:boolean;guard:boolean;awake:boolean;hp:number;maxHp:number;windup:boolean;feedback:string;falls:number;checkpoint:number;
    patrol?:{phase:'throne'|'leap'|'battle';remaining:number;total:number;near:number;bossNear:boolean;guards:Vector3[];focus:RimGuardHealth|null;health:RimGuardHealth[];target:{distance:number;angle:number}|null}|null}|null;practice:boolean;timeScale:number;stressModels:number;blade:{contactSamples:number;hits:number;slowSamples:number;discontinuities:number;maxSpeedForFrame:number};active:boolean;paused:boolean;health:number;dead:boolean;wave:number;completedWaves:number;wavePopulation:[number,number,number];healthDrops:{healAmount:number;spawned:number;collected:number;healed:number;active:{slot:number;ground:Vector3;position:Vector3;remaining:number}[]};kills:number;deaths:number;player:{position:{x:number;y:number;z:number};yaw:number;pitch:number;aiming:boolean;target:Vector3|null;jump:{active:boolean;count:number};dash:{active:boolean;count:number};stamina:{value:number;max:number}};frame:{simulation:number;visual:number};enemies:{id:number;slug:string;position:Vector3;height:number;hp:number;maxHp:number;phase:number;shotTimer:number;plasma:number}[];projectiles:{active:number;fired:number;reflected:number;hitEnemies:number;blockedWorld:number;bolts:{position:Vector3;velocity:Vector3;friendly:boolean}[]};cuts:{motion:{id:number;age:number;direction:Vector3;distance:number}[];queued:number;pending:number;pieces:number;errors:number;preparedTriangles:number;stagedVertices:number;staging:number;stagedMeshes:number;commits:number;stageMs:number;stageMaxMs:number};xr:boolean}
