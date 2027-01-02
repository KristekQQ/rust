// The same authored rectangles generate the street lattice, roof planes and
// the rigid blocks shared by the two eyes. All lengths are in metres.
import { PNG } from 'pngjs';
import { writeFileSync } from 'node:fs';

const grid = [65, 61, 19, 20, 12];
const [pitchX,pitchZ,cols,rows,clearance] = grid;
const [halfX,halfZ] = [640,630];
const [blockX,blockZ] = [pitchX/2-clearance,pitchZ/2-clearance];
const plans = [
    // Eave levels, roof rise, lane offsets and a landmark corner.
    [[12,19,15,23],[4,5,0,4],-2,1,-1],
    [[22,15,11,17],[0,4,4,5],1,-1,0],
    [[16,23,19,12],[5,4,5,0],-1,-2,-1],
    [[19,12,25,15],[4,4,0,4],2,2,2],
    [[25,15,12,19],[5,4,4,0],0,0,-1],
];
const hash=(x,z)=>((Math.imul(x+561,2654435761)^Math.imul(z+218,1597334677))>>>0)/4294967296;

// One material per block. Windows, iron bars, eaves, masonry and tiles cost
// no extra triangles or transparent passes, even at the edge of the city.
function townAtlas(){
    const n=512, png=new PNG({width:2*n,height:2*n});
    for(let j=0;j<2*n;j++)for(let i=0;i<2*n;i++){
        const u=(i%n)/n,v=(j%n)/n;
        const x=u*5,y=v*5, k=Math.floor(x), l=Math.floor(y);
        const a=x-k,b=y-l, d=Math.abs(a-.5);
        const rand=hash(k*17+l,7-l*3);
        const grain=15*(hash(i,j)-.5)+7*(hash(i>>2,j>>2)-.5)+9*(hash(i>>5,j>>5)-.5);
        let c=[239,221,186],light=1;
        if(j>=n && i<n){
            const row=Math.floor(v*30), tile=u*34+row%2*.5, h=v*30-row, f=tile%1;
            c=[252,216,195];
            light=(.69+.20*hash(Math.floor(tile),row)+.12*Math.cos((f-.28)*6.28));
            if(h<.08||f<.04)light*=.50;
            if(h>.9)light*=1.13;
        }else if(j>=n){
            const row=Math.floor(v*22), stone=u*12+row%2*.5;
            c=[225,218,202];
            light=.82+.17*hash(Math.floor(stone),row);
            if((v*22)%1<.046||stone%1<.02)light*=.5;
            else if((v*22)%1<.11)light*=1.09;
        }else{
            // Sandstone arcades below narrow windows and dark timber frames.
            const timber=i<n;
            const door=l===4 && k===2;
            if(!timber)c=[236,225,199];
            if(l===4){
                c=[173,167,151];
                const block=(x*3+Math.floor(b*6)*.5)%1;
                if((b*6)%1<.063||block<.042)light*=.72;
            }
            if(timber && l<4){
                if(d>.445 || b<.073 || (l===0&&b<.15))c=[90,70,54];
                if(k%2===0&&Math.abs(d-.47*Math.abs(2*b-1))<.042)c=[130,98,72];
            }
            if(!timber && (d>.464||b<.044))c=[183,168,143];
            if(b<.11)light*=.7+b*2;
            const w=door ? .295 : .169, top=door ? .21 : .255, bottom=door?1:.791;
            const crown=top+.112*(d/w)**2;
            if(d<w+.077 && b>crown-.088 && b<bottom+.073){
                c=timber?[126,95,66]:[172,153,129];
                if(d<w+.037 && b>crown-.039 && b<bottom+.036)c=[228,202,158];
                if(d<w && b>crown && b<bottom){
                    c=door?[69,49,39]:rand>.82?[155,111,63]:[44,54,59];
                    if(!door && b<.54 && rand<.82)c=[63,78,82];
                    if(d<.015 || (Math.abs(b-.51)<.019&&!door))c=door?[33,29,25]:[137,122,93];
                    if(door && ((a*14)%1<.095||Math.abs(b-.62)<.03))c=[42,33,28];
                    if(b<crown+.053||d>w-.031)light*=.47;
                }
            }
            if(!door && b>.33 && b<.792 && d>.226 && d<.345 && (timber||rand>.58)){
                c=rand>.52?[69,100,95]:[114,65,46];
                if(b*12%1<.22)light*=.55;
            }
            if(!door && b>.79 && b<.865 && d<.285)c=b>.835?[98,87,72]:[244,224,182];
            if(v<.034)light*=.41+v*16;
            if(v>.95)light*=1-(v-.95)*10;
        }
        const offset=(i+2*n*j)*4;
        for(let a=0;a<3;a++)png.data[offset+a]=Math.max(0,Math.min(255,Math.round(c[a]*light+grain)));
        png.data[offset+3]=255;
    }
    writeFileSync(new URL('city-masonry.png',import.meta.url),PNG.sync.write(png,{colorType:2}));
}

