// Blade-space finish for the Thalassa pair. Generated offline and packed
// inside the GLB. u spans the cutting edges, v runs from the tang to the tip.
import {PNG} from 'pngjs';

const sat=x=>Math.max(0,Math.min(1,x));
const {sin,cos,abs,exp}=Math;
const gleam=x=>exp(-x*x);
const fade=(a,b,t)=>a.map((x,i)=>x+(b[i]-x)*sat(t));
const shade=(a,v)=>a.map(x=>x*v);

export function bladeFinish(crimson){
    const width=192,height=768;
    const png=new PNG({width,height});
    const body=crimson?[46,47,63]:[146,174,197];
    const trim=crimson?[247,161,75]:[255,216,139];
    const fire=crimson?[255,40,26]:[53,220,255];
    const light=crimson?[255,185,104]:[207,255,255];
    let seed=3411;
    const noise=()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296)-.5;
    for(let i=0;i<width;i++){
        const x=2*(i+.5)/width-1,u=abs(x);
        const grain=noise()*5;
        for(let j=0;j<height;j++){
            const t=(j+.5)/height;
            const y=t+.065*x;
            const glint=gleam((y-.24)*15)+.85*gleam((y-.73)*11)+.4*gleam((y-.63)*26);
            const flow=x*37+3.1*sin(17*t+4*x)+1.4*cos(32*t+6*x)+.7*sin(x*18+23*t);
            const folds=sin(flow)+sin(2.2*flow)+.6*sin(3*flow+.65*sin(17*x+8*t));
            let c=shade(body,(x>0?.67:1.04)+.31*glint+.085*folds+.18*cos(x*8+t*4));
            const bevel=.71+.038*sin(36*t)+.014*cos(89*t);
            if(u>bevel){
                const k=(u-bevel)/(1-bevel);
                c=shade([206,224,246],.63+.32*k+.28*glint+.12*cos(t*19+x*6)+.06*folds);
                if(k<.09)c=shade(body,.56);
                if(k>.82)c=[249,250,255];
            }
            // Recessed fuller, wire inlay and a forked incandescent core.
            const channel=.23*sat((.91-t)*4);
            if(u<channel)c=shade([18,18,28],.75+.29*folds);
            if(abs(u-channel)<.022&&t<.9)c=shade(trim,.66+.35*glint);
            const line=abs(u-.137*sat((.58-t)*3));
            const strength=sat((.91-t)*14);
            c=fade(c,fire,strength*(gleam(line*9)*.47+gleam(line*28)));
            c=fade(c,light,strength*gleam(line*56));
            const fan=.28+.38*sat(1-t/.32)**2;
            if(t<.32&&abs(u-fan)<.027)c=shade(trim,.82+glint*.25);
            // Engraved branches near the ricasso, with a bright lip on one side.
            for(let k=0;k<4;k++){
                const along=t-k*.048;
                if(along<0||along>.118)continue;
                const d=u-(.65-.36*(along/.118)**.64);
                if(abs(d)<.027)c=d<0?[40,26,24]:trim;
            }
            const n=grain+noise()*9;
            const index=(j*width+i)*4;
            for(let k=0;k<3;k++)png.data[index+k]=Math.round(255*sat((c[k]+n)/255));
            png.data[index+3]=255;
        }
    }
    return PNG.sync.write(png,{colorType:2});
}

// Radial chasing on the player-facing surface. Continuous XY coordinates
// through the centre avoid a polar seam under the shield grip.
export function shieldFinish(){
    const size=384,png=new PNG({width:size,height:size});
    let seed=93;
    for(let i=0;i<size*size;i++){
        const x=(i%size+.5)*2/size-1,y=(Math.floor(i/size)+.5)*2/size-1;
        const r=Math.hypot(x,y),a=Math.atan2(y,x);
        const point=Math.abs((a*8/Math.PI+10.5)%1-.5)*2;
        const bevel=cos(17*a+2*sin(34*r))+sin(65*r+4*cos(16*a));
        const sparkle=.72+.27*sin(5*a+2.6*r)+.17*bevel;
        const gold=shade([255,187,86],sparkle);
        const bronze=shade([152,83,42],1+.15*bevel);
        const ray=.49+(1-point)*(.215+.052*cos(8*a));
        const border=.82-.077*point;
        let c=shade([46,52,67],.78+.09*bevel+.2*point+.25*cos(4*a-3*r));
        if(r<ray)c=shade([113,22,32],.73+.16*bevel+.56*point);
        if(r<.375)c=shade([35,23,26],.92+.19*cos(18*a));
        if(r>.382&&r<.433)c=bronze;
        if(abs(r-.423)<.007||abs(r-.376)<.007)c=gold;
        if(r>.439&&r<ray-.029&&point<.46)c=shade(bronze,.65+.3*point);
        if(abs(r-ray)<.013||abs(r-border)<.008)c=gold;
        if(abs(r-ray-.019)<.006||abs(r-border+.018)<.006)c=bronze;
        if(r>.83)c=shade([62,29,25],1+.25*bevel);
        if(abs(r-.846)<.006 || abs(r-.887)<.012)c=gold;
        if(r>.835&&r<.883&&cos(64*a)>.47)c=bronze;
        const noise=(((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296)-.5)*20;
        for(let k=0;k<3;k++)png.data[i*4+k]=Math.round(255*sat((c[k]+noise)/255));
        png.data[i*4+3]=255;
    }
    return PNG.sync.write(png,{colorType:2});
}
