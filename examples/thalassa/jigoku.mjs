// Offline scenery for the court of judgement. All lantern light is baked into
// the same unlit primitive as the embers, with no runtime lights or billboards.
export function jigoku({box,ring,beam,face,glow}){
    const {sin,cos,PI}=Math,tau=PI*2;
    const ink='170f19',red='a51d10',gold='cc8239',soot='331520';
    // Three comma-shaped swirls, embossed on the paper and gate medallions.
    function crest(x,y,z,r,c){
        const p=(a,d)=>[x+r*d*sin(a),y+r*d*cos(a),z];
        for(let i=0;i<24;i++){
            const a=tau*i/24,b=tau*(i+1)/24;
            face(c,p(a,1),p(b,1),p(b,.91),p(a,.91));
        }
        for(let i=0;i<3;i++){
            const a=tau*i/3;
            const at=(k,side)=>{
                const t=k/10;
                return p(a+1.79*t,.49+.35*t+side*.276*Math.sqrt(1-t*t));
            };
            for(let k=0;k<10;k++){
                const v=[at(k,1),at(k,-1),at(k+1,-1)];
                if(k<9)v.push(at(k+1,1));
                face(c,...v);
            }
            const m=p(a,.49);
            const q=k=>[m[0]+r*.276*sin(a-k*PI/6),m[1]+r*.276*cos(a-k*PI/6),z];
            for(let k=0;k<6;k++)face(c,m,q(k),q(k+1));
        }
    }
    function lantern(x,y,z,r){
        const point=(i,h,w)=>[x+r*w*sin(tau*i/12),y+r*h,z+r*w*cos(tau*i/12)];
        const body=[[-1.42,.51,'74080d'],[-1.14,.86,'f82a0b'],[-.65,1,'ff7116'],
            [0,1.04,'ffc54a'],[.65,1,'ff7214'],[1.14,.86,'f4250b'],[1.42,.51,'7a0910']];
        for(let j=1;j<body.length;j++){
            const [a,b,c]=body[j-1],[d,e,f]=body[j];
            for(let i=0;i<12;i++){
                glow([c,c,f,f],point(i,a,b),point(i+1,a,b),point(i+1,d,e),point(i,d,e));
                face(soot,point(i,a,b+.017),point(i+1,a,b+.017),point(i+1,a+.044,b+.066),point(i,a+.044,b+.066));
            }
        }
        crest(x,y,z+r*1.05,.545*r,ink);
        for(const h of [-1.6,1.4])ring(x,y+r*h,z,.61*r,.61*r,.22*r,ink,10);
        ring(x,y-2.25*r,z,.16*r,.08*r,.65*r,red,6);
        ring(x,y-1.74*r,z,.14*r,.14*r,.13*r,gold,6);
    }
    function torii(z,span,y,scale){
        const s=scale;
        // A broad upswept kasagi with black cap, brass reveal and lacquer fascia.
        const eave=(offset,h,depth,c)=>{
            const p=(i,t,v)=>[span*1.41*i/10,y+s*(offset+t*h+.9*(i/10)**4),z+v*depth*s];
            for(let i=-10;i<10;i++){
                for(const v of [-1,1])face(c,p(i,0,v),p(i+1,0,v),p(i+1,1,v),p(i,1,v));
                for(const t of [0,1])face(c,p(i,t,-1),p(i,t,1),p(i+1,t,1),p(i+1,t,-1));
            }
            for(const i of [-10,10])face(c,p(i,0,-1),p(i,0,1),p(i,1,1),p(i,1,-1));
        };
        eave(0,.52,.62,red);eave(.52,.09,.75,gold);eave(.61,.26,.88,ink);
        box(0,y-s*1.22,z,span*2.52,s*.38,s*.43,red);
        box(0,y-s*1.25,z,s*.92,s*1.26,s*.6,gold);
        box(0,y-s*1.18,z,s*.8,s*1.2,s*.64,ink);
        crest(0,y-s*.58,z+s*.325,.336*s,gold);
        for(const side of [-1,1]){
            const x=span*side;
            ring(x,y-1.96*s,z,.77*s,.73*s,2.24*s,red);
            for(const k of [-1.71,-.25])ring(x,y+k*s,z,.8*s,.8*s,.13*s,ink);
            const rope=t=>[x*t,y-s*(2.18-.88*t*t),z+.34*s];
            for(let k=0;k<14;k++)beam(rope(k/14),rope((k+1)/14),s*.081,k%2?'936331':'deb164',6);
            for(const t of [.22,.52,.79]){
                const [a,b,c]=rope(t);
                for(let j=0;j<4;j++){
                    const p=(u,v)=>[a+s*(.07*j+.17*u),b-s*(.19*j+.23*v),c+.035*s*j];
                    face(j%2?'edc79b':'ffedc8',p(0,0),p(1,0),p(1,1),p(0,1));
                }
            }
            for(const [t,drop,r] of [[.817,4.14,.52],[.563,3.54,.34]]){
                const h=drop+(z===33?1.83:0);
                beam([x*t,y-s,z],[x*t,y-s*h,z],s*.037,ink);
                lantern(x*t,y-s*h,z,r*s);
            }
        }
    }
    // A forest of dark, upturned temple roofs above the lateral abyss.
    function pagoda(x,y,z,r,n){
        for(let j=0;j<n;j++){
            const w=r*(1-j*.105),h=y+j*r*.83;
            box(x,h,z,w*1.04,r*.85,w*1.04,soot);
            for(const a of [-1,1]){
                const p=(k,t)=>[x+w*k,h+r*t,z+a*w*.53];
                for(let i=-4;i<4;i++){
                    const t=i*.115;
                    glow(['ed3507','ed3507','ffbc44','ffbc44'],p(t,.13),p(t+.085,.13),p(t+.085,.51),p(t,.51));
                }
                for(const b of [-1,1])box(x+a*w*.49,h,z+b*w*.49,.11*r,.88*r,.11*r,red);
            }
            for(let i=0;i<4;i++){
                const a=i*PI/2;
                const p=(t,d,l)=>[x+w*d*(t*cos(a)+sin(a)),h+r*(l+.21*t**4*d**3),z+w*d*(cos(a)-t*sin(a))];
                for(let k=-4;k<4;k++){
                    const t=k/4,u=t+.25;
                    face(ink,p(t,1,.48),p(u,1,.48),p(u,.46,1),p(t,.46,1));
                    face(red,p(t,1,.43),p(u,1,.43),p(u,1,.48),p(t,1,.48));
                    face(soot,p(t,1,.43),p(u,1,.43),p(u,.42,.71),p(t,.42,.71));
                }
            }
        }
        const top=y+n*r*.83;
        ring(x,top,z,.36*r,.04*r,.54*r,ink,8);
        ring(x,top+.51*r,z,.04*r,0,r,gold,6);
        for(let k=0;k<5;k++)ring(x,top+r*(.55+k*.11),z,r*(.14-.015*k),.03*r,r*.08,soot,8);
    }
    // Bronze cauldrons stranded in the gap between navigable islands.
    function cauldron(x,z,r){
        const y=.38;
        ring(x,-6.84,z,r*.4,r*.48,5,ink);
        ring(x,-1.9,z,r*.48,r,1.73,'573332',16);
        ring(x,-.17,z,r,r*.91,.49,soot,16);
        ring(x,.3,z,r*.96,r*.96,.14,'865033',16,false);
        // The fuel is emitted with the textured coals in bake.mjs.
        for(let i=0;i<7;i++){
            const a=tau*i/7,dx=cos(a),dz=sin(a),h=.67+.84*sin(i*8+x)**2;
            const p=(f,b,d=0)=>[x+dx*r*f-dz*d,y+h*b,z+dz*r*f+dx*d];
            const arm=i%2?'341825':'1a101a';
            const reach=.62+.18*sin(12*i),lean=.33*sin(i*4+x);
            beam(p(.34,-.06),p(.56,.46,lean*.41),.112,arm);
            beam(p(.56,.43,lean*.41),p(reach,.94,lean),.076,arm);
            const palm=(u,v,w)=>p(reach+w/r,.9+v/h,lean+u);
            const section=(k,j)=>palm([.074,.12,.099][k]*cos(j*PI/4),k*.106,[.072,.066,.049][k]*sin(j*PI/4));
            for(let k=0;k<2;k++)for(let j=0;j<8;j++)
                face(arm,section(k,j),section(k,j+1),section(k+1,j+1),section(k+1,j));
            for(let k=0;k<4;k++){
                const u=(k-1.5)*.052,t=[.146,.21,.23,.184][k],bend=.04+.064*sin(i+k)**2;
                const m=palm(u*1.41,.2+t*.62,.018),n=palm(u*1.63,.19+t,bend);
                beam(palm(u,.185,0),m,.026,arm,5);
                beam(m,n,.021,arm,5);
                beam(n,palm(u*1.65,.17+t,bend+.052),.016,'81422e',4);
            }
            beam(palm(.061,.045,0),palm(.164,.16,.04),.038,arm);
            beam(palm(.164,.16,.04),palm(.17,.24,.103),.029,arm);
        }
    }
    return {torii,pagoda,cauldron};
}
