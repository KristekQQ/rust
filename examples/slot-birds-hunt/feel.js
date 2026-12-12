export function createFeel(engine){
    const get=id=>document.getElementById(id);
    const glance=get('glance'),readout=get('readout'),result=get('result');
    let active=[];
    function showReadout(show){
        readout.hidden=!show || !result.hidden;
        glance.setAttribute('aria-pressed',String(!readout.hidden));
    }
    glance.onclick=()=>showReadout(readout.hidden);
    return {
        update(score,seconds){
            const time=Math.floor(seconds/60)+':'+String(seconds%60).padStart(2,'0');
            if(get('remaining').textContent!==time)get('remaining').textContent=time;
            const points=score+' bodů';
            if(get('running').textContent!==points)get('running').textContent=points;
        },
        hit(pos,points,mult){
            const el=document.createElement('div'),num=document.createElement('strong'),factor=document.createElement('em');
            el.className='hit';num.textContent='+'+points;
            factor.textContent='×'+mult.toLocaleString('cs-CZ');
            el.append(num,factor);get('feedback').append(el);
            el.onanimationend=()=>el.remove();
            active.push({el,pos});
        },
        tick(){
            active=active.filter(({el})=>el.isConnected);
            for(const {el,pos} of active){
                const uv=engine.worldToScreen(pos);
                el.hidden=!uv;
                if(uv){el.style.left=100*uv[0]+'%';el.style.top=100*uv[1]+'%';}
            }
        },
        finish(score,best){
            for(const {el} of active)el.remove();
            get('total').textContent=score;
            result.querySelector('.best').textContent=score?'Nejlepší oblouk   ×'+best.toLocaleString('cs-CZ'):'';
            result.hidden=false;showReadout(false);glance.disabled=true;
        },
        restart(){result.hidden=true;glance.disabled=false;showReadout(false);}
    };
}
