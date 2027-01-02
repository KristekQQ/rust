// Offline only. Source and regeneration instructions in MOTION.md.
import {readFileSync,writeFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
const add=(a,b)=>a.map((x,i)=>x+b[i]), sub=(a,b)=>a.map((x,i)=>x-b[i]);
const mul=(v,s)=>v.map(x=>x*s), dot=(a,b)=>a.reduce((r,x,i)=>r+x*b[i],0);
const norm=v=>mul(v,1/Math.hypot(...v));
const cross=([x,y,z],[a,b,c])=>[y*c-z*b,z*a-x*c,x*b-y*a];
const mix=(a,b,t)=>add(a,mul(sub(b,a),t));
const inv=([x,y,z,w])=>[-x,-y,-z,w];
const id=[0,0,0,1];
const qmul=([x,y,z,w],[a,b,c,d])=>[
    w*a+x*d+y*c-z*b,w*b+y*d+z*a-x*c,w*c+z*d+x*b-y*a,w*d-x*a-y*b-z*c];
function rotate(q,v){return qmul(qmul(q,[...v,0]),inv(q)).slice(0,3);}
function euler(a){
    return a.reduce((r,x,i)=>{
        const h=x*Math.PI/360,q=[0,0,0,Math.cos(h)];
        q[i]=Math.sin(h);return qmul(q,r);
    },id);
}
function decode(dir,take){
    const read=name=>readFileSync(resolve(dir,name),'utf8').replaceAll('\r','');
    const [bones,tree]=read('02.asf').split(':bonedata')[1].split(':hierarchy');
    const skeleton={};
    for(const block of bones.split(/\bbegin\b/).slice(1)){
        const fields=Object.fromEntries(block.split('\n').map(l=>l.trim().split(/\s+/)).map(([k,...a])=>[k,a]));
        const q=euler(fields.axis.slice(0,3).map(Number));
        skeleton[fields.name[0]]={q,offset:mul(fields.direction.map(Number),Number(fields.length[0])*0.0254/0.45),dof:fields.dof??[]};
    }
    for(const line of tree.trim().split('\n')){
        const [p,...children]=line.trim().split(/\s+/);
        for(const c of children)skeleton[c].parent=p;
    }
    return read(take+'.amc').split(/^\d+\s*$/m).slice(1).map(block=>{
        const values=Object.fromEntries(block.trim().split('\n').map(l=>{
            const [k,...a]=l.trim().split(/\s+/);return [k,a.map(Number)];
        }));
        const pos={root:mul(values.root.slice(0,3),0.0254/0.45)};
        const rot={root:euler(values.root.slice(3))};
        for(const [name,{q,offset,dof,parent}] of Object.entries(skeleton)){
            const angles=[0,0,0];
            dof.forEach((axis,i)=>angles['xyz'.indexOf(axis[1])]=values[name][i]);
            rot[name]=qmul(rot[parent],qmul(qmul(q,euler(angles)),inv(q)));
            pos[name]=add(pos[parent],rotate(rot[name],offset));
        }
        return {pos,rot};
    });
}
export {decode};

const clamp=(x,lo,hi)=>Math.min(hi,Math.max(lo,x));
function smooth(x){const t=clamp(x,0,1);return t*t*(3-2*t);}
function arc(from,to){
    const a=norm(from),b=norm(to);
    return norm([...cross(a,b),1+dot(a,b)]);
}
const cache=new URL('./motion.json',import.meta.url);
// Remove world travel, including calibration drift. Crossfade through the
// contact shared by two adjacent strides so position and velocity loop.
function cycle(dir,take,start,period,count){
    const frames=decode(dir,take);
    const center=({pos:p})=>mix(p.rhipjoint,p.lhipjoint,.5);
    function sample(i){
        const f=frames[start+i],p=f.pos,origin=center(f);
        const row=[sub(origin,mix(center(frames[start]),center(frames[start+period]),i/period)),
            f.rot.root,f.rot.thorax,f.rot.head];
        for(const s of ['r','l']){
            const diff=(a,b)=>sub(p[s+a],p[s+b]);
            row.push(sub(p[s+'tibia'],origin),norm(diff('foot','tibia')),
                norm(diff('humerus','clavicle')),norm(diff('radius','humerus')));
        }
        // The rig has no clavicle joints. Follow the line across the tops
        // of both sleeves so the armour inherits the shoulder swing.
        const sleeve=s=>mix(p[s+'clavicle'],p[s+'humerus'],.20);
        row.push(norm(sub(sleeve('l'),sleeve('r'))));
        return row;
    }
    const blend=(a,b,t)=>a.map((v,i)=>mix(v,b[i],t));
    function wrapped(i){
        if(i>period-6)i-=period;
        return i>=6?sample(i):blend(sample(period+i),sample(i),smooth((i+6)/12));
    }
    const rows=Array.from({length:count},(_,n)=>{
        const x=n*period/count,i=Math.floor(x);
        return blend(wrapped(i),wrapped(i+1),x-i);
    });
    const mean=mul(rows.reduce((v,r)=>add(v,r[0]),[0,0,0]),1/count);
    const shoulderAxis=norm(rows.reduce((v,r)=>add(v,r[12]),[0,0,0]));
    for(const r of rows){
        r[0]=sub(r[0],mean);
        const shoulders=rotate(arc(shoulderAxis,[1,0,0]),r.pop());
        const chest=norm(r[2]);
        r[2]=qmul(arc(rotate(chest,[1,0,0]),shoulders),chest);
    }
    return rows;
}
if(process.argv[1] && resolve(process.argv[1])===fileURLToPath(import.meta.url)){
    const dir=process.argv[2]??'output/mocap';
    const clips=[cycle(dir,'02_01',70,131,48),cycle(dir,'02_03',8,94,36)];
    writeFileSync(cache,JSON.stringify(clips,(_,v)=>typeof v==='number'?+v.toFixed(6):v)+'\n');
}

function hinge(delta,u,v,pole){
    const dir=norm(delta),d=Math.hypot(...delta);
    const along=(u*u-v*v+d*d)/(2*d);
    const bend=norm(sub(pole,mul(dir,dot(pole,dir))));
    return add(mul(dir,along),mul(bend,Math.sqrt(Math.max(0,u*u-along*along))));
}

// Rest the spine of the sword on the pauldron. In chest space the grip
// is just ahead of shoulder 7. Both walking and idle inherit these local
// rotations, so the blade follows the shoulder instead of the arm swing.
export const swordAxis=norm([-.62,.653,.439]);
export const swordSide=norm(cross([0,0,1],swordAxis));
function shoulderCarry(nodes){
    const upper=nodes[8].translation,lower=nodes[9].translation;
    const grip=[-.025,.032,.46];
    const elbow=hinge(grip,Math.hypot(...upper),Math.hypot(...lower),[-.34,-1.,-.12]);
    const arm=arc(upper,elbow),forearm=arc(lower,sub(grip,elbow));
    // Align the cutting edge upwards and the point behind the helmet.
    const pitch=25.2*Math.PI/180;
    const axis=norm([-.175,Math.sin(pitch),-Math.cos(pitch)]);
    const side=norm(cross(axis,[-1,0,0]));
    const align=arc(swordAxis,axis);
    const wrist=qmul(arc(rotate(align,swordSide),side),align);
    nodes[7].rotation=arm;
    nodes[8].rotation=qmul(inv(arm),forearm);
    nodes[9].rotation=qmul(inv(forearm),wrist);
}

// Solve knees for each skin's actual bone lengths. The armour's solid sole
// rolls around the heel at touchdown, then around the toe at push-off.
function retarget(row,t,run,hunter,nodes){
    const bind=i=>nodes[i].translation;
    const damp=(q,f)=>norm(mix(id,q,f));
    const pelvis=damp(row[1],.92);
    // Drop the loaded shoulder and keep the sword side forward. Keep the gaze
    // independent of the chest so the mask stays trained on the player.
    const torso=damp(row[2],.91),gaze=damp(row[3],.38);
    const chest=hunter?torso:qmul(torso,euler([-4,10,4]));
    const head=hunter?gaze:qmul(gaze,euler([9,2,-5]));
    const root=add(row[0],[0,run?.915:.957,0]);
    const q={1:pelvis,2:qmul(inv(pelvis),chest),3:qmul(inv(chest),head)};
    const legs=[];
    for(const i of [0,1]){
        const s=i?1:-1,h=4+i*6;
        const [ankle,foot,upper,lower]=row.slice(4+i*4);
        const phase=(t+1-i*.5)%1;
        const a=phase>.81?phase-1:phase;
        const planted=smooth((a+.09)/.09)*(1-smooth((a-(run?.245:.49))/(run?.11:.14)));
        const rawPitch=Math.atan2(-foot[1],foot[2])-.295;
        const pitch=clamp(Math.sign(rawPitch)*Math.max(0,Math.abs(rawPitch)-(run?.09:.05)),-.45,1.35);
        const pivot=pitch>0?.243:-.081;
        const floor=.127*Math.cos(pitch)+pivot*Math.sin(pitch);
        const advance=pivot*(1-Math.cos(pitch))+.127*Math.sin(pitch);
        const target=add(root,ankle);
        target[0]=s*(.111+(.40*Math.abs(ankle[0])-.019)*(1-planted));
        const swing=clamp((phase-(run?.28:.56))/(run?.72:.44),0,1);
        target[1]=floor+Math.max(.038*Math.sin(Math.PI*swing),ankle[1]+root[1]-floor-.028)*(1-planted);
        const contact=(run?.155:.338)-a*(run?2.10:1.34)+advance;
        target[2]+=(contact-target[2])*planted;
        const hip=rotate(pelvis,bind(h)),u=Math.hypot(...bind(h+1)),v=Math.hypot(...bind(h+2));
        const [dx,,dz]=sub(sub(target,root),hip);
        root[1]=Math.min(root[1],target[1]-hip[1]+Math.sqrt(Math.max(0,(u+v-.002)**2-dx*dx-dz*dz)));
        legs.push({h,s,hip,u,v,target,pitch});
        if(!hunter && i===1){
            const arm=arc(bind(h+4),add(upper,[.195,0,-.1]));
            const forearm=arc(bind(h+5),add(lower,[-.08,.06,.105]));
            q[h+3]=qmul(inv(chest),arm);
            q[h+4]=qmul(inv(arm),forearm);
        }
    }
    for(const {h,s,hip,u,v,target,pitch} of legs){
        const delta=sub(sub(target,root),hip);
        const knee=hinge(delta,u,v,[s*.18,0,1]);
        const thigh=arc(bind(h+1),knee),shin=arc(bind(h+2),sub(delta,knee));
        q[h]=qmul(inv(pelvis),thigh);
        q[h+1]=qmul(inv(thigh),shin);
        q[h+2]=qmul(inv(shin),euler([pitch*180/Math.PI,s*4,0]));
    }
    return {root,q};
}
export function motionClips(nodes,accessor,name){
    if(!/^(sentry|hunter)(-far)?$/.test(name))return;
    if(name.startsWith('sentry'))shoulderCarry(nodes);
    return JSON.parse(readFileSync(cache,'utf8')).map((rows,index)=>{
        const frames=rows.map((r,i)=>retarget(r,i/rows.length,index,name.startsWith('hunter'),nodes));
        frames.push(frames[0]);
        const duration=index?2.10/3.15:1.34/1.48;
        const input=accessor(frames.map((_,i)=>i*duration/rows.length),1,true);
        const channels=[],samplers=[];
        function track(node,path,data){
            const output=accessor(data.flat(),data[0].length);
            channels.push({sampler:samplers.length,target:{node,path}});
            samplers.push({input,output,interpolation:'LINEAR'});
        }
        track(1,'translation',frames.map(f=>f.root));
        for(const k of Object.keys(frames[0].q))track(+k,'rotation',frames.map(f=>f.q[k]));
        return {name:index?'Run':'Walk',channels,samplers};
    });
}
