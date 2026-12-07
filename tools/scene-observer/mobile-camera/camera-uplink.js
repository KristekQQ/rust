// Device-local port forwarded over wireless ADB to the Mac. The bridge and
// observer stay loopback-only; this path forwards the phone's original H.264.
function startDirectUplink(failures=0){
    const link=new WebSocket('ws://localhost:19003');
    link.binaryType='arraybuffer';
    const timeout=setTimeout(()=>link.close(),3500);
    link.onopen=()=>{
        clearTimeout(timeout);
        rtcLink=link;
    };
    link.onclose=()=>{
        clearTimeout(timeout);
        if(rtcLink===link)rtcLink=null;
        if(performance.now()-lastFrameAck<3000)failures=0;
        if(failures>=1 && canSendMedia){
            useMediaTrack=true;
        }else{
            setTimeout(()=>startDirectUplink(failures+1),700);
        }
    };
}
if(requestedLink==='data')setup();
else if(!useMediaTrack){
    if(typeof VideoEncoder==='undefined' && canSendMedia)useMediaTrack=true;
    else startDirectUplink();
}
