import {saveFloorReceipt,restoreFloorReceipt} from './station-alignment.mjs';
import {controllerTargetCount} from './calibration-controller-run.mjs';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';

export function followCalibration({adb,port,serial}) {
    let capture=null, child, retry, closed=false;
    const device={adb,port,serial};
    let receiptWrites=Promise.resolve();
    const point=p=>Array.isArray(p)&&p.length===3&&p.every(Number.isFinite);
    function validCapture(c){
        if(typeof c?.session!=='string'||!Number.isSafeInteger(c.revision)||!['active','complete','cancelled','reset'].includes(c.state)||
            !Array.isArray(c.points)||c.points.length>4||!c.points.every(point)||(c.checkPoint!=null&&!point(c.checkPoint)))return false;
        if(c.controllerRun===undefined&&c.controllerTargetCount===undefined)
            return c.controllerSamples===undefined||Array.isArray(c.controllerSamples)&&c.controllerSamples.length===0;
        return controllerTargetCount(c)!==null&&c.controllerSamples.every((sample,i,samples)=>
            point(sample?.world)&&Number.isSafeInteger(sample.sampledAt)&&sample.sampledAt>(samples[i-1]?.sampledAt??0));
    }
    function start(){
        const args=[...(port?['-P',port]:[]),...(serial?['-s',serial]:[]),'logcat','-T','1500','-v','raw','KristekNeon:I','*:S'];
        child=spawn(adb,args,{stdio:['ignore','pipe','ignore']});
        const watching=child;
        if(serial)void restoreFloorReceipt(device).then(saved=>{if(!closed && child===watching && !capture && validCapture(saved))capture=saved;}).catch(()=>{});
        child.on('error',()=>{capture=null;});
        const lines=createInterface({input:child.stdout});
        lines.on('line',line=>{
            if(line.length>4096)return;
            const event=/^(?:[\w:]+: )?NEON_CAL (.+)$/.exec(line);
            if(!event)return;
            try {
                const c=JSON.parse(event[1]);
                if(!validCapture(c))return;
                if(capture?.session===c.session&&capture.revision>=c.revision)return;
                capture=c;
                receiptWrites=receiptWrites.then(()=>saveFloorReceipt(device,c)).catch(()=>{});
            } catch {}
        });
        child.once('close',()=>{capture=null;child=null;lines.close();if(!closed)retry=setTimeout(start,2000);});
    }
    start();
    return {read:()=>capture,close(){closed=true;clearTimeout(retry);child?.kill();}};
}
