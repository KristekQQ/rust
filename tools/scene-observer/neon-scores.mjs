import {appendFile, mkdir, readFile, rename, rm, writeFile} from 'node:fs/promises';
import {randomUUID} from 'node:crypto';
import {dirname} from 'node:path';

const legacyHeader='\uFEFFDatum;Čas;Body;ID kola\r\n';
const header='\uFEFFDatum;Čas;Body;Iniciály;ID kola\r\n';
const roundId=/^(\d+)-(\d+)-(\d+):(\d+)$/;
const pad=n=>String(n).padStart(2,'0');

function sameRound(previous,id) {
    if(previous===id)return true;
    const a=roundId.exec(previous), b=roundId.exec(id);
    // Neon increments the connection counter on TCP reconnect, but only
    // increments the audio epoch at Start. A new process starts at counter 0.
    return a && b && a[1]===b[1] && a[4]===b[4] && BigInt(b[3])>BigInt(a[3]);
}

async function replaceCsv(file,contents) {
    const temp=file+'.'+randomUUID()+'.tmp';
    try {
        await writeFile(temp,contents,{flag:'wx',flush:true,mode:0o600});
        await rename(temp,file);
    } finally { await rm(temp,{force:true}); }
}

async function fillInitials(file,{id,score},initials) {
    const contents=await readFile(file,'utf8');
    const suffix=';'+score+';;'+id+'\r\n';
    // The writer serializes this edit before appending the next round.
    if(!contents.startsWith(header)||!contents.endsWith(suffix))
        throw Error('Neon score row changed before initials were saved');
    await replaceCsv(file,contents.slice(0,-suffix.length)+';'+score+';'+initials+';'+id+'\r\n');
}

// One station writer. Consume authenticated live publications, independent of
// the number of viewers, the video recorder and optional leaderboard initials.
export async function openNeonScores(file,now=()=>new Date()) {
    await mkdir(dirname(file),{recursive:true,mode:0o700});
    try { await writeFile(file,header,{flag:'wx',mode:0o600}); }
    catch(error){if(error.code!=='EEXIST')throw error;}
    let contents=await readFile(file,'utf8');
    if(contents.startsWith(legacyHeader)) {
        const rows=contents.slice(legacyHeader.length).split('\r\n');
        if(rows.pop()!=='' || rows.some(row=>row.split(';').length!==4 || !roundId.test(row.split(';')[3])))
            throw Error('Unexpected legacy Neon score row');
        contents=header+rows.map(row=>row.replace(/;([^;]+)$/,';;$1')+'\r\n').join('');
        await replaceCsv(file,contents);
    }
    if(!contents.startsWith(header))throw Error('Unexpected Neon score file header');
    let previous=contents.trimEnd().split('\n').at(-1).split(';').at(-1);
    let writes=Promise.resolve(), pending=null;
    function observe({session,state}) {
        if(!state?.round || !Number.isSafeInteger(state.score) || state.score<0 ||
           !Number.isSafeInteger(state.audio?.epoch) || state.audio.epoch<0 ||
           !Array.isArray(state.stocks) || !Number.isFinite(state.catWildRemaining))return;
        const id=session+':'+state.audio.epoch;
        if(!roundId.test(id))return;
        const finished=state.round.finished===true && state.round.remaining===0;
        // lastScoreEntry persists across rounds. Require a fresh confirmation
        // after the keyboard opened, even when two players have equal scores.
        if(pending) {
            const entry=state.lastScoreEntry;
            // A quick restart can coalesce confirmation and Start in one packet.
            const nextStart=state.round.finished===false && sameRound(pending.id,session+':'+(state.audio.epoch-1));
            const matches=sameRound(pending.id,id);
            if((matches||nextStart) && state.scoreEntryPending===false &&
               state.scoreEntrySequence===(pending.sequence+1)>>>0 &&
               entry?.score===pending.score && typeof entry.initials==='string' && /^[A-Z]{1,3}$/.test(entry.initials)) {
                const target=pending, initials=entry.initials;
                pending=null;
                writes=writes.then(()=>fillInitials(file,target,initials)).catch(error=>{
                    if(previous===target.id)pending=target;
                    console.error('Could not save Neon initials:',error.message);
                });
            } else if(!matches)pending=null;
        }
        if(!finished)return;
        if(!sameRound(previous,id)) {
            previous=id;
            const t=now();
            const date=[pad(t.getDate()),pad(t.getMonth()+1),t.getFullYear()].join('.');
            const time=[t.getHours(),t.getMinutes(),t.getSeconds()].map(pad).join(':');
            const row=date+';'+time+';'+state.score+';;'+id+'\r\n';
            writes=writes.then(()=>appendFile(file,row,{flush:true,mode:0o600})).catch(error=>{
                if(previous===id)previous=null;
                console.error('Could not save Neon score:',error.message);
            });
        }
        if(!pending && state.scoreEntryPending===true && Number.isInteger(state.scoreEntrySequence))
            pending={id:previous,score:state.score,sequence:state.scoreEntrySequence};
    }
    return {observe,flush:()=>writes};
}
