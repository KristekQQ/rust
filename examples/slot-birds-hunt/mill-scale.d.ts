import type {Scene, SceneObject, ModelObject, Vector3} from '../../js/engine.js';

type Point = readonly [number, number];
type Pose = {position: Vector3, rotation: Vector3, scale: Vector3};
export const signalMint: Vector3, signalGreen: Vector3;
export const clockCountdownFace: {position: Vector3, size: number, maxWidth: number, thickness: number};
export function geometry(): {
    loft(rings: Vector3[][], colors: Vector3[]): void;
    lathe(profile: Point[], colors: Vector3[], center: Vector3, vertical?: boolean, sides?: number): void;
    plate(outline: Point[], back: number, front: number, color: Vector3): void;
    bevelRect(x: number, y: number, width: number, height: number, bevel: number,
        back: number, front: number, color: Vector3): void;
    mesh(scene: Scene): SceneObject;
};
export function scaleParts(scene: Scene): {
    baseMesh: SceneObject, dialMeshes: SceneObject[], bowlMesh: SceneObject, needle: SceneObject
};

export function createMillClock(scene: Scene): (seconds: number, cue: number) => void;
export function createMillScale(scene: Scene, birds: ModelObject[], flag: ModelObject,
    species: string[], goldMultiplier: number): {
    restart(): void;
    reset(): void;
    applyObserver(state: {
        pan: Pose, needle: Pose,
        text?: {version: number, font: string, labels: Record<string, {text: string, pose: Pose}>}
    }): void;
    catchBird(index: number, position: Vector3, startScale: number,
        profile: {grams: number, carbs: number, protein: number, fat: number},
        award: {base: number, speciesPoints: number, points: number, multiplier: number}): void;
    finish(result: {score: number, grams: number, bonus: number, verdict: string}): void;
    tick(dt: number, eye?: Vector3): number;
};
