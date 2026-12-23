import http from 'node:http';
import {readFile} from 'node:fs/promises';
import {homedir} from 'node:os';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {createHash} from 'node:crypto';

const assets=new Map([['/','text/html'],['/style.css','text/css'],['/app.js','text/javascript'],['/slice.svg','image/svg+xml']]);
const stationFile=join(homedir(),'Movies','Neon Arena','Skore.csv');

export function parseScores(csv){
    const [header,...lines]=csv.replace(/^\uFEFF/,'').trimEnd().split(/\r?\n/);
    if(header!=='Datum;Čas;Body;Iniciály;ID kola')throw Error('Invalid header');
    return lines.map((line,i)=>{
        const fields=line.split(';');
        const [date,time,points,initials,id]=fields;
        if(fields.length!==5 || !/^\d{2}\.\d{2}\.\d{4}$/.test(date) || !/^\d{2}:\d{2}:\d{2}$/.test(time) ||
            !/^\d+$/.test(points) || !Number.isSafeInteger(Number(points)) || !/^[A-Z]{0,3}$/.test(initials) ||
            !/^\d+-\d+-\d+:\d+$/.test(id))throw Error('Invalid score row');
        return {round:i+1,date,time,points:Number(points),initials};
    });
}

export function createScoreboard(file=stationFile){
    return http.createServer(async(req,res)=>{
        res.setHeader('Cache-Control','no-store');
        res.setHeader('Content-Security-Policy',"default-src 'self'; frame-ancestors 'none'; base-uri 'none'; object-src 'none'");
        res.setHeader('X-Content-Type-Options','nosniff');
        res.setHeader('Cross-Origin-Resource-Policy','same-origin');
        const port=req.socket.localPort;
        if(!['127.0.0.1:'+port,'localhost:'+port].includes(req.headers.host))return res.writeHead(403).end();
        if(req.method!=='GET' && req.method!=='HEAD')return res.writeHead(405).end();
        try{
            const route=req.url;
            if(assets.has(route)){
                const data=await readFile(new URL(route==='/'?'index.html':route.slice(1),import.meta.url));
                res.writeHead(200,{'Content-Type':assets.get(route)+'; charset=utf-8'}).end(data);
                return;
            }
            if(route!=='/results' && route!=='/Skore.csv')return res.writeHead(404).end();
            const csv=await readFile(file,'utf8');
            const etag='"'+createHash('sha256').update(csv).digest('hex')+'"';
            if(route==='/results'&&req.headers['if-none-match']===etag)return res.writeHead(304,{ETag:etag}).end();
            const scores=parseScores(csv);
            if(route==='/Skore.csv'){
                res.writeHead(200,{'Content-Type':'text/csv; charset=utf-8','Content-Disposition':'attachment; filename="Skore.csv"'}).end(csv);
            }else res.writeHead(200,{'Content-Type':'application/json; charset=utf-8',ETag:etag}).end(JSON.stringify(scores));
        }catch{res.writeHead(503).end('Score data unavailable');}
    });
}
if(process.argv[1] && pathToFileURL(process.argv[1]).href===import.meta.url){
    const port=Number(process.env.SCOREBOARD_PORT??8897);
    createScoreboard(process.env.OBSERVER_SCORE_FILE||stationFile).listen(port,'127.0.0.1',()=>console.log('Neon Arena http://127.0.0.1:'+port+'/'));
}
