export const gripNames=['Levé rameno','Pravé rameno','Levá holeň','Pravá holeň','Levé stehno','Pravé stehno','Pánev','Hrudník','Hlava','Levé předloktí','Pravé předloktí','Levá dlaň','Pravá dlaň','Levá bota','Pravá bota'];
/** Optional display of paths projected by the Rust contact inspector. */
export function createInspector(){
    const svg=/** @type {SVGSVGElement} */(document.querySelector('#volumes'));
    const toggle=/** @type {HTMLButtonElement} */(document.getElementById('boxes'));
    const list=/** @type {HTMLElement} */(document.getElementById('layerList'));
    const probe=/** @type {HTMLElement} */(document.getElementById('probe'));
    const keys=Array.from(document.querySelectorAll(/** @type {'button'} */('button[data-layer]')));
    const params=new URLSearchParams(location.search);
    let mask=(Number(params.get('debug'))&63)||2;
    let open=params.has('debug');
    let activeArea=false;
    /** @type {SVGGElement[]} */
    const groups=[];
    function sync(){
        toggle.setAttribute('aria-expanded',String(open));
        if(!open||!mask){probe.hidden=true;svg.replaceChildren();groups.length=0;activeArea=false;}
        list.hidden=!open;
        for(const b of keys)b.setAttribute('aria-pressed',String(!!(mask&Number(b.dataset.layer))));
    }
    sync();
    /** @param {()=>void} refresh */
    function bind(refresh){
        toggle.onclick=()=>{open=!open;sync();refresh();};
        for(const b of keys)b.onclick=()=>{mask^=Number(b.dataset.layer);sync();refresh();};
    }
    /** @param {import('../../js/engine.d.ts').DuelShapes} info */
    function draw(info){
        const {paths,trace,measure}=info;
        for(const [i,[kind,edges,fill]] of paths.entries()){
            if(!groups[i]){
                const ns='http://www.w3.org/2000/svg';
                const g=document.createElementNS(ns,'g');
                g.append(document.createElementNS(ns,'path'),document.createElementNS(ns,'path'));
                svg.append(g);groups.push(g);
            }
            const group=groups[i];
            group.setAttribute('class',kind);
            group.children[0].setAttribute('d',fill);
            group.children[1].setAttribute('d',edges);
        }
        while(groups.length>paths.length)groups.pop()?.remove();
        activeArea=!!measure&&paths.some(p=>p[0]==='danger');
        const lines=[];
        if(info.pick||mask&32)lines.push(trace?(info.pick?'Sonda · ':'Poslední hák · ')+gripNames[trace[4]]+' · BVH '+trace[1]+'/'+trace[0]+' uzlů · '+trace[2]+' z '+trace[3]+' trojúhelníků k testu':info.pick?'Sonda · mimo povrch obra':'BVH · čekám na zamíření');
        else if(mask&2)lines.push('Kliknutím na obra ověříš úchyt');
        if(mask&3)lines.push('Zlatá pečeť · slabina pouze na zátylku');
        if(mask&8){
            const status=paths.some(p=>p[0]==='danger')?'Aktivní zásah':paths.some(p=>p[0]==='forecast')?'Příprava útoku':paths.some(p=>p[0]==='spent')?'Zásah vyhodnocen':'';
            if(status||measure){
                const size=measure?' · r '+measure[0].toFixed(2)+' m · výška '+measure[1].toFixed(2)+' m'+(measure[2]>0?' · '+Math.round(measure[2])+'°':' · koule'):'';
                lines.push((status+size).replaceAll('.',','));
            }
        }
        probe.hidden=!lines.length;
        probe.textContent=lines.join('\n');
    }
    return {bind,draw,get activeArea(){return activeArea;},get mask(){return open&&mask&&!document.body.classList.contains('clean')?mask:0;}};
}
