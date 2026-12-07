import test from 'node:test';
import assert from 'node:assert/strict';
import {setupControllerCalibration} from '../tools/scene-observer/calibration-controller-ui.mjs';
import {fitCameraCapture} from '../tools/scene-observer/calibration-fit.mjs';

for(const declaredCount of [undefined,5,8]) {
const total=declaredCount??5;
test(`${declaredCount??'legacy five'} grip photos reach the saved camera only after independent validation`,async t=>{
    const floor=[[-.3833,0,-.3954],[.4088,0,-.3954],[.3883,0,.3980],[-.4138,0,.3928]];
    const pixels=[[207.19,573.96],[365.67,610.93],[313.75,704.23],[115.49,645.05]];
    const capture={session:'floor',revision:4,points:floor,alignmentRequired:false,state:'complete',controllerRun:'test'};
    if(declaredCount!==undefined)capture.controllerTargetCount=declaredCount;
    const size=[432,768], cameraId='test-camera',horizontalFov=38.75;
    const pose=fitCameraCapture({capture,pixels,width:size[0],height:size[1],horizontalFov});
    Object.assign(pose,{session:capture.session,cameraId});
    const samples=[[-.3,1.3,-.4],[.3,1.3,-.4],[0,.95,-.3],[.09,1.45,-.68],[-.16,1.2,-.56],
        [-.38,.88,-.15],[.29,1.59,-.34],[.02,1.26,-.77]].slice(0,total).map((world,i)=>({world,sampledAt:1000+1000*i}));
    capture.controllerSamples=samples.slice(0,total-1);
    const store=new Map([['pose',JSON.stringify(pose)]]);
    const photo={naturalWidth:432,naturalHeight:768,removeAttribute(){},getBoundingClientRect:()=>({left:0,top:0,width:432,height:768})};
    const controls={photo,status:{},save:{},back:{}},panel={open:true,querySelector:s=>controls[s.split('"')[1]]};
    const stationSaves=[], photoRequests=[];
    t.mock.method(globalThis,'fetch',async(url,options)=>{
        if(options.method==='POST'){
            assert.equal(url,'/api/station-camera?feed=mobile');
            const {floor:capturedFloor,...shared}=JSON.parse(options.body);
            stationSaves.push(capturedFloor);
            return Response.json({pose:{...shared,sceneOffsetMs:-34}});
        }
        photoRequests.push(Number(url.match(/controller-frames\/(\d+)/)[1]));
        return new Response(new Blob(['test']),{headers:{'X-Camera-Id':cameraId}});
    });
    const globals={
        document:{querySelector:()=>panel},location:{hash:'#controller'},
        localStorage:{getItem:k=>store.get(k)??null,setItem:(k,v)=>store.set(k,v)},
        Image:class {naturalWidth=432;naturalHeight=768;async decode(){}},
    };
    for(const [name,value] of Object.entries(globals)){
        const before=Object.getOwnPropertyDescriptor(globalThis,name);
        Object.defineProperty(globalThis,name,{value,configurable:true});
        t.after(()=>{if(before)Object.defineProperty(globalThis,name,before);else delete globalThis[name];});
    }
    const refresh=setupControllerCalibration({id:'mobile',stillUrl:'camera',draftKey:'draft',poseKey:'pose'},
        ()=>({capture,pixels,size,cameraId,horizontalFov}));
    const project=({world})=>{
        const v=world.map((x,i)=>x-pose.eye[i]), dot=b=>v.reduce((sum,n,i)=>sum+n*b[i],0);
        const [x,y,z]=pose.forward,[a,b,c]=pose.up;
        return {clientX:216+pose.fy*dot([y*c-z*b,z*a-x*c,x*b-y*a])/dot(pose.forward),
            clientY:384-pose.fy*dot(pose.up)/dot(pose.forward)};
    };
    const waitForPhoto=async()=>{
        for(let i=0;i<100 && photo.hidden;i++)await new Promise(resolve=>setTimeout(resolve,10));
        assert.equal(photo.hidden,false,controls.status.textContent);
    };
    refresh();
    assert.match(controls.status.textContent,new RegExp(`${total-1}/${total}`));
    assert.equal(controls.save.disabled,true);
    assert.deepEqual(photoRequests,[]);
    capture.controllerSamples=samples;
    refresh();
    for(let i=0;i<total;i++){
        await waitForPhoto();
        const click=project(capture.controllerSamples[i]);
        if(i===total-1){
            assert.match(controls.status.textContent,new RegExp(`kontrolní fotce ${total}/${total}`));
            click.clientX+=50;
        }
        photo.onclick(click);
    }
    assert.deepEqual(photoRequests,[...Array(total).keys()]);
    await controls.save.onclick();
    assert.equal(store.get('pose'),JSON.stringify(pose));
    assert.match(controls.status.textContent,/nesedí/);
    assert.equal(stationSaves.length,0);
    controls.back.onclick();
    await waitForPhoto();
    photo.onclick(project(capture.controllerSamples.at(-1)));
    capture.alignmentRequired=true;
    refresh();
    await controls.save.onclick();
    assert.ok(JSON.parse(store.get('pose')).spatial.validationPx<1);
    assert.equal(JSON.parse(store.get('pose')).sceneOffsetMs,-34);
    assert.deepEqual(stationSaves,[{session:capture.session,revision:4,state:'complete',points:floor}]);
    assert.match(controls.status.textContent,/Uloženo pro celou stanici/);
    assert.match(controls.status.textContent,new RegExp(`Kontrolní terč ${total}/${total}`));
});
}
