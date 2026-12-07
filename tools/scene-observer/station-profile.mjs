export const CANON_CAMERA_ID = 'canon-usb';

export function stationCameraUrl(feed) {
    return '/api/station-camera?' + new URLSearchParams({feed:feed.id});
}

function localPose(feed) {
    try { return JSON.parse(localStorage.getItem(feed.poseKey)); } catch { return null; }
}

export function localCalibrationFov(feed, {capture, cameraId, size:[width,height]}) {
    const saved = localPose(feed);
    const id = cameraId ?? CANON_CAMERA_ID;
    return saved?.session === capture.session && (saved.cameraId ?? CANON_CAMERA_ID) === id
        && saved.width === width && saved.height === height && Number.isFinite(saved.fov) ? saved.fov : null;
}

export async function saveStationCamera(feed, pose, capture, cameraId) {
    const candidate = {...pose, session:capture.session, cameraId:cameraId ?? CANON_CAMERA_ID};
    const floor = {session:capture.session, revision:capture.revision, state:capture.state,
        points:capture.points, checkPoint:capture.checkPoint};
    let station = false, local = false, reason = '';
    let saved = candidate;
    try {
        const response = await fetch(stationCameraUrl(feed), {
            method:'POST', headers:{'Content-Type':'application/json'},
            body:JSON.stringify({...candidate, floor}), signal:AbortSignal.timeout(3500),
        });
        if (!response.ok) {
            reason = response.status === 409 ? ' Stanice má jiné měření podlahy.' : '';
        } else {
            const {pose:shared} = await response.json();
            if (shared) {saved = shared; station = true;}
        }
    } catch {}
    if (!station && candidate.sceneOffsetMs === undefined) {
        const previous = localPose(feed);
        if (previous?.session === candidate.session && previous.cameraId === candidate.cameraId
            && previous.width * candidate.height === candidate.width * previous.height
            && Number.isFinite(previous.sceneOffsetMs) && Math.abs(previous.sceneOffsetMs) <= 200) {
            saved.sceneOffsetMs = previous.sceneOffsetMs;
        }
    }
    try {localStorage.setItem(feed.poseKey, JSON.stringify(saved)); local = true;} catch {}
    return {
        saved:station || local,
        message:station ? 'Uloženo pro celou stanici.' : local
            ? 'Uloženo jen v tomto prohlížeči.' + reason
            : 'Kalibraci se nepodařilo uložit.' + reason,
    };
}
