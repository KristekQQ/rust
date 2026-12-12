import test from 'node:test';
import assert from 'node:assert/strict';
import {installRoundRecorder} from '../tools/scene-observer/round-recorder.mjs';

function fixture(t,allowStandby){
    const button={},posts=[],recorders=[];
    const restore=['document','fetch','MediaRecorder','AudioContext'].map(k=>[k,Object.getOwnPropertyDescriptor(globalThis,k)]);
    t.after(()=>restore.forEach(([k,d])=>d?Object.defineProperty(globalThis,k,d):delete globalThis[k]));
    globalThis.document={createElement:()=>button};
    globalThis.fetch=async url=>{
        if(typeof url==='string')posts.push(url);
        return {ok:true,json:async()=>({sounds:[],id:'job',size:'1280×720'})};
    };
    globalThis.AudioContext=class{
        createGain(){return {gain:{},connect(){}};}
        createDynamicsCompressor(){return {threshold:{},knee:{},ratio:{},attack:{},release:{},connect(){},disconnect(){}};}
        createMediaStreamDestination(){return {stream:{getAudioTracks:()=>[{}]}};}
        resume(){}
    };
    globalThis.MediaRecorder=class{
        static isTypeSupported(){return true;}
        start(){recorders.push(this);this.state='recording';}
        stop(){this.state='inactive';this.ondataavailable({data:{size:1}});return this.onstop();}
    };
    const canvas={captureStream:()=>({addTrack(){},getTracks:()=>[]})};
    const update=installRoundRecorder(canvas,{append(){}},{allowStandby});
    const frame=(remaining,ready)=>update({state:{round:{duration:64,remaining,finished:remaining===0}}},ready);
    return {button,frame,posts,recorders};
}

test('standby survives loss of the camera and records only one round after reconnect',async t=>{
    const {button,frame,posts,recorders}=fixture(t,true);
    frame(0,false);
    assert.equal(button.disabled,false);
    await button.onclick();
    frame(0,false);
    await recorders[0].stop();
    assert.match(button.textContent,/Čekám na spojení/);
    frame(0,true);
    assert.match(button.textContent,/Čekám na Start/);
    frame(64,false);
    assert.equal(recorders.length,1);
    frame(63,true);
    assert.equal(recorders.length,2);
    frame(60,true);
    frame(0,true);
    await recorders[1].stop();
    frame(64,true);
    assert.equal(recorders.length,2);
    assert.equal(posts.filter(url=>url==='/api/round/begin').length,1);
});

test('standby can be cancelled offline without recording a subsequent start',async t=>{
    const {button,frame,recorders}=fixture(t,true);
    await button.onclick();
    await recorders[0].stop();
    await button.onclick();
    frame(64,true);
    assert.equal(recorders.length,1);
    assert.equal(button.textContent,'Nahrát příští kolo');
});

test('standard recorder still requires a live composite',async t=>{
    const {button,frame,recorders}=fixture(t,false);
    frame(0,false);
    assert.equal(button.disabled,true);
    await button.onclick();
    assert.equal(recorders.length,0);
});
