import {solveFloorCameraPose} from './calibration-solver.mjs';
const dot=(a,b)=>a.reduce((s,x,i)=>s+x*b[i],0);
const cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];

export function fitCameraCapture({capture,pixels,width,height,horizontalFov=null}){
    const ys=capture.points.map(p=>p[1]),level=ys.reduce((s,x)=>s+x,0)/4;
    if(Math.max(...ys)-Math.min(...ys)>.05)throw Error('Výšky podlahových bodů se liší o více než 5 cm. Zopakuj měření.');
    const points=capture.points.map(([x,y,z],i)=>({world:[x,0,z],pixel:pixels[i]}));
    function estimate(fov){
        const fy=width/(2*Math.tan(fov*Math.PI/360));
        const pose=solveFloorCameraPose({points,intrinsics:{fx:fy,fy,cx:width/2,cy:height/2},width,height});
        return {...pose,fy,fov,width,height};
    }
    let best;
    let fovRange=null;
    if(horizontalFov!=null){
        if(!Number.isFinite(horizontalFov)||horizontalFov<10||horizontalFov>150)throw Error('Zkontroluj úhel záběru kamery.');
        best=estimate(horizontalFov);
    }else{
        const samples=new Map();
        for(let f=10;f<=150;f+=.25){
            try{
                const p=estimate(f);
                samples.set(f,p.rmsPx);
                if(!best||p.rmsPx<best.rmsPx)best=p;
            }catch{}
        }
        if(!best||best.fov<=10||best.fov>=150)throw Error('Z rohů nelze určit úhel záběru. Zadej jej ručně.');
        if([best.fov-6,best.fov+6].some(f=>samples.get(f)-best.rmsPx<.3))throw Error('Úhel záběru je neurčitý. Zadej změřenou hodnotu nebo kameru více nakloň.');
        // Show how much the angle can change within one pixel RMS of the
        // best fit. This reports sensitivity, not lens measurement uncertainty.
        const limit=best.rmsPx+1;
        let low=best.fov,high=best.fov;
        while(samples.get(low-.25)<=limit)low-=.25;
        while(samples.get(high+.25)<=limit)high+=.25;
        fovRange=[low,high];
    }
    if(best.maxErrorPx>Math.max(4,width*.012))throw Error('Rohy nesedí. Zkontroluj jejich pořadí a úhel záběru.');
    best.eye[1]+=level;
    best.fovRange=fovRange;
    best.checkErrorPx=null;
    if(pixels[4]&&capture.checkPoint){
        const v=capture.checkPoint.map((x,i)=>x-best.eye[i]),d=dot(v,best.forward);
        const error=Math.hypot(width/2+best.fy*dot(v,cross(best.forward,best.up))/d-pixels[4][0],height/2-best.fy*dot(v,best.up)/d-pixels[4][1]);
        if(d<=0||!Number.isFinite(error)||error>Math.max(6,width*.02))throw Error('Zvednutý bod nesedí. Zkontroluj polohu kamery, zoom a rohy.');
        best.checkErrorPx=error;
    }
    return best;
}
