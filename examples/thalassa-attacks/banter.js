// Two lines before the swing, two for the landing if that cut ends the duel.
// Four beats per chapter in the reference porcelain fight (seed 17).
const chapters=[
    [
        ['KDE JE SAKRA','BOSS?!', 'Á…','TADY.'],
        ['ZASE JSEM SE','SEK!', 'TENTOKRÁT','SCHVÁLNĚ.'],
        ['KLONY?','ŽEROU FPS!', 'TAKŽE…','SÓLO.'],
        ['DEJ MU JEŠTĚ','10× HP!', 'EHM…','POZDĚ.'],
    ],[
        ['MÁM TEN MEČ','OBRÁCENĚ?', 'ASI','NE.'],
        ['SÍLA PŘES','9 000!', 'TO BYL','PING.'],
        ['POČKEJ…','ZAS SLOUP?!', 'AHA.','KRK.'],
        ['TAK A TEĎ…','LEHNI!', 'STÍNE…','VSTAŇ!'],
    ],[
        ['TOHLE JE','PEKLO?!', 'TAK','PŘITOP!'],
        ['KDE MÁŠ','HITBOX?!', 'UŽ HO','VIDÍM.'],
        ['JE TO UŽ','V BRÝLÍCH?', 'A KOLIK','FPS?!'],
        ['POSLEDNÍ','POKUS…', 'EASY','ZA MĚ.'],
    ],
];

/** Reuse the two handed versions of each balloon. Only the tail flips.
 * @param {HTMLElement} host @param {'quip'|'retort'} kind */
async function balloon(host,kind){
    const response=await fetch(new URL(kind+'.svg',import.meta.url));
    if(!response.ok)throw Error('Chybí soubor '+kind+'.svg');
    const art=new DOMParser().parseFromString(await response.text(),'image/svg+xml');
    const title=art.querySelector('title');
    const lines=art.querySelectorAll('text');
    if(!title||lines.length!==2)throw Error('Neplatná bublina '+kind);
    const sides=['','Right'].map(suffix=>{
        const img=new Image();
        img.id=kind+suffix;
        img.hidden=true;
        host.append(img);
        return img;
    });
    const widths=kind==='quip'?[390,345]:[343,337];
    const serial=new XMLSerializer();
    return {
        /** @param {string} top @param {string} bottom */
        print(top,bottom){
            const text=top+' '+bottom;
            title.textContent=text;
            lines.forEach((line,i)=>{
                const word=i?bottom:top;
                line.textContent=word;
                const em=Number(line.getAttribute('font-size'));
                line.setAttribute('textLength',String(Math.min(widths[i],Math.round(word.length*em*.72))));
            });
            const url='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(serial.serializeToString(art));
            sides.forEach((img,i)=>{
                img.alt=text;
                img.src=url+(i?'#right':'');
            });
        },
        sides
    };
}

/** @param {HTMLElement} host */
export async function createBanter(host){
    const [before,after]=await Promise.all([balloon(host,'quip'),balloon(host,'retort')]);
    const lines=chapters.flat();
    let active=-1;
    // Load the next pair while the hunter is still flying. Seeking the same
    // contact always shows the same line, even when skipping the approach.
    return (/** @type {import('../../js/engine.d.ts').DuelState} */ s)=>{
        const chapter=(s.round-1)%chapters.length;
        // A lethal strike has already incremented weakHits when its reply runs.
        const hit=Math.max(0,(s.team?.[0].weakHits??s.weakHits)-Number(s.boss===0));
        const index=(chapter*chapters[0].length+hit)%lines.length;
        if(index!==active){
            const [lead,punch,setup,reply]=lines[index];
            before.print(lead,punch);
            after.print(setup,reply);
            active=index;
        }
        return (s.retort?after:before).sides;
    };
}