const plaster=['f8e6d6','f4f3e7','f0caac','dddacd','efd6ae','ded4c5'];
const tiles=['b95136','c35c3c','a34b38','974637','718782','6a7779','bd6746'];
const warm='dec9a7', trim='b9a588', shadow='534637';

export function block({group,face,solid,shapes}, plan, name) {
    const [heights,rises,alleyX,alleyZ,spire]=plans[plan];
    const g=group(name);
    function surface(tint,tile,points,coords=[[0,1],[1,1],[1,0],[0,0]]){
        const at=g.positions.length/3;
        face(tint,...points);
        for(let k=0;k<points.length;k++){
            const [u,v]=coords[k];
            g.uv[(at+k)*2]=(tile%2+.006+.988*u)/2;
            g.uv[(at+k)*2+1]=((tile>>1)+.006+.988*v)/2;
        }
    }
    function walls(x,z,w,d,y,h,color,tile,cap=false){
        const bottom=[[-1,1],[1,1],[1,-1],[-1,-1]].map(([a,b])=>[x+a*w/2,y,z+b*d/2]);
        const top=bottom.map(([a,_,b])=>[a,y+h,b]);
        for(let j=0;j<4;j++){
            const next=(j+1)%4;
            surface(color,tile,[bottom[j],bottom[next],top[next],top[j]]);
        }
        if(cap)surface(color,3,top);
    }
    for(let corner=0;corner<4;corner++){
        const west=corner%2===0,north=corner<2;
        const x0=west?-blockX+.3:alleyX+2.7, x1=west?alleyX-2.7:blockX-.3;
        const z0=north?-blockZ+.3:alleyZ+2.45, z1=north?alleyZ-2.45:blockZ-.3;
        const x=(x0+x1)/2,z=(z0+z1)/2,w=x1-x0,d=z1-z0;
        const h=heights[corner],rise=rises[corner],paint=plaster[(plan*3+corner)%plaster.length];
        const roof=tiles[(plan*3+corner*2)%tiles.length];
        walls(x,z,w,d,0,h,paint,(corner+plan)%2);
        solid(x,0,z,w,h,d);
        walls(x,z,w+.14,d+.14,0,.53,trim,3);
        walls(x,z,w+.29,d+.29,h-.36,.36,shadow,3);
        if(rise){
            // Two wide gables. Only the inclined planes and end faces are
            // collidable; a hook on a ridge never hovers over an empty AABB.
            const across=(corner+plan)%2===0;
            const a=(across?w:d)/2+.14, b=(across?d:w)/2+.14;
            const pt=(i,j,y)=>across?[x+i*a,h+y,z+j*b]:[x+j*b,h+y,z-i*a];
            for(const sign of [-1,1]){
                const quad=[pt(-1,sign,0),pt(1,sign,0),pt(1,0,rise),pt(-1,0,rise)];
                surface(roof,2,sign===1?quad:quad.toReversed());
                const end=[pt(sign,1,0),pt(sign,-1,0),pt(sign,0,rise)];
                surface(paint,3,sign===1?end:end.toReversed(),[[0,1],[1,1],[.5,0]]);
            }
            solid(x,h,z,w+.28,rise,d+.28);
            const hull=shapes.at(-1);
            for(const sign of [-1,1]){
                const slope=sign*rise/b;
                hull.planes.push({x:across?0:slope,y:1,z:across?slope:0,d:h+rise+slope*(across?z:x)});
            }
            walls(x,z,across?w+.37:.42,across ? .42 : d+.37,h+rise-.13,.26,roof,3,true);
            if(corner!==1){
                const cx=x+.19*w,cz=z-.19*d;
                const start=h+rise*.55;
                walls(cx,cz,1.22,1.19,start,rise*.45+1.86,'b89378',3,true);
                solid(cx,start,cz,1.22,rise*.45+1.86,1.19);
            }
        }else{
            // Flat roof for braking and a broad lip for the next launch.
            surface(warm,3,[[x0-.145,h,z1+.145],[x1+.145,h,z1+.145],[x1+.145,h,z0-.145],[x0-.145,h,z0-.145]]);
            if(corner===spire){
                const top=h+11;
                walls(x,z,7,7,h,11,'eee5ce',1,true);
                solid(x,h,z,7,11,7);
                walls(x,z,7.77,7.77,top-.63,.72,warm,3,true);
                const sides=[[-1,1],[1,1],[1,-1],[-1,-1]].map(([i,j])=>[x+i*4,top,z+j*4]);
                for(let k=0;k<4;k++)surface('508986',2,[sides[k],sides[(k+1)%4],[x,top+9,z]],[[0,1],[1,1],[.5,0]]);
                solid(x,top,z,8,9,8);
                for(const sign of [-1,1])for(const axis of [0,1]){
                    const slope=sign*9/4;
                    shapes.at(-1).planes.push({x:axis?slope:0,y:1,z:axis?0:slope,d:top+9+slope*(axis?x:z)});
                }
            }
        }
    }
}

