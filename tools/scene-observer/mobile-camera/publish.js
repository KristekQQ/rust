const colorSurface = document.createElement('canvas');
const maskSurface = document.createElement('canvas');
const colorContext = colorSurface.getContext('2d',{alpha:false});
const maskContext = maskSurface.getContext('2d');
let socket, pending = 0;
let sentTimes = [], rtts = [];
const maxOutstanding = 4;
let lastFrameAck = -Infinity;
function noteSent(){
    pending++;
    sentTimes.push(performance.now());
}
function writable() {
    // A lost peer can still report OPEN while outstanding frames wait for an ACK.
    if (socket && sentTimes.length && performance.now() - sentTimes[0] > 6000) {
        socket.close();
        socket = null;
    }
    if (!rtcLink || rtcLink.readyState !== WebSocket.OPEN) return false;
    if (socket !== rtcLink) {
        socket = rtcLink;
        pending = 0;
        sentTimes = [];
        const client = socket;
        socket.onmessage = () => {
            if(socket!==client)return;
            lastFrameAck=performance.now();
            pending=Math.max(0,pending-1);
            const start=sentTimes.shift();
            if(start!==undefined){
                rtts.push(performance.now()-start);
                if(rtts.length>120)rtts.shift();
            }
        };
    }
    return pending < maxOutstanding && socket.bufferedAmount < 90000;
}
function sizeSurface(surface,w,h) {
    if (surface.width !== w || surface.height !== h) {surface.width=w;surface.height=h;}
}
function drawForegroundMask(mask,w,h) {
    sizeSurface(maskSurface,w,h);
    maskContext.globalCompositeOperation='copy';
    maskContext.drawImage(mask,0,0,w,h);
    maskContext.globalCompositeOperation='lighter';
    maskContext.globalAlpha=0.5;
    maskContext.drawImage(mask,0,0,w,h);
    maskContext.globalAlpha=1;
    maskContext.globalCompositeOperation='source-in';
    maskContext.fillStyle='white';
    maskContext.fillRect(0,0,w,h);
}
function jpeg(surface,quality) {
    const encoded=surface.toDataURL('image/jpeg',quality);
    return Uint8Array.fromBase64(encoded.substring(encoded.indexOf(',')+1));
}
async function publishPair(original,width,height,capturedAt) {
    if(!writable())return;
    try {
        const scale=Math.min(1,768/Math.max(width,height));
        if(publishVideo(original,Math.round(width*scale),Math.round(height*scale),capturedAt))return;
        sizeSurface(colorSurface,Math.round(width*scale),Math.round(height*scale));
        colorContext.drawImage(original,0,0,colorSurface.width,colorSurface.height);
        const w=maskSurface.width,h=maskSurface.height;
        maskContext.globalCompositeOperation='destination-over';
        maskContext.fillStyle='black';maskContext.fillRect(0,0,w,h);
        const raw=jpeg(colorSurface,.68), alpha=jpeg(maskSurface,.80);
        const packet = new Uint8Array(4 + raw.length + alpha.length);
        new DataView(packet.buffer).setUint32(0,raw.length);
        packet.set(raw,4);
        packet.set(alpha,4+raw.length);
        socket.send(packet);
        noteSent();

    } catch(e) { console.warn('Přenos kamery',String(e)); }

}
