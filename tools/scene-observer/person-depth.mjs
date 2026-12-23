// Fixed-camera projection uses right-handed infinite perspective with a 1 cm near plane.
// For an upright player plane, inverse ray distance is affine in clip-space x and y.
export function torsoDepthPlane(camera,head){
    if(!camera || !head?.every(Number.isFinite) || head.length!==3)return null;
    const {eye,forward,up,aspect,yfov}=camera;
    const horizontal=Math.hypot(forward[0],forward[2]);
    if(horizontal<.1)return null;
    const nx=forward[0]/horizontal,nz=forward[2]/horizontal;
    const distance=(head[0]-eye[0])*nx+(head[2]-eye[2])*nz;
    if(distance<=.02)return null;
    const rightX=forward[1]*up[2]-forward[2]*up[1];
    const rightZ=forward[0]*up[1]-forward[1]*up[0];
    const scale=-.01/distance,tan=Math.tan(yfov/2);
    return [1+scale*horizontal,scale*tan*aspect*(nx*rightX+nz*rightZ),scale*tan*(nx*up[0]+nz*up[2])];
}

// Pull the newest completed matte, never queue old frames behind a slow consumer.
export class PersonFrameSource{
    constructor(frameUrl,onFrame,readback=({width,height})=>[0,0,width,height]){
        this.frameUrl=frameUrl;
        this.onFrame=onFrame;
        this.readback=readback;
        this.surface=document.createElement('canvas');
        this.context=this.surface.getContext('2d',{willReadFrequently:true});
    }
    start(video){
        if(video&&video.key===this.videoKey)return;
        this.stopVideo();
        this.startImages();
        if(!video||typeof Worker!=='function'||typeof VideoDecoder!=='function')return;
        this.videoKey=video.key;
        try{
            const worker=new Worker(new URL('./person-video-worker.mjs',import.meta.url),{type:'module'});
            this.worker=worker;
            worker.onmessage=({data})=>{
                if(this.worker!==worker)return;
                if(data.unavailable){this.stopVideo();this.startImages();return;}
                const release=()=>{
                    if(this.worker===worker&&data.rgba.byteLength)worker.postMessage({rgba:data.rgba,width:data.width,height:data.height},[data.rgba]);
                };
                let retained=false;
                try{
                    const area=this.readback({width:data.width,height:data.height,cameraId:video.cameraId});
                    if(!area||area[2]!==data.outputWidth||area[3]!==data.outputHeight)return;
                    retained=this.onFrame(data.outputWidth,data.outputHeight,new Uint8Array(data.rgba),
                        {transport:'h264',processingMs:data.conversionMs,
                            deliveryMs:performance.timeOrigin+performance.now()-data.sentAt,
                            captureAt:data.captureAt,coverage:data.coverage,received:data.received,decoded:data.decoded},release)===true;
                    this.stopImages();
                    clearTimeout(this.videoTimer);
                    this.videoTimer=setTimeout(()=>this.startImages(),800);
                }catch{
                    this.stopVideo();this.startImages();
                }finally{
                    if(!retained)release();
                }
            };
            worker.onerror=event=>{event.preventDefault();this.stopVideo();this.startImages();};
            worker.postMessage({url:video.url,viewport:video.viewport});
        }catch{
            this.stopVideo();
        }
    }
    startImages(){
        if(this.controller)return;
        this.controller=new AbortController();
        void this.read(this.controller.signal);
    }
    stopImages(){
        this.controller?.abort();
        this.controller=null;
    }
    stopVideo(){
        this.worker?.terminate();
        this.worker=null;
        this.videoKey=null;
        clearTimeout(this.videoTimer);
    }
    stop(){
        this.stopVideo();
        this.stopImages();
        this.videoKey=undefined;
    }
    async read(signal){
        let sequence=-1;
        while(!signal.aborted){
            try{
                const url=new URL(this.frameUrl);
                url.searchParams.set('after',sequence);
                if(url.pathname==='/camera/mobile/frame')url.searchParams.set('packed','1');
                const response=await fetch(url,{signal,cache:'no-store'});
                if(response.status===204)continue;
                if(!response.ok)throw Error('Person frame unavailable');
                sequence=Number(response.headers.get('X-Frame-Sequence'));
                const startedAt=performance.now(),captureAt=Number(response.headers.get('X-Capture-Time-Ms'))||null;
                const bound=response.headers.get('X-Clock-Bound-Ms');
                const clockBoundMs=bound===null?undefined:/^\d+$/.test(bound)?Number(bound):null;
                const blob=await response.blob();
                const packed=blob.type==='application/x-neon-matte';
                const size=packed?new DataView(await blob.slice(0,4).arrayBuffer()).getUint32(0):0;
                if(packed&&(!size||size+4>=blob.size))throw Error('Incomplete foreground');
                const bitmap=await createImageBitmap(packed?blob.slice(4,4+size,'image/jpeg'):blob);
                try{
                    if(signal.aborted)return;
                    const {width,height}=bitmap;
                    const area=this.readback({width,height,cameraId:response.headers.get('X-Camera-Id')});
                    if(!area)continue;
                    if(this.surface.width!==width||this.surface.height!==height){
                        this.surface.width=width;this.surface.height=height;
                    }
                    this.context.globalCompositeOperation='copy';
                    this.context.drawImage(bitmap,0,0);
                    if(packed){
                        const alpha=await createImageBitmap(blob.slice(4+size,blob.size,'image/png'));
                        try{
                            if(signal.aborted)return;
                            this.context.globalCompositeOperation='destination-in';
                            this.context.drawImage(alpha,0,0,width,height);
                        }finally{alpha.close();}
                    }
                    // Negative readback coordinates add transparent pixels around the matte.
                    const data=this.context.getImageData(...area).data;
                    this.onFrame(area[2],area[3],data,{transport:'http',captureAt,clockBoundMs,coverage:matteCoverage(data,width,height,area),processingMs:performance.now()-startedAt});
                }finally{bitmap.close();}
            }catch{
                if(!signal.aborted)await new Promise(resolve=>setTimeout(resolve,1000));
            }
        }
    }
}
import {matteCoverage} from './camera-scene-sync.mjs';
