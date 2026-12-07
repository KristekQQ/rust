let rtcLink, rtcPeer;
let retryRtc;
async function setup(){
    const pc=new RTCPeerConnection({iceServers:[]});rtcPeer=pc;
    const channel=pc.createDataChannel('camera',{ordered:true});
    channel.binaryType='arraybuffer';
    channel.onopen=()=>{
        if (rtcPeer !== pc) return;
        const link={
            get readyState(){return channel.readyState==='open'?1:3;},
            get bufferedAmount(){return channel.bufferedAmount;},
            send(bytes){
                if(!(bytes instanceof Uint8Array))throw Error('Encoded frame required');
                for(let offset=0;offset<bytes.length;offset+=16000){
                    const part=bytes.subarray(offset,offset+16000),msg=new Uint8Array(1+part.length);
                    msg[0]=offset+part.length===bytes.length?1:0;msg.set(part,1);channel.send(msg);
                }
            },
            close:reconnect
        };
        rtcLink = link;
        channel.onmessage=()=>{if(rtcLink===link)link.onmessage?.();};
    };
    function reconnect(){
        if(rtcPeer!==pc)return;
        rtcPeer=null;rtcLink=null;
        if(pc.connectionState!=='closed')pc.close();
        clearTimeout(retryRtc);
        retryRtc=setTimeout(setup,2000);
    }
    channel.onclose=reconnect;
    pc.onconnectionstatechange=()=>{if(pc.connectionState==='failed')reconnect();};
    try{
        await pc.setLocalDescription(await pc.createOffer());
        if(pc.iceGatheringState!=='complete')await new Promise(r=>{const timer=setTimeout(r,1500);pc.onicegatheringstatechange=()=>{if(pc.iceGatheringState==='complete'){clearTimeout(timer);r();}}});
        const resp=await fetch('http://localhost:19005/offer',{
            method:'POST',body:JSON.stringify(pc.localDescription),signal:AbortSignal.timeout(12000)
        });
        if (!resp.ok) throw Error('Signaling failed');
        await pc.setRemoteDescription(await resp.json());
    }catch{reconnect();}
}
