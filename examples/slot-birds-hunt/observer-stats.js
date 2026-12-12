const panel=document.querySelector('#telemetry');
const windowMs=5000;
let packets=[], draws=[], lastPacket, online=false, missed=0, received=0, reconnects=0, previousSeq=null, rtt;
const p95=values=>values.length?values.sort((a,b)=>a-b)[Math.ceil(values.length*.95)-1]:null;
const number=(n,d=0)=>Number.isFinite(n)?n.toFixed(d):'—';
function reset(){
    online=false;
    lastPacket=null;
    packets=[];
    draws=[];
}
window.addEventListener('observer-disconnect',()=>{
    if(online)reconnects++;
    reset();
});
window.addEventListener('observer-sample',({detail:p})=>{
    if(lastPacket && (p.seq<=lastPacket.seq || p.source<lastPacket.source))reset();
    const now=performance.now();
    const gap=lastPacket?now-lastPacket.now:null;
    const sourceGap=lastPacket?p.source-lastPacket.source:null;
    if(previousSeq!==null && p.seq>previousSeq)missed+=p.seq-previousSeq-1;
    if(previousSeq!==null && p.seq<previousSeq){missed=0;received=0;}
    previousSeq=p.seq;
    received++;
    lastPacket={...p,now};
    packets.push({now,gap,sourceGap,bytes:p.bytes});
    online=true;
});
window.addEventListener('observer-draw',({detail})=>{
    if(online && detail)draws.push({now:performance.now(),...detail});
});
async function ping(){
    try{
        const start=performance.now();
        const response=await fetch('/state',{cache:'no-store',signal:AbortSignal.timeout(2500)});
        if(!response.ok)throw Error();
        await response.arrayBuffer();
        rtt=performance.now()-start;
    } catch {rtt=null;}
}
ping();setInterval(ping,3000);
function refresh(){
    const now=performance.now();
    packets=packets.filter(p=>p.now>now-windowMs);
    draws=draws.filter(d=>d.now>now-windowMs);
    const latest=draws.at(-1),first=draws[0],elapsed=latest?.now-first?.now;
    const gaps=packets.filter(p=>p.gap!==null);
    const rate=packets.at(-1)?.now-packets[0]?.now;
    const values={
        reconnects:String(reconnects),
        fps:number(elapsed>0?1000*(draws.length-1)/elapsed:null),
        frame:number(p95(draws.slice(1).map((s,i)=>s.now-draws[i].now))),
        rx:number(rate>0?1000*(packets.length-1)/rate:null,1),
        gap:number(p95(gaps.map(p=>p.gap))),
        age:number(lastPacket?now-lastPacket.now:null),
        ping:number(rtt),
        skipped:online?String(missed)+' ('+number(100*missed/(received+missed),1)+'%)':'—',
        bandwidth:number(rate>0?packets.slice(1).reduce((a,p)=>a+p.bytes,0)*1000/rate/1024:null,1),
        buffer:number(latest?.buffer),
        prediction:number(latest?.prediction),
        hold:number(draws.length?100*draws.filter(s=>s.held).length/draws.length:null,1),
        source:number(p95(gaps.map(p=>p.sourceGap))),
    };
    for(const [id,value] of Object.entries(values))panel.querySelector('[data-stat="'+id+'"]').textContent=value;
}
setInterval(refresh,500);
