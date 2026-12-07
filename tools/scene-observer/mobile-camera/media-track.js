// RGB and the person matte share one RTP timestamp and one congestion controller.
const trackSurface=document.createElement('canvas');
const trackPixels=trackSurface.getContext('2d',{alpha:false});
let mediaPeer, mediaTrack, retryAfter=0, lastDraw=-Infinity;
function capturePackedFrame(image,width,height,capturedAt){
    const now=performance.now();
    if(now-lastDraw<45 || !width || !height)return;
    const packedHeight=height+Math.floor(height/2);
    if(trackSurface.width!==width || trackSurface.height!==packedHeight){
        trackSurface.width=width;trackSurface.height=packedHeight;
    }
    if(!mediaPeer && now>=retryAfter)void connectMedia(width,height);
    if(!mediaTrack)return;
    lastDraw=now;
    trackPixels.drawImage(image,0,0,width,height);
    trackPixels.fillStyle='black';trackPixels.fillRect(0,height,width,packedHeight-height);
    trackPixels.drawImage(maskSurface,0,height,Math.floor(width/2),Math.floor(height/2));
    // The unused lower-right quadrant carries capture time even after RTP frame drops.
    // 48 data cells plus a byte checksum, laid out on a normalized 8 by 7 grid.
    let stamp=Math.round(capturedAt??0), sum=0;
    for(let row=0;row<7;row++){
        const byte=row===6?sum:stamp%256;
        if(row<6){stamp=Math.floor(stamp/256);sum=(sum+byte)%256;}
        for(let bit=0;bit<8;bit++)if(byte&(1<<bit)){
            trackPixels.fillStyle='white';
            trackPixels.fillRect(Math.floor(width*(.5+bit/16)),Math.floor(height*(1+row/14)),
                Math.ceil(width/16),Math.ceil(height/14));
        }
    }
    mediaTrack.requestFrame();
}
async function connectMedia(width,height){
    const pc=new RTCPeerConnection({iceServers:[]});mediaPeer=pc;
    let track,timer;
    function close(){
        if(mediaPeer!==pc)return;
        clearTimeout(timer);mediaPeer=null;mediaTrack=null;retryAfter=performance.now()+1200;
        track?.stop();pc.close();
    }
    try{
        track=trackSurface.captureStream(0).getVideoTracks()[0];mediaTrack=track;
        const tx=pc.addTransceiver(track,{direction:'sendonly',sendEncodings:[{maxBitrate:680000,maxFramerate:20}]});
        const params=tx.sender.getParameters();
        params.degradationPreference='maintain-framerate';
        try{await tx.sender.setParameters(params);}catch{/* Some mobile browsers only accept the encoding limits above. */}
        const codecs=RTCRtpSender.getCapabilities('video').codecs.filter(c=>c.mimeType.toLowerCase()==='video/h264');
        if(codecs.length)tx.setCodecPreferences(codecs);
        pc.onconnectionstatechange=()=>{
            clearTimeout(timer);
            if(pc.connectionState==='failed'||pc.connectionState==='closed')close();
            else if(pc.connectionState!=='connected')timer=setTimeout(close,12000);
        };
        timer=setTimeout(close,16000);
        await pc.setLocalDescription(await pc.createOffer());
        if(pc.iceGatheringState!=='complete')await new Promise(resolve=>{
            const end=setTimeout(resolve,1500);
            pc.onicegatheringstatechange=()=>{if(pc.iceGatheringState==='complete'){clearTimeout(end);resolve();}};
        });
        const response=await fetch('http://localhost:19005/media',{method:'POST',
            body:JSON.stringify({sdp:pc.localDescription.sdp,type:'offer',width,height}),signal:AbortSignal.timeout(10000)});
        if(!response.ok)throw Error('Media receiver unavailable');
        await pc.setRemoteDescription(await response.json());
    }catch{close();}
}
