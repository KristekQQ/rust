import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,readFile,rm,writeFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {once} from 'node:events';
import {openNeonScores} from '../tools/scene-observer/neon-scores.mjs';
import {createScoreboard,parseScores} from '../tools/scene-observer/scoreboard/server.mjs';

test('local scoreboard reflects the actual logger, including late initials and duplicate scores',async t=>{
    const folder=await mkdtemp(join(tmpdir(),'scoreboard-'));
    const file=join(folder,'Skore.csv');
    const log=await openNeonScores(file,()=>new Date(2026,11,17,12,29,12));
    const app=createScoreboard(file).listen(0,'127.0.0.1');
    t.after(async()=>{app.close();await rm(folder,{recursive:true,force:true});});
    await once(app,'listening');
    const url='http://127.0.0.1:'+app.address().port;
    const get=tag=>fetch(url+'/results',{headers:tag?{'If-None-Match':tag}:{}});
    assert.deepEqual(await (await get()).json(),[]);
    const state={score:19980,round:{finished:true,remaining:0},catWildRemaining:0,stocks:[],
        audio:{epoch:1},scoreEntrySequence:0,scoreEntryPending:true};
    const save=async()=>{log.observe({session:'100-12345-0',state});await log.flush();};
    await save();
    const first=await get();
    const tag=first.headers.get('etag');
    assert.equal((await first.json())[0].initials,'');
    assert.equal((await get(tag)).status,304);
    Object.assign(state,{scoreEntrySequence:1,scoreEntryPending:false,lastScoreEntry:{initials:'TES',score:19980}});
    await save();
    const updated=await get(tag);
    assert.deepEqual(await updated.json(),[{round:1,date:'17.12.2026',time:'12:29:12',points:19980,initials:'TES'}]);
    for(const n of [19980,0]){state.audio.epoch++;state.score=n;await save();}
    assert.deepEqual((await (await get()).json()).map(r=>[r.points,r.initials]),[[19980,'TES'],[19980,''],[0,'']]);
    assert.deepEqual(Buffer.from(await (await fetch(url+'/Skore.csv')).arrayBuffer()),await readFile(file));
    assert.equal((await fetch(url+'/server.mjs')).status,404);
    assert.equal((await fetch(url+'/results',{method:'POST'})).status,405);
    await writeFile(file,'broken');
    assert.equal((await get()).status,503);
});
test('rejects malformed, truncated and formula-like fields',()=>{
    for(const row of ['12','17.12.2026;12:29:12;2;=X;1-2-3:4','17.12.2026;12:29:12;-2;ABC;1-2-3:4']){
        assert.throws(()=>parseScores('Datum;Čas;Body;Iniciály;ID kola\n'+row));
    }
});
