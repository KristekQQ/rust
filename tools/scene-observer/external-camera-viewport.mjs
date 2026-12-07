export const TV_ASPECT = 16 / 9;

export function matchesCameraAspect(width, height, aspect) {
    return Math.abs(width / height / aspect - 1) < 0.01;
}

// Fit the calibrated image without cropping. A wider output extends the frustum
// sideways. If the image is wider still, extend vertically instead.
export function cameraViewport(camera, aspect = camera.aspect) {
    const imageWidth = Math.min(1, camera.aspect / aspect);
    const imageHeight = Math.min(1, aspect / camera.aspect);
    return {
        aspect,
        imageWidth,
        imageHeight,
        yfov: 2 * Math.atan(Math.tan(camera.yfov / 2) / imageHeight),
    };
}

export function personFrameReadback(width, height, viewport) {
    const outputWidth = Math.round(width / viewport.imageWidth);
    const outputHeight = Math.round(height / viewport.imageHeight);
    return [Math.floor((width - outputWidth) / 2), Math.floor((height - outputHeight) / 2), outputWidth, outputHeight];
}
