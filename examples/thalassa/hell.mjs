// Tileable volcanic crust for the lake below the bridges.
// Periodic domain warping breaks up straight Voronoi edges.
import {PNG} from 'pngjs';
import {writeFileSync} from 'node:fs';

export function bakeMagma(){
    const n=512, texture=new PNG({width:n,height:n});
    let seed=774;
    const random=()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/2**32);
    const field=Array.from({length:256},()=>[random(),random()]);
    const at=(i,j,s)=>field[(i+s*4)%s+((j+s*4)%s)*s];
    function noise(x,y,s){
        const i=Math.floor(x*s),j=Math.floor(y*s),u=x*s-i,v=y*s-j;
        const row=k=>at(i,k,s)[0]*(1-u)+at(i+1,k,s)[0]*u;
        return row(j)*(1-v)+row(j+1)*v-.5;
    }
    function crack(x,y,s){
        const i=Math.floor(x*s),j=Math.floor(y*s);
        let a=10,b=10;
        for(let l=j-1;l<=j+1;l++)for(let k=i-1;k<=i+1;k++){
            const [u,v]=at(k,l,s),d=(k+u-x*s)**2+(l+v-y*s)**2;
            if(d<a){b=a;a=d;}else if(d<b)b=d;
        }
        return Math.sqrt(b)-Math.sqrt(a);
    }
    const ramp=[[20,11,21],[59,15,20],[159,24,7],[242,49,6],[255,113,8],[255,191,26],[255,234,121]];
    for(let i=0;i<n;i++)for(let j=0;j<n;j++){
        const x=i/n,y=j/n;
        const warp=(x,y)=>.14*noise(x,y,4)+.049*noise(x,y,9)+.025*noise(x,y,16)+.008*noise(x*4,y*4,16);
        const u=x+warp(x,y),v=y+warp(y,x);
        const grain=noise(x*6,y*6,16)+random()*.23;
        const heat=1.5+3.1*noise(u,v,6)+grain+3.5*Math.exp(-crack(u,v,7)*10)+1.4*Math.exp(-crack(v,u,16)*37);
        const t=Math.max(0,Math.min(5.999,heat)),k=Math.floor(t);
        const rgb=ramp[k].map((c,b)=>Math.round(c+(ramp[k+1][b]-c)*(t-k)));
        texture.data.set([...rgb,255],4*(i+n*j));
    }
    writeFileSync(new URL('lava.png',import.meta.url),PNG.sync.write(texture,{colorType:2}));
}

// A small, top-projected bed of coals. Distort the fracture network at
// multiple scales; the centres of individual pieces retain cool ash.
export function bakeCharcoal(){
    const n=256,texture=new PNG({width:n,height:n});
    let seed=18043;
    const random=()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/2**32);
    const grid=Float32Array.from({length:65536},random);
    const value=(x,y)=>grid[(x&255)+256*(y&255)];
    const mix=(a,b,t)=>a+(b-a)*t;
    const clamp=t=>Math.max(0,Math.min(1,t));
    function noise(x,y){
        const i=Math.floor(x),j=Math.floor(y);
        const row=k=>mix(value(i,k),value(i+1,k),x-i);
        return mix(row(j),row(j+1),y-j)-.5;
    }
    function crack(x,y){
        const i=Math.floor(x),j=Math.floor(y);
        let a=10,b=10,temperature=0;
        for(let l=j-1;l<=j+1;l++)for(let k=i-1;k<=i+1;k++){
            const d=(k+value(k,l)-x)**2+(l+value(l+65,k)-y)**2;
            if(d<a){b=a;a=d;temperature=value(k+73,l+29);}else if(d<b)b=d;
        }
        return [Math.sqrt(b)-Math.sqrt(a),temperature];
    }
    // A white corner carries the other untextured lights in this batch.
    const ramp=[[13,9,16],[47,32,36],[104,17,9],[211,31,3],[255,83,4],[255,172,26],[255,240,143]];
    for(let i=0;i<n;i++)for(let j=0;j<n;j++){
        const x=i/n,y=j/n,r=Math.hypot(x-.5,y-.5)*2;
        const warp=(u,v)=>.083*noise(u*8,v*8)+.026*noise(u*25,v*25)+.009*noise(u*85,v*85);
        const u=x+warp(x,y),v=y+warp(y,x);
        const [d,temp]=crack(u*10,v*9);
        const [f]=crack(u*21+8,v*26+6);
        const grain=noise(x*91,y*91)+random()*.3;
        const core=clamp(1.47-1.92*r+noise(u*4,v*4)*.68);
        const fissure=3.45*Math.exp(-d*13)+1.85*Math.exp(-f*22);
        const heat=.15+.82*temp+core*(2.5+temp)+grain*.64+fissure*(.48+temp*.56+.37*core);
        const t=Math.max(0,Math.min(5.999,heat)),k=Math.floor(t);
        const ash=clamp(grain+noise(u*25,v*33)-.16)*clamp(2-t)*56;
        const rgb=ramp[k].map((c,b)=>r>1.15?255:Math.round(mix(c,ramp[k+1][b],t-k)+ash));
        texture.data.set([...rgb,255],4*(i+n*j));
    }
    writeFileSync(new URL('charcoal.png',import.meta.url),PNG.sync.write(texture,{colorType:2}));
}