export function cityBlocks(geometry,store){
    townAtlas();
    const {shapes}=geometry;
    return plans.map((_,i)=>{
        const name='city-block-'+i;
        block(geometry,i,name);
        store(name);
        return {name,hulls:shapes.splice(0),places:[]};
    });
}

function install(shapes,model,x,z,scale){
    model.places.push([x,scale,z]);
    for(const {bounds:b,planes} of model.hulls){
        const bounds={minX:x+b.minX,maxX:x+b.maxX,minY:scale*b.minY,maxY:scale*b.maxY,minZ:z+b.minZ,maxZ:z+b.maxZ};
        if(bounds.minX<x-blockX-.01||bounds.maxX>x+blockX+.01||bounds.minZ<z-blockZ-.01||bounds.maxZ>z+blockZ+.01)
            throw Error('A block obstructs the public road');
        shapes.push({bounds,planes:planes.map(p=>({...p,y:p.y/scale,d:p.d+p.x*x+p.z*z}))});
    }
}

// One uninterrupted floor, including the two original launch plazas. Subtle
// granite gutters frame every corner without collision edges catching feet.
export function city({group,box,solid,face,shapes,ring},models,tools){
    const {terrace,waystone,clothDrop,mount,column,arch,grove}=tools;
    group('Froststone avenues');
    box(0,-5,0,2*halfX,5,2*halfZ,'c0b49f',true);
    function band(x,z,w,d,color,height=.017){
        face(color,[x-w/2,height,z+d/2],[x+w/2,height,z+d/2],
            [x+w/2,height,z-d/2],[x-w/2,height,z-d/2]);
    }
    for(let i=0;i<cols;i++)for(let j=0;j<rows;j++){
        const x=(i-(cols-1)/2)*pitchX,z=(j-(rows-1)/2)*pitchZ;
        const district=Math.floor(hash(i>>2,j>>2)*4);
        const plan=(Math.floor(hash(i,j)*5)+district)%5;
        const sy=.73+Math.floor(hash(i+32,j+9)*7)*.09;
        if(x!==0 || (j!==10 && j!==11)){
            install(shapes,models[plan],x,z,sy);
        }
        // Broad stone pavement and a baked contact shadow along each frontage.
        band(x,z,blockX*2+5,blockZ*2+5,'a9a69c');
        band(x,z,blockX*2+4.4,blockZ*2+4.4,'d4cbb6',.026);
        for(const s of [-1,1]){
            const dark='73685b',grey='b8afa0';
            band(x+s*(blockX-.24),z,2.4,blockZ*2,s<0?[dark,grey,grey,dark]:[grey,dark,dark,grey],.036);
            band(x,z+s*(blockZ-.24),blockX*2-2.9,2.4,s<0?[grey,grey,dark,dark]:[dark,dark,grey,grey],.036);
        }
    }
    // A readable cross street: two wheel tracks and dark drainage seams.
    group('Carriage tracks');
    for(let i=0;i<=cols;i++){
        const x=(i-cols/2)*pitchX;
        for(const s of [-1,1]){
            band(x+1.6*s,0,.42,halfZ*2,'a39782',.024);
            band(x+8.8*s,0,.24,halfZ*2,'8a8275',.024);
        }
    }
    for(let i=0;i<=rows;i++){
        const z=(i-rows/2)*pitchZ;
        for(const s of [-1,1]){
            band(0,z+1.6*s,halfX*2,.42,'a39782',.032);
            band(0,z+8.8*s,halfX*2,.24,'8a8275',.032);
        }
    }
    group('Citadel walls and watchtowers');
    for(const s of [-1,1])for(const axis of [0,1]){
        const end=axis?halfZ:halfX, len=axis?halfX:halfZ;
        function course(u,y,d,w,h,b,color){
            const offset=s*(end+d+b/2);
            if(axis)box(u,y,offset,w,h,b,color,true);
            else box(offset,y,u,b,h,w,color,true);
        }
        course(0,-4,0,len*2+10,45,6,'988e78');
        course(0,40.5,0,len*2+11,1.6,6.6,'cbbda3');
        course(0,32.5,0,len*2+10,1.1,6.3,'72614c');
        for(let i=-10;i<=10;i++){
            const along=i*len/10;
            course(along,0,0,14,48,13,'b6ac95');
            course(along,47,0,15,2,14,'796c59');
            course(along,49,1,11,6,11,'c4b8a2');
            if(i%2===0){
                const x=axis?along:s*(end+6.5),z=axis?s*(end+6.5):along;
                ring(x,55,z,8,0,12,'617472',8);
                solid(x,55,z,16,12,16);
                for(let k=0;k<8;k++){
                    const angle=(k+.5)*Math.PI/4,length=12/(8*Math.cos(Math.PI/8));
                    const a=Math.sin(angle)*length,b=Math.cos(angle)*length;
                    shapes.at(-1).planes.push({x:a,y:1,z:b,d:67+a*x+b*z});
                }
            }
        }
    }
    group('Belfry double launch');
    for(const sign of [-1,1]){
        mount(sign*8.25,15,14.5,.82,2.04,2.35,13.35);
        column(sign*8.25,13.95,0,18.2,.56);
        clothDrop(sign*8.25,13.64,13.91,1.51,4.35);
        arch(sign*11.625,18.2,14.2,6.75,4.65,1.5,sign>0?12:0,sign>0?18:6,false,true);
        terrace(sign*6.2,sign<0?2.2:3.55,19.5,4.2,3.7,7.7);
        terrace(sign*13.8,5.7,31.2,6.2,7.7,11.5);
        column(sign*13.8,31.2,5.7,15.2,1.24,{grapple:true,detail:true});
        grove(sign*14.94,5.7,29.3,1.14,sign);
        // Points above the carriageway are higher than the complete boss.
        waystone(sign*13,33,5,31.3,2.8);
        arch(sign*16.4,34.65,3.58,6.8,3.8,1.7,sign>0?10:0,sign>0?18:8,false,true);
        terrace(sign*16.9,13,16.9,6.5,9.3,17);
        column(sign*16.9,14.8,13,32.3,1.7,{grapple:true,detail:true});
        // Cantilevered stone arms over the avenue, clear of the giant.
        box(sign*15,31.42,9.42,4,1.08,13.9,'cfc6ae',true);
        box(sign*15,31.19,9.47,3.7,.23,13.6,'957744',true);
        clothDrop(sign*16.9,27.5,16.6,2.,7.3);
        terrace(sign*13,10,39.58,5.2,6.3,17,1.5);
        waystone(sign*13,22,41,10);
        // The second tower stands back from the cross street at z=61.
        terrace(sign*10,8,78.5,6.2,8.5,15,1.5);
        waystone(sign*8,19,76,8);
        terrace(sign*14,13,92,9.5,17,16,1.5);
        waystone(sign*13,28,87,13);
        column(sign*15,96,13,31,1.75,{grapple:true});
        grove(sign*10.9,13,89,1,sign);
        clothDrop(sign*13,25.9,87.08,1.7,6.6);
    }
    group('Southwind flight quay');
    terrace(0,9,88.65,12,9,19,1.5);
    for(const s of [-1,1]){
        box(s*4.85,9,89.2,.46,.74,4.9,'c5c6bf',true);
        box(s*4.85,9.65,89.2,.51,.11,4.96,'8e7950');
    }
    face('ceb16c',[0,9.012,84.25],[-1.22,9.012,87.6],[1.22,9.012,87.6]);
    band(0,89,.46,3.25,'506760',9.012);
    return {approachWarden:[0,0,pitchZ-7,6.25],streetGrid:grid,court:[-633,-623,633,623],cityBlocks:models.map(({name,places})=>({name,places}))};
}
