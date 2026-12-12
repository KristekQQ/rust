import {randomUUID} from 'node:crypto';
import {mkdir,writeFile,appendFile,statfs,rename,rm} from 'node:fs/promises';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import path from 'node:path';

const run = promisify(execFile);

// This handler is restricted to the paired operator on the station itself.
// One bounded, ordered upload per gateway. Neither URLs nor file names come from a viewer.
export function createRoundStore(directory) {
    const dir=path.resolve(directory);
    let job=null;
    async function discard(j) {
        if(j===job)job=null;
        clearTimeout(j.timeout);
        await Promise.all(['.part','.building.mp4'].map(suffix=>rm(j.file+suffix,{force:true})));
    }
    function expire(j) {
        clearTimeout(j.timeout);
        j.timeout=setTimeout(()=>{if(job===j&&!j.busy)void discard(j).catch(()=>{});},180000);
        j.timeout.unref();
    }
    return async function recordingRequest(req,res,url) {
        const reply=(status,data)=>res.writeHead(status,{'Content-Type':'application/json'}).end(JSON.stringify(data));
        try {
            if(url.pathname==='/api/round/begin'){
                if(job)return reply(409,{error:'Záznam už probíhá'});
                const id=randomUUID(),test=url.searchParams.has('test');
                const name=(test?'.test-':'Neon-')+new Date().toISOString().replaceAll(':','-').split('.')[0]+'-'+id.slice(0,8);
                const file=path.join(dir,name);
                const start=job={id,file,name,test,seq:0,bytes:0,busy:true};
                try{
                    await mkdir(dir,{recursive:true,mode:0o700});
                    const {bavail,bsize}=await statfs(dir);
                    if(bavail*bsize<800e6)throw Error('Málo místa na disku');
                    await writeFile(file+'.part','',{flag:'wx',mode:0o600});
                }catch(error){job=null;throw error;}
                start.busy=false;expire(start);
                return reply(200,{id});
            }
            const j=job;
            if(!j||j.id!==url.searchParams.get('id')||j.busy||String(j.seq)!==url.searchParams.get('seq'))
                return reply(409,{error:'Nesouhlasí pořadí dat'});
            j.busy=true;
            try {
                if(url.pathname==='/api/round/chunk'){
                    const data=[];let n=0;
                    for await(const b of req){
                        n+=b.length;
                        if(n>32e6||j.bytes+n>260e6)throw Error('Příliš velký záznam');
                        data.push(b);
                    }
                    if(!n)throw Error('Chybí obraz');
                    const chunk=Buffer.concat(data);
                    if(!j.seq){
                        if(chunk.toString('ascii',4,8)==='ftyp')j.format='mov';
                        else if(chunk.length>=4&&chunk.readUInt32BE(0)===0x1a45dfa3)j.format='matroska';
                        else throw Error('Neznámý formát záznamu');
                    }
                    await appendFile(j.file+'.part',chunk);
                    j.bytes+=n;j.seq++;
                    return reply(200,{bytes:j.bytes});
                }
                if(url.pathname!=='/api/round/end'||!j.seq)throw Error('Chybí záznam');
                const input=['-protocol_whitelist','file','-f',j.format,'-i',j.file+'.part'];
                const out=j.file+'.building.mp4';
                const {stdout}=await run('ffprobe',['-v','error',...input,'-select_streams','v:0',
                    '-show_entries','stream=codec_name,width,height','-of','json'],{timeout:10000});
                const [video]=JSON.parse(stdout).streams;
                if(!video?.width||video.width*video.height>16777216)throw Error('Neplatný obraz');
                const encode=video.codec_name==='h264'?['-c:v','copy']:['-c:v','libx264','-preset','veryfast','-crf','18','-pix_fmt','yuv420p'];
                await run('ffmpeg',['-nostdin','-v','error',...input,'-map','0:v:0','-map','0:a:0',...encode,
                    '-c:a','aac','-movflags','+faststart',out],{timeout:95000});
                if(!j.test)await rename(out,j.file+'.mp4');
                await discard(j);
                return reply(200,{name:j.test?null:j.name+'.mp4',size:video.width+'×'+video.height});
            }catch(error){await discard(j);throw error;}
            finally{j.busy=false;if(j===job)expire(j);}
        }catch(error){
            console.error('Round video:',error.message.slice(0,300));
            if(!res.headersSent)reply(500,{error:'Video se nepodařilo uložit'});
        }
    };
}
