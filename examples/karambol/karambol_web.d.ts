// Public subset of the wasm-bindgen module produced by build.sh.
export default function init(): Promise<unknown>;

export class Demo {
    private constructor();
    free(): void;
    backend(): string;
    static create(canvas: HTMLCanvasElement): Promise<Demo>;
    frame(seconds: number): number;
    impact(kind: number): number;
    reset(): void;
    resize(width: number, height: number): void;
    view(id: number): void;
    xr_active(active: boolean): void;
    xr_device(): any;
    xr_eye(proj: Float32Array, eye: Float32Array, _idx: number, width: number, height: number, attachment: unknown): void;
    xr_finish(): void;
    xr_format(): string;
    xr_interrupt(): void;
    xr_present_gpu(frames: Array<unknown>): void;
    xr_recenter(): void;
    /**
     * Input layout: head, left/right grip, left/right aim. Zero matrices
     * denote absent devices. Optional finger data contains two sets of
     * 25 XYZ triplets in WebXR order. Missing joints are NaN.
     */
    xr_step(dt: number, poses: Float32Array, controls: Float32Array): number;
    xr_supported(): boolean;
}
