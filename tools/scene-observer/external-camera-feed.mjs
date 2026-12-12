// Station mode is explicit. Normal loopback viewers retain the Android and Canon paths.
const params = new URLSearchParams(globalThis.location?.search);
export const iphoneStation = params.get('iphone') === '1';
export const stationOperator = iphoneStation && params.get('operator') === '1';
const cameraEndpoint = route => new URL('/camera/' + route, location.origin).href;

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

const IPHONE_FEED = iphoneStation ? {
    iphone: true,
    id: 'mobile',
    label: 'iPhone',
    cameraName: 'iPhonu',
    waiting: 'Čekám na živý obraz z iPhonu…',
    liveUrl: cameraEndpoint('mobile/live'),
    stillUrl: cameraEndpoint('mobile/still.jpg'),
    personUrl: cameraEndpoint('mobile/person'),
    frameUrl: cameraEndpoint('mobile/frame'),
    videoUrl: null,
    statusUrl: cameraEndpoint('mobile/status'),
    poseKey: `${CANON_FEED.poseKey}.iphone`,
    draftKey: `${CANON_FEED.draftKey}.iphone`,
} : null;

export function externalCameraFeed(id) {
    return id === MOBILE_FEED.id ? (IPHONE_FEED ?? MOBILE_FEED) : CANON_FEED;
}

export const LEGACY_MOBILE_CAMERA_ID = 'browser-rear-1x';

export async function readCameraStatus(feed) {
    const response = await fetch(feed.statusUrl, {cache: 'no-store', signal: AbortSignal.timeout(2000)});
    if (!response.ok) return null;
    const status = await response.json();
    return typeof status.cameraId === 'string' && status.cameraId && status.width > 0 && status.height > 0
        && Number.isFinite(status.ageMs) && status.ageMs < 3500 ? status : null;
}
