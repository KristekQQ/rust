// WebXR interfaces used by this example and absent from the bundled DOM types.
export interface XRSpace extends EventTarget {}

interface XRReferenceSpace extends XRSpace {
    getOffsetReferenceSpace(transform: XRRigidTransform): XRReferenceSpace;
}

export interface XRRigidTransform {
    matrix: Float32Array;
    position: DOMPointReadOnly;
}

export interface XRView {
    eye: 'none' | 'left' | 'right';
    projectionMatrix: Float32Array;
    transform: XRRigidTransform;
}

export interface XRViewerPose {
    views: readonly XRView[];
    transform: XRRigidTransform;
}

export interface XRPose {
    transform: XRRigidTransform;
    emulatedPosition: boolean;
}

export interface XRInputSource {
    handedness: 'none' | 'left' | 'right';
    hand?: ReadonlyMap<string, XRSpace>;
    gripSpace?: XRSpace | null;
    targetRaySpace: XRSpace;
    gamepad?: Gamepad & {
        hapticActuators?: readonly {pulse?(intensity: number, duration: number): Promise<boolean>}[];
    };
}

export interface XRFrame {
    session: XRSession;
    getPose(space: XRSpace, base: XRSpace): XRPose | null;
    getJointPose(space: XRSpace, base: XRSpace): XRPose | null;
    getViewerPose(space: XRReferenceSpace): XRViewerPose | null;
}

interface XRRenderState {
    baseLayer?: XRWebGLLayer | null;
    depthNear?: number;
    depthFar?: number;
    layers?: readonly XRLayer[];
}

interface XRSession extends EventTarget {
    visibilityState: 'visible' | 'visible-blurred' | 'hidden';
    inputSources: readonly XRInputSource[];
    renderState: XRRenderState;
    updateRenderState(state: XRRenderState): void;
    requestReferenceSpace(kind: 'local' | 'local-floor'): Promise<XRReferenceSpace>;
    requestAnimationFrame(callback: (time: number, frame: XRFrame) => void): number;
    end(): Promise<void>;
}

export interface XRSystem {
    requestSession(mode: 'immersive-vr', options: {
        requiredFeatures?: readonly string[];
        optionalFeatures?: readonly string[];
    }): Promise<XRSession>;
}

export interface XRViewport {
    x: number;
    y: number;
    width: number;
    height: number;
}

export interface XRWebGLLayer {
    framebuffer: WebGLFramebuffer | null;
    framebufferWidth: number;
    framebufferHeight: number;
    getViewport(view: XRView): XRViewport | null;
}

export interface XRWebGLProjectionLayer {
    textureWidth: number;
    textureHeight: number;
}

export interface XRGPUProjectionLayer {
    ignoreDepthValues: boolean;
    destroy?(): void;
}

export type XRLayer = XRWebGLLayer | XRWebGLProjectionLayer | XRGPUProjectionLayer;

export interface XRWebGLBinding {
    createProjectionLayer(options: {
        textureType: 'texture';
        colorFormat: GLenum;
        depthFormat: GLenum;
        scaleFactor: number;
    }): XRWebGLProjectionLayer;
    getViewSubImage(layer: XRWebGLProjectionLayer, view: XRView): {
        colorTexture: WebGLTexture;
        viewport: XRViewport;
    };
}

export interface XRGPUBinding {
    getPreferredColorFormat(): GPUTextureFormat;
    createProjectionLayer(options: {
        colorFormat: GPUTextureFormat;
        depthStencilFormat: GPUTextureFormat;
        textureUsage?: GPUTextureUsageFlags;
        scaleFactor: number;
    }): XRGPUProjectionLayer;
    getViewSubImage(layer: XRGPUProjectionLayer, view: XRView): {
        colorTexture: GPUTexture;
        depthStencilTexture: GPUTexture | null;
        viewport: XRViewport;
        getViewDescriptor(): GPUTextureViewDescriptor;
    };
}

export interface XRWebGLContext extends WebGL2RenderingContext {
    makeXRCompatible(): Promise<void>;
}

declare global {
    var XRRigidTransform: new (position?: DOMPointInit) => XRRigidTransform;
    var XRWebGLLayer: new (session: XRSession, gl: WebGL2RenderingContext, options: {
        alpha: boolean;
        antialias: boolean;
        framebufferScaleFactor: number;
    }) => XRWebGLLayer;
    var XRWebGLBinding: new (session: XRSession, gl: WebGL2RenderingContext) => XRWebGLBinding;
    var XRGPUBinding: new (session: XRSession, device: GPUDevice) => XRGPUBinding;
    var GPUTextureUsage: {readonly RENDER_ATTACHMENT: number};
}
