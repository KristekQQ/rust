import {randomUUID} from 'node:crypto';
import {mkdir, open, readFile, rename, rm} from 'node:fs/promises';
import path from 'node:path';
import {normalizeExternalCamera} from './external-camera-gltf.mjs';
import {matchesCameraAspect} from './external-camera-viewport.mjs';
import {CANON_CAMERA_ID} from './station-profile.mjs';

export const STATION_FEEDS = ['mobile', 'canon'];
const BODY_LIMIT = 8192;
const vector = value => Array.isArray(value) && value.length === 3 && value.every(n => Number.isFinite(n) && Math.abs(n) <= 10000);
const identity = value => typeof value === 'string' && value.trim() === value && value.length > 0 && value.length <= 160;
const dimension = value => Number.isSafeInteger(value) && value > 0 && value <= 16384;
const errorMetric = value => Number.isFinite(value) && value >= 0;
const invalid = message => Object.assign(Error(message), {status:400});
const conflict = () => Object.assign(Error('Station floor does not match the calibration'), {status:409});

function normalizePose(feed, input) {
    if (!input || !identity(input.session) || !identity(input.cameraId)
        || (feed === 'canon' && input.cameraId !== CANON_CAMERA_ID)
        || ![input.eye,input.forward,input.up].every(vector)
        || !dimension(input.width) || !dimension(input.height)) throw invalid('Invalid camera pose');
    let normalized;
    try { normalized = normalizeExternalCamera(input); } catch { throw invalid('Invalid camera projection or orientation'); }
    const {eye, forward, up, width, height, fy} = normalized;
    const fov = Math.atan(width / (2 * fy)) * 360 / Math.PI;
    if (fov < 1 || fov > 179) throw invalid('Invalid camera field of view');
    const pose = {session:input.session, cameraId:input.cameraId, eye, forward, up, width, height, fy, fov};
    if (input.sceneOffsetMs !== undefined) {
        if (!Number.isFinite(input.sceneOffsetMs) || Math.abs(input.sceneOffsetMs) > 200) {
            throw invalid('Scene offset must be between -200 and 200 ms');
        }
        pose.sceneOffsetMs = input.sceneOffsetMs;
    }
    if (input.fovRange === null || (Array.isArray(input.fovRange) && input.fovRange.length === 2
        && input.fovRange.every(n => Number.isFinite(n) && n >= 1 && n <= 179))) pose.fovRange = input.fovRange;
    for (const key of ['rmsPx','maxErrorPx','checkErrorPx']) {
        if (errorMetric(input[key]) || (key === 'checkErrorPx' && input[key] === null)) pose[key] = input[key];
    }
    const spatialKeys = ['fitRmsPx','baseValidationPx','validationPx'];
    if (input.spatial && spatialKeys.every(key => errorMetric(input.spatial[key]))) {
        pose.spatial = Object.fromEntries(spatialKeys.map(key => [key, input.spatial[key]]));
    }
    return pose;
}

function savedFloor(capture) {
    if (capture?.state !== 'complete' || !identity(capture.session)
        || !Number.isSafeInteger(capture.revision) || capture.revision < 1
        || !Array.isArray(capture.points) || capture.points.length !== 4 || !capture.points.every(vector)
        || (capture.checkPoint != null && !vector(capture.checkPoint))) return null;
    const {session, revision, points, checkPoint} = capture;
    return {session, revision, points, checkPoint:checkPoint ?? null, state:'complete', alignmentRequired:true};
}

export async function readStationPoseBody(req) {
    if (req.headers['content-type']?.split(';')[0].trim().toLowerCase() !== 'application/json') {
        throw Object.assign(Error('Expected application/json'), {status:415});
    }
    const tooLarge = () => Object.assign(Error('Camera pose is too large'), {status:413});
    if (Number(req.headers['content-length']) > BODY_LIMIT) throw tooLarge();
    const chunks = [];
    let size = 0;
    for await (const chunk of req.iterator({destroyOnReturn:false})) {
        size += chunk.length;
        if (size > BODY_LIMIT) throw tooLarge();
        chunks.push(chunk);
    }
    try { return JSON.parse(Buffer.concat(chunks).toString('utf8')); } catch { throw invalid('Invalid JSON'); }
}

async function writeProfile(directory, target, record) {
    await mkdir(directory, {recursive:true, mode:0o700});
    const temporary = path.join(directory, '.' + randomUUID() + '.tmp');
    try {
        const file = await open(temporary, 'wx', 0o600);
        try {
            await file.writeFile(JSON.stringify(record) + '\n');
            await file.sync();
        } finally { await file.close(); }
        await rename(temporary, target);
        const folder = await open(directory, 'r');
        try { await folder.sync(); } finally { await folder.close(); }
    } finally { await rm(temporary, {force:true}); }
}

export function createStationProfiles(directory, readLive) {
    let pending = Promise.resolve();
    const filename = feed => path.join(directory, feed + '.json');
    async function read(feed) {
        try {
            const record = JSON.parse(await readFile(filename(feed), 'utf8'));
            const pose = normalizePose(feed, record.pose);
            const floor = savedFloor(record.floor);
            return {pose, floor:floor?.session === pose.session ? floor : null, savedAt:record.savedAt};
        } catch (error) {
            if (error.code === 'ENOENT') return null;
            throw new Error('Station camera profile could not be read', {cause:error});
        }
    }
    async function save(feed, input) {
        const pose = normalizePose(feed,input);
        const submitted = savedFloor(input.floor);
        if (input.floor !== undefined && (!submitted || submitted.session !== pose.session)) throw invalid('Invalid floor snapshot');
        const [prior, other] = await Promise.all([
            read(feed), read(STATION_FEEDS.find(id => id !== feed)).catch(() => null),
        ]);
        const live = readLive();
        const liveFloor = savedFloor(live);
        if (live && !liveFloor) throw conflict();
        const current = liveFloor ?? latestFloor([prior,other]);
        if (current && current.session !== pose.session) throw conflict();
        if (!current && prior && prior.pose.session !== pose.session) throw conflict();
        if (current && submitted && JSON.stringify(current.points) !== JSON.stringify(submitted.points)) throw conflict();
        if (pose.sceneOffsetMs === undefined && prior?.pose.session === pose.session && prior.pose.cameraId === pose.cameraId
            && matchesCameraAspect(pose.width, pose.height, prior.pose.width / prior.pose.height)
            && prior.pose.sceneOffsetMs !== undefined) pose.sceneOffsetMs = prior.pose.sceneOffsetMs;
        const floor = current ?? submitted;
        const savedAt = Math.max(Date.now(), (prior?.savedAt ?? 0) + 1, (other?.savedAt ?? 0) + 1);
        await writeProfile(directory, filename(feed), {pose, floor, savedAt});
        return pose;
    }
    function latestFloor(records) {
        return records.filter(record => record?.floor).sort((a,b) => b.savedAt - a.savedAt)[0]?.floor ?? null;
    }
    return {
        async pose(feed) { return (await read(feed))?.pose ?? null; },
        async floor() {
            const records = await Promise.all(STATION_FEEDS.map(id => read(id).catch(() => null)));
            return latestFloor(records);
        },
        save(feed,input) {
            const result = pending.then(() => save(feed,input));
            pending = result.catch(() => {});
            return result;
        },
    };
}
