import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {mkdir,readFile,rename,writeFile,rm} from 'node:fs/promises';
import {dirname} from 'node:path';
import {randomUUID} from 'node:crypto';
import {fileURLToPath} from 'node:url';

const run=promisify(execFile);
const filename=fileURLToPath(new URL('../../output/camera-debug/station/quest-alignment.json',import.meta.url));
const pkg='cz.kristek.neon.calibration';

// A room fit can stay on disk across app launches. Alignment to a tracking origin
// is live state. Only hand it to another observer while the same Quest app and
// the exact same saved revision can still attest to it.
export async function inspectFloorProcess({adb,port,serial}){
    if(!serial)return null;
    const prefix=[...(port?['-P',port]:[]),'-s',serial];
    const read=async args=>(await run(adb,[...prefix,...args],{timeout:8000,maxBuffer:16384})).stdout.trim();
    const [boot,pid,stored]=await Promise.all([
        read(['shell','cat','/proc/sys/kernel/random/boot_id']),
        read(['shell','pidof',pkg]),
        read(['exec-out','run-as',pkg,'cat','files/neon-camera-floor-v1.json']),
    ]);
    if(!/^[a-f0-9-]{36}$/.test(boot)||!/^\d+$/.test(pid))return null;
    const {session,revision}=JSON.parse(stored);
    return {serial,boot,pid,session,revision};
}
export function matchesFloorReceipt(receipt,current){
    if(!current||!receipt?.current||receipt.capture?.state!=='complete'||typeof receipt.capture.alignmentRequired!=='boolean')return false;
    return ['serial','boot','pid','session','revision'].every(k=>current[k]===receipt.current[k])
        && receipt.capture.session===current.session && receipt.capture.revision===current.revision;
}
export async function saveFloorReceipt(device,capture){
    if(!device.serial)return;
    if(capture?.state!=='complete'){await rm(filename,{force:true});return;}
    const current=await inspectFloorProcess(device),receipt={current,capture};
    if(!matchesFloorReceipt(receipt,current))return;
    await mkdir(dirname(filename),{recursive:true});
    const tmp=filename+'.'+randomUUID();
    try{await writeFile(tmp,JSON.stringify(receipt),{mode:0o600});await rename(tmp,filename);}
    finally{await rm(tmp,{force:true});}
}
export async function restoreFloorReceipt(device){
    const receipt=JSON.parse(await readFile(filename,'utf8'));
    return matchesFloorReceipt(receipt,await inspectFloorProcess(device))?receipt.capture:null;
}
