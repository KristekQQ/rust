const packedSurface=document.createElement('canvas');
const packedPixels=packedSurface.getContext('2d',{alpha:false});
let encoder, encoderSocket, frameIndex=0, videoFailed=false;
const videoProfiles=[
    {bitrate:680000,framerate:15},
    {bitrate:1300000,framerate:24},
    {bitrate:2500000,framerate:30}
];
let profileIndex=1, lastReview=0, nextFrameAt=0, lastKeyAt=-Infinity;
function reviewLink(now){
    if(now-lastReview<2000 || rtts.length<6)return;
    lastReview=now;
    const recent=rtts.splice(0).slice(-20).sort((a,b)=>a-b);
    const median=recent[Math.floor(recent.length/2)];
    if(median>170)profileIndex=Math.max(0,profileIndex-1);
    else if(median<65)profileIndex=Math.min(videoProfiles.length-1,profileIndex+1);
}
function publishVideo(original,w,h,capturedAt){
    if(videoFailed || typeof VideoEncoder==='undefined')return false;
    const paddedWidth=Math.ceil(w/16)*16, paddedHeight=Math.ceil((h+Math.floor(h/2))/16)*16;
    const now=performance.now();
    const previous=profileIndex;
    reviewLink(now);
    const profile=videoProfiles[profileIndex];
    const newEncoder=!encoder || encoderSocket!==socket || packedSurface.width!==paddedWidth || packedSurface.height!==paddedHeight;
    if(newEncoder){
        if(encoder && encoder.state!=='closed')encoder.close();
        encoderSocket=socket;
        const client=socket;
        packedSurface.width=paddedWidth;packedSurface.height=paddedHeight;
        encoder=new VideoEncoder({output(chunk){
            if(client!==socket || client.readyState!==WebSocket.OPEN)return;
            const bytes=new Uint8Array((chunk.timestamp>1e14?16:8)+chunk.byteLength);
            const stamped = chunk.timestamp>1e14;
            bytes.set([77,67,86,stamped?50:49]);const view=new DataView(bytes.buffer);
            view.setUint16(4,w);view.setUint16(6,h);if(stamped)view.setFloat64(8,chunk.timestamp/1000);
            chunk.copyTo(bytes.subarray(stamped?16:8));
            client.send(bytes);
        },error(){videoFailed=true;pending=0;}});
    }
    if(newEncoder || previous!==profileIndex){
        encoder.configure({codec:'avc1.420020',width:paddedWidth,height:paddedHeight,...profile,latencyMode:'realtime',hardwareAcceleration:'prefer-hardware',avc:{format:'annexb'}});
        frameIndex=0;
        lastKeyAt=-Infinity;
        nextFrameAt=0;
    }
    if(encoder.encodeQueueSize>2 || now<nextFrameAt)return true;
    const interval=1000/profile.framerate;
    nextFrameAt=now-nextFrameAt>=interval ? now+interval : nextFrameAt+interval;
    const mw=Math.floor(w/2),mh=Math.floor(h/2);
    packedPixels.fillStyle='black';packedPixels.fillRect(0,h,paddedWidth,paddedHeight-h);
    packedPixels.drawImage(original,0,0,w,h);packedPixels.drawImage(maskSurface,0,h,mw,mh);
    const frame=new VideoFrame(packedSurface,{timestamp:Math.round((capturedAt??performance.now())*1000)});
    const keyFrame=frameIndex===0 || now-lastKeyAt>=800;
    try{encoder.encode(frame,{keyFrame});frameIndex++;if(keyFrame)lastKeyAt=now;noteSent();}finally{frame.close();}
    return true;
}
