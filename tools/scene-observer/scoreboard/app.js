const $=s=>document.querySelector(s);
const format=new Intl.NumberFormat('cs-CZ');
const size=25;
let rounds=[],ranked=[],byScore=false,page=0,tag='',busy=false;
const player=r=>r.initials||'Bez iniciál';
const score=r=>format.format(r.points);
function drawLeaders(){
    const items=ranked.slice(0,10).map((r,i)=>{
        const row=document.createElement('li');
        const rank=document.createElement('span');
        rank.className='rank';
        rank.textContent=(i+1)+'.';
        const name=document.createElement('b');
        name.textContent=r.initials||'Kolo #'+r.round;
        const time=document.createElement('time');
        time.textContent=r.time;
        row.title='Kolo #'+r.round+' · '+r.date+' '+r.time;
        const points=document.createElement('strong');
        points.textContent=score(r);
        row.append(rank,name,time,points);
        return row;
    });
    $('#leaders').replaceChildren(...items);
    $('.leaders').hidden=!items.length;
}
function draw(){
    const sorted=byScore?ranked:[...rounds].reverse();
    const best=ranked[0];
    $('#best').textContent=best?score(best):'—';
    $('#best').classList.toggle('long',!!best&&best.points>=10000000);
    $('#champ').textContent=best?player(best):'';
    $('#when').textContent=best?best.date+'   '+best.time:'Čekám na první kolo';
    $('#count').textContent=format.format(rounds.length);
    $('#recent').setAttribute('aria-pressed',String(!byScore));
    $('#top').setAttribute('aria-pressed',String(byScore));
    $('#number').textContent=byScore?'Pořadí':'Kolo';
    const pages=Math.ceil(sorted.length/size);
    page=Math.max(0,Math.min(pages-1,page));
    const rows=sorted.slice(page*size,(page+1)*size).map((r,i)=>{
        const tr=document.createElement('tr');
        const cell=(value)=>{
            const td=tr.insertCell();
            td.textContent=value;
            return td;
        };
        cell(byScore?(page*size+i+1)+'.':'#'+r.round);
        const name=cell(player(r));
        if(!r.initials)name.className='anon';
        if(r===best){
            const icon=$('.label svg').cloneNode(true);
            icon.setAttribute('aria-label','Rekord arény');
            name.append(icon);
            tr.className='winner';
        }
        const stamp=cell(r.date+' ');
        const time=document.createElement('time');
        time.textContent=r.time;
        stamp.append(time);
        cell(score(r));
        return tr;
    });
    $('tbody').replaceChildren(...rows);
    $('#empty').hidden=!!rounds.length;
    $('#empty').textContent='Po skončení prvního kola se výsledek zobrazí tady.';
    $('nav').hidden=pages<=1;
    $('#prev').disabled=page===0;
    $('#next').disabled=page>=pages-1;
    $('#page').textContent=(page+1)+' / '+pages;
}
async function refresh(){
    if(busy||document.hidden)return;
    busy=true;
    try{
        const r=await fetch('/results',{headers:tag?{'If-None-Match':tag}:{},signal:AbortSignal.timeout(5000)});
        if(r.status!==304){
            if(!r.ok)throw Error();
            rounds=await r.json();
            ranked=[...rounds].sort((a,b)=>b.points-a.points||a.round-b.round);
            drawLeaders();
            tag=r.headers.get('etag');
            draw();
        }
        $('#status').textContent='Aktuální';
        $('#status').className='ok';
    }catch{
        $('#status').textContent='Bez spojení';
        $('#status').className='error';
        if(!rounds.length)$('#empty').textContent='Soubor se skóre teď nelze načíst. Zkouším to znovu…';
    }finally{busy=false;}
}
$('#recent').onclick=()=>{byScore=false;page=0;draw();};
$('#top').onclick=()=>{byScore=true;page=0;draw();};
$('#next').onclick=()=>{page++;draw();};
$('#prev').onclick=()=>{page--;draw();};
document.addEventListener('visibilitychange',refresh);
setInterval(refresh,2000);
refresh();
