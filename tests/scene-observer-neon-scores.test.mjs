import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,readFile,rm,writeFile,mkdir} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {once} from 'node:events';
import {openNeonScores} from '../tools/scene-observer/neon-scores.mjs';
import {createObserverServer} from '../tools/scene-observer/server.mjs';

async function csv(t){
    const dir=await mkdtemp(join(tmpdir(),'neon-scores-'));
    t.after(()=>rm(dir,{recursive:true,force:true}));
    return join(dir,'results','Skore.csv');
}
function result(epoch,score,session='123-1900000000000000-0'){
    return {session,sampledAt:Date.now(),state:{round:{finished:true,remaining:0},
        score,audio:{epoch},catWildRemaining:0,stocks:[null,null],scoreEntryPending:true,scoreEntrySequence:0,lastScoreEntry:null}};
}

test('score log keeps zero and equal results, skips interrupted rounds and reconnect duplicates',async t=>{
    const file=await csv(t),clock=()=>new Date(2026,11,17,9,7,5);
    let log=await openNeonScores(file,clock);
    const interrupted=result(1,40);
    interrupted.state.round={finished:false,remaining:1};
    log.observe(interrupted);
    for(const score of [null,-1,1.5,'100'])log.observe(result(1,score));
    log.observe({session:'123-456-0',state:{round:{finished:true,remaining:0},score:30,audio:{epoch:1}}});
    const finished=result(2,0);
    for(let i=0;i<100;i++)log.observe(finished);
    finished.state.scoreEntryPending=false;
    log.observe(finished);
    await log.flush();
    log=await openNeonScores(file,clock);
    log.observe(result(2,0,'123-1900000001000000-1'));
    log.observe(result(3,0,'123-1900000001000000-1'));
    log.observe(result(3,455,'123-1900000002000000-0'));
    await log.flush();
    const rows=(await readFile(file,'utf8')).trimEnd().split('\r\n');
    assert.equal(rows[0],'\uFEFFDatum;Čas;Body;Iniciály;ID kola');
    assert.deepEqual(rows.slice(1).map(s=>s.split(';').slice(0,3)),[0,0,455].map(n=>['17.12.2026','09:07:05',String(n)]));
});

test('native TCP receiver logs a live finish without a viewer or iPhone, never an old snapshot',async t=>{
    const file=await csv(t),token='37'.repeat(16);
    const wire=await readFile(new URL('./fixtures/native-scene/initial.nwr',import.meta.url));
    const relay=await createObserverServer({port:0,scoreFile:file,nativePoses:{port:0,scenePort:0,host:'127.0.0.1',token},
        nativeSnapshot:{meta:result(1,998),wire}});
    let socket;
    try{
        const {port}=await (await fetch(relay.url+'/api/scene')).json();
        socket=net.connect(port,'127.0.0.1');
        await once(socket,'connect');
        const frame=result(2,12345);
        socket.write(Buffer.concat([Buffer.from('NSC1'),Buffer.from(token,'hex')]));
        async function send(packet){
            const meta=Buffer.from(JSON.stringify(frame));
            const sizes=Buffer.alloc(8);
            sizes.writeUInt32LE(meta.length);sizes.writeUInt32LE(packet.length,4);
            const ack=once(socket,'data',{signal:AbortSignal.timeout(3000)});
            socket.write(Buffer.concat([sizes,meta,packet]));
            assert.deepEqual((await ack)[0],Buffer.from([1]));
        }
        await send(wire);
        confirm(frame,'ABC');
        await send(await readFile(new URL('./fixtures/native-scene/cut.nwr',import.meta.url)));
    }finally{socket?.destroy();await relay.close();}
    const rows=(await readFile(file,'utf8')).trimEnd().split('\r\n');
    assert.equal(rows.length,2);
    assert.match(rows[1],/;12345;ABC;123-1900000000000000-0:2$/);
});

function confirm(frame,initials){
    const s=frame.state;
    s.scoreEntryPending=false;
    s.scoreEntrySequence++;
    s.lastScoreEntry={score:s.score,initials};
}

test('confirmed initials fill only their own round, including equal scores and a reconnect', async t=>{
    const file=await csv(t);
    const log=await openNeonScores(file,()=>new Date(2026,11,17,9,7,5));
    const frame=result(1,111);
    log.observe(frame);
    await log.flush();
    const before=await readFile(file,'utf8');
    assert.match(before,/;111;;123-1900000000000000-0:1\r\n$/);
    frame.session='123-1900000000000010-1';
    confirm(frame,'X');
    for(let i=0;i<20;i++)log.observe(frame);
    await log.flush();
    assert.equal(await readFile(file,'utf8'),before.replace(';111;;',';111;X;'));
    frame.state.audio.epoch=2;
    log.observe(frame); // Same score, but no leaderboard entry offered.
    frame.state.audio.epoch=3;
    frame.state.scoreEntryPending=true;
    log.observe(frame);
    confirm(frame,'YZ');
    frame.state.audio.epoch=4;
    frame.state.round={finished:false,remaining:60};
    frame.state.score=0;
    log.observe(frame);
    await log.flush();
    const rows=(await readFile(file,'utf8')).trimEnd().split('\r\n');
    assert.deepEqual(rows.slice(1).map(row=>row.split(';')[3]),['X','','YZ']);
});

test('legacy CSV preserves scores, skipped or invalid entries stay blank',async t=>{
    const file=await csv(t);
    await mkdir(join(file,'..'));
    const old='\uFEFFDatum;Čas;Body;ID kola\r\n17.12.2026;08:00:00;99;123-1900000000000000-0:1\r\n';
    await writeFile(file,old);
    const log=await openNeonScores(file);
    log.observe(result(1,99));
    const frame=result(2,99);
    log.observe(frame);
    confirm(frame,'=3');
    log.observe(frame);
    frame.state.lastScoreEntry={score:100,initials:'AB'};
    log.observe(frame);
    await log.flush();
    const rows=(await readFile(file,'utf8')).trimEnd().split('\r\n');
    assert.equal(rows.length,3);
    assert.equal(rows[1],'17.12.2026;08:00:00;99;;123-1900000000000000-0:1');
    assert.match(rows[2],/;99;;123-1900000000000000-0:2$/);
});
