const CANON_FEED = {
    id: 'canon',
    label: 'Canon',
    cameraName: 'Canonu',
    waiting: 'Čekám na živý obraz Canonu přes USB…',
    liveUrl: 'http://127.0.0.1:8898/live',
    personUrl: 'http://127.0.0.1:8899/person',
    frameUrl: 'http://127.0.0.1:8899/frame',
    poseKey: 'observer.externalCamera.v1',
    draftKey: 'observer.cameraCalibrationDraft.v1',
};

const MOBILE_FEED = {
    id: 'mobile',
    label: 'Mobil',
    cameraName: 'mobilu',
    waiting: 'Čekám na živý obraz z mobilu…',
    liveUrl: 'http://127.0.0.1:19002/live',
    stillUrl: 'http://127.0.0.1:19002/still.jpg',
    personUrl: 'http://127.0.0.1:19002/person',
    frameUrl: 'http://127.0.0.1:19002/frame',
    videoUrl: 'ws://127.0.0.1:19004',
    statusUrl: 'http://127.0.0.1:19002/status',
    poseKey: `${CANON_FEED.poseKey}.mobile`,
    draftKey: `${CANON_FEED.draftKey}.mobile`,
};

export function externalCameraFeed(id) {
    return id === MOBILE_FEED.id ? MOBILE_FEED : CANON_FEED;
}

export const LEGACY_MOBILE_CAMERA_ID = 'browser-rear-1x';

export async function readCameraStatus(feed) {
    const response = await fetch(feed.statusUrl, {cache: 'no-store', signal: AbortSignal.timeout(2000)});
    if (!response.ok) return null;
    const status = await response.json();
    return typeof status.cameraId === 'string' && status.cameraId && status.width > 0 && status.height > 0
        && Number.isFinite(status.ageMs) && status.ageMs < 3500 ? status : null;
}
