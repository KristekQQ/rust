const LEGACY_CONTROLLER_TARGET_COUNT = 5;
export const MAX_CONTROLLER_TARGET_COUNT = 8;

export function controllerTargetCount(capture) {
    if (typeof capture?.controllerRun !== 'string' || !capture.controllerRun ||
        !Array.isArray(capture.controllerSamples)) return null;
    const count = capture.controllerTargetCount === undefined
        ? LEGACY_CONTROLLER_TARGET_COUNT : capture.controllerTargetCount;
    if (count !== LEGACY_CONTROLLER_TARGET_COUNT && count !== MAX_CONTROLLER_TARGET_COUNT) return null;
    return capture.controllerSamples.length <= count ? count : null;
}
