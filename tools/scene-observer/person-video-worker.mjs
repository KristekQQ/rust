import {personFrameReadback} from './external-camera-viewport.mjs';
import {parsePersonVideoPacket} from './person-video-packet.mjs';
import {matteCoverage} from './camera-scene-sync.mjs';

// Let ordinary bursts preserve the H.264 reference chain. Bound an overloaded
// decoder separately from the work of converting its already stale outputs.
const MAX_PENDING_CHUNKS = 16;
const MAX_PENDING_MATTES = 6;
let decoder, codec, width, height, timestamp = 0;
let viewport, surface, context, outstanding = 0;
const reusable = [], captures = new Map();
let received = 0, decoded = 0;

function resetDecoder() {
    if (decoder && decoder.state !== 'closed') decoder.close();
    decoder = null;
    captures.clear();
}

function displayFrame(frame) {
    try {
        decoded++;
        const packet = captures.get(frame.timestamp);
        const captureAt = packet?.captureAt ?? null;
        captures.delete(frame.timestamp);
        const maskWidth = Math.floor(width / 2), maskHeight = Math.floor(height / 2);
        if (packet && performance.now() - packet.queuedAt > 130 && decoder.decodeQueueSize > 0) return;
        if (outstanding >= (captureAt === null ? 1 : MAX_PENDING_MATTES) || frame.displayWidth < width || frame.displayHeight < height + maskHeight) return;
        const startedAt = performance.now();
        if (surface.width !== width || surface.height !== 2 * height) {
            surface.width = width;
            surface.height = 2 * height;
        }
        context.imageSmoothingEnabled = true;
        context.drawImage(frame, 0, 0, width, height, 0, 0, width, height);
        context.drawImage(frame, 0, height, maskWidth, maskHeight, 0, height, width, height);
        const packed = context.getImageData(0, 0, width, 2 * height).data;
        const [xOffset, yOffset, outputWidth, outputHeight] = personFrameReadback(width, height, viewport);
        const reusableIndex = reusable.findIndex(frame => frame.width === width && frame.height === height);
        const buffer = reusableIndex === -1 ? new ArrayBuffer(outputWidth * outputHeight * 4) : reusable.splice(reusableIndex, 1)[0].rgba;
        const rgba = new Uint8Array(buffer), alphaOffset = width * height * 4;
        for (let y = 0; y < height; y++) {
            let source = y * width * 4;
            let target = ((y - yOffset) * outputWidth - xOffset) * 4;
            for (let x = 0; x < width; x++, source += 4, target += 4) {
                const alpha = source + alphaOffset;
                rgba[target] = packed[source];
                rgba[target + 1] = packed[source + 1];
                rgba[target + 2] = packed[source + 2];
                rgba[target + 3] = (77 * packed[alpha] + 150 * packed[alpha + 1] + 29 * packed[alpha + 2] + 128) >> 8;
            }
        }
        const coverage=matteCoverage(rgba,width,height,[xOffset,yOffset,outputWidth]);
        outstanding++;
        const finishedAt = performance.now();
        self.postMessage({width, height, outputWidth, outputHeight, rgba:buffer,
            captureAt,coverage,received,decoded,conversionMs:finishedAt-startedAt,sentAt:performance.timeOrigin+finishedAt}, [buffer]);
    } finally {
        frame.close();
    }
}

function decode(buffer) {
    const packet = parsePersonVideoPacket(buffer);
    if (!packet) return;
    received++;
    if (decoder && (decoder.decodeQueueSize >= MAX_PENDING_CHUNKS || width !== packet.width || height !== packet.height
        || (packet.codec && codec !== packet.codec))) resetDecoder();
    if (!decoder) {
        if (!packet.key) return;
        ({width, height, codec} = packet);
        const next = new VideoDecoder({
            output: frame => decoder === next ? displayFrame(frame) : frame.close(),
            error: () => { if (decoder === next) resetDecoder(); },
        });
        decoder = next;
        next.configure({codec, optimizeForLatency: true});
    }
    const id = timestamp++;
    while (captures.size >= 32) captures.delete(captures.keys().next().value);
    captures.set(id, {captureAt:packet.captureAt,queuedAt:performance.now()});
    decoder.decode(new EncodedVideoChunk({data: packet.data, timestamp: id, type: packet.key ? 'key' : 'delta'}));
}

function connect(url) {
    const socket = new WebSocket(url);
    socket.binaryType = 'arraybuffer';
    socket.onmessage = ({data}) => {
        try { if (data instanceof ArrayBuffer) decode(data); }
        catch { resetDecoder(); }
    };
    socket.onclose = () => {
        resetDecoder();
        setTimeout(() => connect(url), 1200);
    };
}

self.onmessage = ({data}) => {
    if (data.rgba) {
        if (reusable.length < MAX_PENDING_MATTES) reusable.push(data);
        outstanding--;
        return;
    }
    if (typeof VideoDecoder !== 'function' || typeof OffscreenCanvas !== 'function') {
        self.postMessage({unavailable: true});
        self.close();
        return;
    }
    viewport = data.viewport;
    surface = new OffscreenCanvas(1, 1);
    context = surface.getContext('2d', {alpha: false, willReadFrequently: true});
    connect(data.url);
};
