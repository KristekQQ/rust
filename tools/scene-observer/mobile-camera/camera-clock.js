// Map the camera's monotonic frame timestamp to the relay's wall clock.
let cameraClock = null;
async function syncCameraClock() {
    const samples = [];
    for (let i = 0; i < 5; i++) {
        const sent = performance.now();
        try {
            const response = await fetch('http://localhost:19005/clock', {cache:'no-store',signal:AbortSignal.timeout(1000)});
            if (!response.ok) continue;
            const clock = await response.json();
            const end = performance.now();
            const rtt = end - sent - (clock.sent - clock.received);
            if (rtt >= 0 && rtt < 200) samples.push({
                offset: (clock.received + clock.sent - sent - end) / 2,
                rtt, at:end
            });
        } catch { /* Continue without a synchronized stamp until a good sample. */ }
    }
    if (samples.length) cameraClock = samples.sort((a,b)=>a.rtt-b.rtt)[0];
}
function synchronizedCapture(metadata) {
    if (!cameraClock || performance.now()-cameraClock.at > 60000) return null;
    const time = metadata.captureTime ?? metadata.presentationTime;
    return Number.isFinite(time) ? cameraClock.offset + time : null;
}
syncCameraClock();
setInterval(syncCameraClock,20000);
