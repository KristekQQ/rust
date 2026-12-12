import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createObserverAudio} from '../../examples/slot-birds-hunt/observer-audio.js';

test('observer plays each accepted cue once on the playback clock and skips reconnect history',async t=>{
    const played=[];
    class Context {
        state='running';
        async resume(){}
        async decodeAudioData(bytes){return bytes;}
        createGain(){return {gain:{},connect:x=>x,disconnect(){}};}
        createStereoPanner(){return {pan:{},connect:x=>x,disconnect(){}};}
        createBufferSource(){return {connect:x=>x,disconnect(){},addEventListener(){},stop(){},start(){played.push(this.buffer);}};}
    }
    const restore=['AudioContext','document','fetch'].map(k=>[k,Object.getOwnPropertyDescriptor(globalThis,k)]);
    t.after(()=>restore.forEach(([k,d])=>d?Object.defineProperty(globalThis,k,d):delete globalThis[k]));
    globalThis.AudioContext=Context;
    globalThis.document={hidden:false,addEventListener(){}};
    globalThis.fetch=async url=>({ok:true,arrayBuffer:async()=>url.pathname.split('/').pop()});
    const button={setAttribute(){}}, audio=createObserverAudio(button);
    const event=(id,at,kind)=>({id,at,kind,gain:1,pan:0});
    const journal={epoch:'one',events:[event(1,500,'shot')]};
    await button.onclick();
    audio.ingest(journal,525);audio.draw(525);
    journal.events.push(event(2,550,'shot'),event(3,570,'pan'));
    audio.ingest(journal,580);audio.ingest(journal,585);
    audio.draw(548);assert.deepEqual(played,[]);
    audio.draw(556);audio.draw(601);assert.deepEqual(played,['shot.wav','pan.wav']);
    audio.reset();audio.ingest(journal,610);audio.draw(610);
    assert.deepEqual(played,['shot.wav','pan.wav']);
});
