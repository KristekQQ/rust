const MAX_CAM_AGE_MS = 400;
const MAX_FUTURE_MS = 60;
const MAX_QUEUE = 5;
const PRESENT_AHEAD_MS = 24;
export const MAX_SYNC_SKEW_MS = 80;

export function playbackServerTime(playback, meta) {
    if (!Number.isFinite(playback?.timeMs) || !Number.isFinite(meta?.sourceSampledAt) || !Number.isFinite(meta.sampledAt)) return null;
    return meta.sampledAt + (playback.timeMs - meta.sourceSampledAt);
}

// Convert the selected phone frame back to the source clock once. Subsequent
// clock corrections must not move a hand across an unchanged camera image.
export class BladeExposure {
    reset() { this.capture = this.source = this.head = this.session = null; }
    sample(meta, capture, shift, valid) {
        const head = meta?.state?.head?.position;
        if (!valid || !head || !Number.isFinite(capture) || !Number.isFinite(shift) ||
            !Number.isFinite(meta.sourceSampledAt) || !Number.isFinite(meta.sampledAt)) {
            this.reset();
            return null;
        }
        if (this.head && (this.session !== meta.session ||
            Math.hypot(...head.map((x,i)=>x-this.head[i])) > .4)) {
            this.reset();
            return null;
        }
        this.head = head;
        this.session = meta.session;
        if (capture !== this.capture) {
            this.capture = capture;
            this.source = meta.sourceSampledAt + (capture + shift - meta.sampledAt);
        }
        return this.source;
    }
}

// Only the compositor uses this sample. Match the body plane to the image
// between two actual poses, without committing any future gameplay or audio.
export function bodySample(current, next, exposure) {
    const position = current?.state?.head?.position;
    const sampledAt = current?.sampledAt;
    const other = next?.state?.head?.position;
    const span = next?.sampledAt - sampledAt;
    if (!Number.isFinite(exposure) || !position || !other || current.session !== next.session ||
        !(span > 0 && span <= 120) || exposure <= sampledAt ||
        Math.hypot(...position.map((v,i)=>v-other[i])) > .4)
        return {position, sampledAt};
    // At a publication boundary the phone may be a few ms ahead. Use the
    // nearer real sample in that case, never extrapolate the player's body.
    if (exposure >= next.sampledAt) return {position:other,sampledAt:next.sampledAt};
    const fraction = (exposure - sampledAt) / span;
    return {position:position.map((v,i)=>v+(other[i]-v)*fraction), sampledAt:exposure};
}

// Depth is evaluated for the displayed camera exposure. Deliberate playout
// delay doesn't make a pose stale relative to a matching image. Keep the
// wall-clock safety cutoff when either clock or the matched pair is lost.
export function usableDepthPose(age, uncertainty, matched, skew, poseToScene, cameraUncertainty) {
    if (Number.isFinite(skew) && !matched) return false;
    if (age + uncertainty <= 250) return true;
    return matched && age <= MAX_CAM_AGE_MS && Number.isFinite(cameraUncertainty) &&
        Number.isFinite(poseToScene) && Number.isFinite(skew) &&
        Math.abs(poseToScene - skew) + uncertainty + cameraUncertainty <= MAX_SYNC_SKEW_MS;
}

export class CameraSceneSync {
    queue = [];
    latest = null;
    cameraAge = 0;
    cameraJitter = 0;
    targetDelay = 120;

    clear() {
        for (const frame of this.queue) frame.release?.();
        this.queue = [];
        this.latest = null;
        this.cameraAge = 0;
        this.cameraJitter = 0;
        this.targetDelay = 120;
    }

    push(frame, serverNow) {
        const time = frame.captureAt;
        const age = serverNow - time;
        if (!Number.isFinite(time) || age < -MAX_FUTURE_MS || age > MAX_CAM_AGE_MS) return false;
        if (this.latest !== null && time <= this.latest) return false;
        const fresh = this.latest === null || time - this.latest > MAX_CAM_AGE_MS;
        // Watch variations in delivery time, not the deliberate camera/Quest offset.
        // One missed exposure must not add a whole frame of delay indefinitely.
        this.cameraJitter = fresh ? 0 : .9 * this.cameraJitter + .1 * Math.min(60, Math.abs(age - this.cameraAge));
        this.cameraAge = fresh ? age : .9 * this.cameraAge + .1 * age;
        this.latest = time;
        this.queue.push(frame);
        if (this.queue.length > MAX_QUEUE) this.queue.shift().release?.();
        return true;
    }

    active(serverNow) {
        while (this.queue.length && serverNow - this.queue[0].captureAt > MAX_CAM_AGE_MS) this.queue.shift().release?.();
        return this.latest !== null && serverNow - this.latest <= MAX_CAM_AGE_MS;
    }

    releaseThrough(serverNow, questAge, sceneOffsetMs = 0, sourcePeriod = 0) {
        const margin = sourcePeriod > 0 ? 18 : 32;
        const reserve = sceneOffsetMs && sourcePeriod > 0 ? Math.min(20, this.cameraJitter) : 0;
        const want = Math.min(200 + Math.max(0, -sceneOffsetMs), Math.max(80, Math.max(this.cameraAge - sceneOffsetMs + reserve, questAge) + margin));
        this.targetDelay += .04 * (want - this.targetDelay);
        // The last discrete publication falls behind the release boundary by
        // half a period on average. Give Rust a bracket without predicting poses.
        const bracket=Math.min(32,sourcePeriod/2);
        return serverNow - this.targetDelay + PRESENT_AHEAD_MS + bracket;
    }

    takeLatest() {
        const latest = this.queue.pop() ?? null;
        for (const frame of this.queue) frame.release?.();
        this.queue = [];
        return latest;
    }

    takeFor(sceneAt, allowDegraded = false, sceneOffsetMs = 0, displayedCaptureAt = null, through = Infinity) {
        if (!Number.isFinite(sceneAt)) return allowDegraded ? this.takeLatest() : null;
        // The measured offset maps a phone capture timestamp to the corresponding scene pose.
        const cameraAt = sceneAt - sceneOffsetMs;
        const limit = Math.min(cameraAt + PRESENT_AHEAD_MS, through - sceneOffsetMs);
        if (sceneOffsetMs !== 0 && this.queue.length) {
            // After a gap the closest frame can still be too far in the future.
            // Keep it queued and use the last eligible exposure in the meantime.
            if (this.queue[0].captureAt > limit) return null;
            let closest = 0;
            while (closest + 1 < this.queue.length && this.queue[closest + 1].captureAt <= limit &&
                Math.abs(this.queue[closest + 1].captureAt - cameraAt) < Math.abs(this.queue[closest].captureAt - cameraAt)) closest++;
            const candidate = this.queue[closest].captureAt;
            if (Number.isFinite(displayedCaptureAt) && (candidate <= displayedCaptureAt ||
                Math.abs(displayedCaptureAt - cameraAt) <= Math.abs(candidate - cameraAt))) return null;
            while (closest-- > 0) this.queue.shift().release?.();
            const frame = this.queue.shift();
            if (candidate >= cameraAt - MAX_SYNC_SKEW_MS || allowDegraded) return frame;
            frame.release?.();
            return null;
        }
        let frame = null;
        while (this.queue.length && this.queue[0].captureAt <= limit) {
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
