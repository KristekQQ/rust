const MAX_CAM_AGE_MS = 400;
const MAX_FUTURE_MS = 60;
const MAX_QUEUE = 5;
const PRESENT_AHEAD_MS = 24;
export const MAX_SYNC_SKEW_MS = 80;

export function playbackServerTime(playback, meta) {
    if (!Number.isFinite(playback?.timeMs) || !Number.isFinite(meta?.sourceSampledAt) || !Number.isFinite(meta.sampledAt)) return null;
    return meta.sampledAt + (playback.timeMs - meta.sourceSampledAt);
}

export class CameraSceneSync {
    queue = [];
    latest = null;
    cameraAge = 0;
    targetDelay = 120;

    clear() {
        for (const frame of this.queue) frame.release?.();
        this.queue = [];
        this.latest = null;
        this.cameraAge = 0;
        this.targetDelay = 120;
    }

    push(frame, serverNow) {
        const time = frame.captureAt;
        const age = serverNow - time;
        if (!Number.isFinite(time) || age < -MAX_FUTURE_MS || age > MAX_CAM_AGE_MS) return false;
        if (this.latest !== null && time <= this.latest) return false;
        this.cameraAge = this.latest === null ? age : .9 * this.cameraAge + .1 * age;
        this.latest = time;
        this.queue.push(frame);
        if (this.queue.length > MAX_QUEUE) this.queue.shift().release?.();
        return true;
    }

    active(serverNow) {
        while (this.queue.length && serverNow - this.queue[0].captureAt > MAX_CAM_AGE_MS) this.queue.shift().release?.();
        return this.latest !== null && serverNow - this.latest <= MAX_CAM_AGE_MS;
    }

    releaseThrough(serverNow, questAge, sceneOffsetMs = 0) {
        const want = Math.min(200 + Math.max(0, -sceneOffsetMs), Math.max(100, Math.max(this.cameraAge - sceneOffsetMs, questAge) + 32));
        this.targetDelay += .04 * (want - this.targetDelay);
        // Keep a neighboring sample available for interpolation in Rust.
        return serverNow - this.targetDelay + PRESENT_AHEAD_MS;
    }

    takeLatest() {
        const latest = this.queue.pop() ?? null;
        for (const frame of this.queue) frame.release?.();
        this.queue = [];
        return latest;
    }

    takeFor(sceneAt, allowDegraded = false, sceneOffsetMs = 0, displayedCaptureAt = null) {
        // The measured offset maps a phone capture timestamp to the corresponding scene pose.
        const cameraAt = sceneAt - sceneOffsetMs;
        if (sceneOffsetMs !== 0 && this.queue.length) {
            let closest = 0;
            while (closest + 1 < this.queue.length &&
                Math.abs(this.queue[closest + 1].captureAt - cameraAt) < Math.abs(this.queue[closest].captureAt - cameraAt)) closest++;
            const candidate = this.queue[closest].captureAt;
            if (candidate > cameraAt + PRESENT_AHEAD_MS) return null;
            if (Number.isFinite(displayedCaptureAt) && Math.abs(displayedCaptureAt - cameraAt) <= Math.abs(candidate - cameraAt)) return null;
            while (closest-- > 0) this.queue.shift().release?.();
            const frame = this.queue.shift();
            if (candidate >= cameraAt - MAX_SYNC_SKEW_MS || allowDegraded) return frame;
            frame.release?.();
            return null;
        }
        let frame = null;
        while (this.queue.length && this.queue[0].captureAt <= sceneAt + PRESENT_AHEAD_MS) {
            frame?.release?.();
            frame = this.queue.shift();
        }
        if (frame && frame.captureAt < sceneAt - MAX_SYNC_SKEW_MS && !allowDegraded) {
            frame.release?.();
            return null;
        }
        return frame;
    }
}

export function matteCoverage(rgba, sourceWidth, sourceHeight, [xOffset,yOffset,outputWidth]) {
    let pixels = 0, foreground = 0;
    for (let y = 4; y < sourceHeight; y += 8) {
        const row = ((y - yOffset) * outputWidth - xOffset) * 4;
        for (let x = 4; x < sourceWidth; x += 8) {
            foreground += Number(rgba[row + x * 4 + 3] > 24);
            pixels++;
        }
    }
    return pixels ? foreground / pixels : 1;
}

export class MatteDebounce {
    visible = false;
    emptySince = null;

    accept(coverage, captureAt) {
        if (!Number.isFinite(coverage) || coverage > .001) {
            this.visible = true;
            this.emptySince = null;
            return true;
        }
        if (!this.visible) return true;
        this.emptySince ??= captureAt;
        if (captureAt - this.emptySince < 120) return false;
        this.visible = false;
        return true;
    }

    clear() { this.visible = false; this.emptySince = null; }
}
