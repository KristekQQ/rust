// One-time asset import. The ordinary scene bake uses the finished texture.
// Fire.ogv by Cary Bass, public domain. See FIRE.md for source and command.
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {readFileSync,writeFileSync} from 'node:fs';
import {PNG} from 'pngjs';
import {atlas} from './fire.mjs';

const file=process.argv[2];
if(!file||createHash('sha256').update(readFileSync(file)).digest('hex')!==
    '1944cbd39abcafeba51d4a1296724de776852e8cae62dc490466bbc5716a380f')
    throw Error('Expected the original Fire.ogv from FIRE.md');
const {tile,columns,rows,frames:count}=atlas;
const width=columns*tile,height=rows*tile;
const image=new PNG({width,height});
const blend=8,stride=3*tile*tile;
// Build motion-compensated samples before reducing resolution. A plain
// fps conversion repeats source frames and brings back the old hitch.
const interpolate='minterpolate=fps=48:mi_mode=mci:mc_mode=aobmc:me_mode=bidir:vsbmc=1:mb_size=8:search_param=16:scd=none';
const rgb=execFileSync('ffmpeg',['-v','error','-ss','2.50','-i',file,'-an',
    '-vf',`crop=336:352:54:20,${interpolate},scale=${tile}:${tile}:flags=lanczos,vflip`,
    '-frames:v',String(count+blend),'-pix_fmt','rgb24','-f','rawvideo','-'],
    {maxBuffer:stride*(count+blend+1)});
if(rgb.length!==stride*(count+blend))throw Error('Incomplete flame sequence');
const clamp=x=>Math.min(1,Math.max(0,x));
const write=(x,y,r,g,b,a)=>{
    const i=4*(y*width+x);
    image.data[i]=Math.round(255*clamp(r));image.data[i+1]=Math.round(255*clamp(g));
    image.data[i+2]=Math.round(255*clamp(b));image.data[i+3]=Math.round(255*clamp(a));
};
for(let f=0;f<count;f++){
    const offsetX=f%columns*tile,offsetY=Math.floor(f/columns)*tile;
    // Crossfade the short tail into the head; all other frames are intact.
    const tail=Math.max(0,1-(f+.5)/blend);
    for(let y=0;y<tile;y++)for(let x=0;x<tile;x++){
        const i=f*stride+3*(y*tile+x);
        const sample=k=>((1-tail)*rgb[i+k]+(tail?tail*rgb[count*stride+i+k]:0))/255;
        const r=sample(0),g=sample(1),b=sample(2);
        // Remove the night sky and unpremultiply the bright fringes.
        const alpha=clamp((r-.055)*1.12);
        const edge=clamp(Math.min(x,tile-1-x,tile-1-y)/10)*clamp(y/15);
        const divisor=Math.max(.08,r);
        write(x+offsetX,y+offsetY,1,Math.max(.15,g/divisor),b/divisor,alpha*edge);
    }
}
writeFileSync(new URL('flare.png',import.meta.url),PNG.sync.write(image));
