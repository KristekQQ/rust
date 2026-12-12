import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';

// Use the same application shell and control module as the station.
export function dashboard(root, arena, hasStation) {
    const shared=resolve(root,'tools/scene-observer');
    const template=readFileSync(resolve(shared,'index.html'),'utf8');
    const game=readFileSync(resolve('examples',arena,'observer.html'),'utf8');
    const stats=game.match(/<details[\s\S]*?<\/details>/)?.[0]??'';
    const page=template.replace(' ovoce + ',' ptáků + ').replace(' půlek · ',' úlovků · ').replace(' meče + ',' ovladače + ')
        .replace('</div><div class="view-actions">','<button data-camera="mill" aria-pressed="false">Mlýn</button><button data-camera="scale" aria-pressed="false">Váha</button></div><div class="view-actions">')
        .replace('src="./view.html?camera=side"','src="./view.html?camera=side" allow="autoplay; fullscreen"')
        .replace('</main>',stats+'</main>')
        .replace('</body>','<script type="module" src="/examples/'+arena+'/observer-dashboard.js"></script></body>');
    return (req,res,url,latest)=>{
        const local=hasStation && req.socket.remoteAddress==='127.0.0.1' && req.headers.host.split(':')[0]==='127.0.0.1';
        const path=url.pathname;
        if(path==='/' || (path==='/tools/scene-observer/' && !url.searchParams.has('viewer'))){
            const mode=local?'&camera=external&feed=mobile&iphone=1&operator=1&record=1':'';
            res.writeHead(302,{Location:'/tools/scene-observer/?viewer=1&source=native&backend=webgl&tv=1'+mode}).end();
        } else if(path==='/api/calibration'||path==='/api/station-camera'){
            const floor=latest && {...latest};
            if(floor && !local){delete floor.controllerSamples;delete floor.controllerRun;}
            const data=path==='/api/calibration' ?
                {enabled:Boolean(local),storedCapture:local?JSON.parse(readFileSync(process.env.IPHONE_PROFILE)).floor:null,capture:floor?{...floor,state:'complete',alignmentRequired:!floor.aligned}:null} :
                {pose:local && url.searchParams.get('feed')==='mobile'?JSON.parse(readFileSync(process.env.IPHONE_PROFILE)).pose:null};
            res.writeHead(200,{'Content-Type':'application/json','Cache-Control':'no-store'}).end(JSON.stringify(data));
        } else if(path==='/tools/scene-observer/'){
            res.writeHead(200,{'Content-Type':'text/html; charset=utf-8'}).end(page);
        } else if(path==='/tools/scene-observer/view.html'){
            res.writeHead(200,{'Content-Type':'text/html; charset=utf-8'}).end(game);
        } else return false;
        return true;
    };
}
