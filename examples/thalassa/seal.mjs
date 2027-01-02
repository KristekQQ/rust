// Baked brass damascening on the stone of the court. The landing brings out
// narrow seams of warm copper within the same engraved shapes.
const {sin,cos,PI}=Math;
const tau=2*PI;
const brass=['332329','9f794d','51362c'];
const bronze=['2b2025','69503b','3b2b29'];
const inlay=['826040','916b47','8a6443'];
const copper=['82281e','dc8a47','dc8a47','79251b'];
const amber=['a43b25','f4b35b','f4b35b','9e351f'];

const polar=(angle,r)=>[r*sin(angle),r*cos(angle)];

function aged(hex,x,z,strength){
    const wear=1+strength*(.14*sin(x*2.7+z*1.6)+.11*sin(z*5.2-x*3.1)+.09*cos(x*8.9+z*6.4));
    return hex.match(/../g).map(channel=>
        Math.min(255,Math.round(parseInt(channel,16)*wear)).toString(16).padStart(2,'0')
    ).join('');
}

export function seal(face,hot){
    const y=hot?.024:.011;
    const lanes=hot?[-1,-.16,.16,1]:[-1,0,1];

    // The hot stroke is a narrower strip inside the cold cross section.
    // Each strip uses the same sampling in both states, including its tips.
    function ribbon(section,steps,cold,lit,heat=0,wear=1){
        if(hot&&!lit)return;
        const colors=hot?lit:cold;
        const at=i=>{
            const t=i/steps;
            const [[x0,z0],[x1,z1]]=section(t);
            return lanes.map((side,lane)=>{
                const width=hot?heat*(.87+.13*cos(t*6*tau)):1;
                const u=(1+side*width)/2;
                const x=x0+(x1-x0)*u,z=z0+(z1-z0)*u;
                return {p:[x,y,z],color:aged(colors[lane],x,z,wear)};
            });
        };
        function patch(vertices){
            const [a,b,c]=vertices.map(v=>v.p);
            const up=(b[2]-a[2])*(c[0]-a[0])-(b[0]-a[0])*(c[2]-a[2]);
            if(up<0)vertices.reverse();
            face(vertices.map(v=>v.color),...vertices.map(v=>v.p));
        }
        let a=at(0);
        for(let i=1;i<=steps;i++){
            const b=at(i);
            const last=lanes.length-1;
            const tipA=a[0].p[0]===a[last].p[0]&&a[0].p[2]===a[last].p[2];
            const tipB=b[0].p[0]===b[last].p[0]&&b[0].p[2]===b[last].p[2];
            for(let lane=0;lane<last;lane++){
                if(tipA)patch([a[1],b[lane+1],b[lane]]);
                else if(tipB)patch([a[lane],a[lane+1],b[1]]);
                else patch([a[lane],a[lane+1],b[lane+1],b[lane]]);
            }
            a=b;
        }
    }

    function circle(radius,halfWidth,steps,cold,lit,heat){
        ribbon(t=>{
            const angle=t===1?0:t*tau;
            return [polar(angle,radius-halfWidth),polar(angle,radius+halfWidth)];
        },steps,cold,lit,heat);
    }
    circle(.46,.065,24,bronze);
    circle(3.83,.12,48,brass,copper,.56);
    circle(4.09,.045,48,bronze);
    circle(7.59,.055,72,bronze);
    circle(7.77,.095,72,brass,copper,.56);
    circle(8.44,.16,72,brass,amber,.44);

    // The full semicircle makes a round head. A long outer spiral tapers
    // away from it and passes the next head without touching it.
    for(let i=0;i<3;i++){
        const angle=i*tau/3+PI;
        const headRadius=.82,headDistance=1.55;
        ribbon(t=>{
            const s=1-t,halfWidth=headRadius*Math.sqrt(1-s*s);
            const tangent=polar(angle+PI/2,-headRadius*s);
            return [-1,1].map(side=>{
                const [x,z]=polar(angle,headDistance+side*halfWidth);
                return [x+tangent[0],z+tangent[1]];
            });
        },12,inlay,amber,.38,.38);
        ribbon(t=>{
            const a=angle+2.52*t;
            const r=headDistance+1.9*t*t*(3-2*t);
            const halfWidth=headRadius*(1-t)**3*(1+3*t);
            return [-1,1].map(side=>polar(a,r+side*halfWidth));
        },30,inlay,amber,.38,.38);
    }

    // Open lotus petals sit between the crest and the bound edge. Leaving
    // the original paving inside them preserves the stone texture up close.
    for(let i=0;i<12;i++){
        const angle=i*tau/12;
        for(const petalSide of [-1,1]){
            ribbon(t=>{
                const shoulder=t===1?0:sin(PI*t)**.77*(.22-.068*t);
                const r=4.37+3*t;
                return [-1,1].map(side=>polar(angle+shoulder*(petalSide+.16*side),r));
            },10,brass,petalSide===1?copper:undefined,.56);
        }
        ribbon(t=>{
            const width=t===1?0:.029*sin(PI*t);
            const r=4.69+2.19*t;
            return [-1,1].map(side=>polar(angle+side*width,r));
        },8,bronze,copper,.51);
        ribbon(t=>{
            const width=t===1?0:.022*sin(PI*t);
            const r=5.47+1.62*t;
            const a=angle+tau/24;
            return [-1,1].map(side=>polar(a+side*width,r));
        },6,bronze);

        for(const [offset,width,length,palette] of [[0,.029,.16,brass],[tau/24,.016,.12,bronze]]){
            ribbon(t=>{
                const w=width*(1-Math.abs(2*t-1));
                const r=8.105+(2*t-1)*length;
                const a=angle+offset;
                return [-1,1].map(side=>polar(a+side*w,r));
            },2,palette);
        }
    }
}
