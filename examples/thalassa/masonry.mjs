// Carved walls share a lit atlas. The inset keeps adjacent tiles
// outside the filtered footprint in close views.
const {sin,cos,PI,exp}=Math;
export function masonry(batch,face){
    batch.material=2;
    batch.uv=[];
    function patch(id,vertices,uv,color='ffffff'){
        const first=batch.uv.length;
        face(color,...vertices);
        for(let i=0;i<uv.length;i++){
            batch.uv[first+2*i]=(id%2)*.5+.006+uv[i][0]*.488;
            batch.uv[first+2*i+1]=(id>>1)*.5+.006+uv[i][1]*.488;
        }
    }
    const corners=[[0,1],[1,1],[1,0],[0,0]];
    function wall(x,y,z,w,h,angle,id,detail=1,depth=0){
        const relief=(u,v)=>{
            const dx=(u-.5)*2;
            const bump=(x,y,r,s)=>exp(-(((Math.abs(dx)-x)/r)**2+((v-y)/s)**2));
            const bevel=sin(PI*u)*sin(PI*v);
            if(id!==2)return depth*bevel*(.76+.18*sin(23*u+14*v)*cos(16*v));
            const brow=.57*bump(.33,.22,.46,.12),jaw=.62*bump(.31,.43,.20,.14);
            const nose=.94*bump(0,.35,.21,.17),chin=.62*bump(0,.73,.38,.16);
            const horns=.64*bump(.74,.21,.27,.25);
            return depth*(.2*bevel+brow+jaw+nose+chin+horns)*Math.min(1,bevel*5);
        };
        const p=([u,v])=>{
            const dx=w*(u-.5),r=relief(u,v);
            return [x+cos(angle)*dx+sin(angle)*r,y+h*(.5-v),z-sin(angle)*dx+cos(angle)*r];
        };
        for(let i=0;i<detail;i++)for(let j=0;j<detail;j++){
            const uv=corners.map(([u,v])=>[(i+u)/detail,(j+v)/detail]);
            patch(id,uv.map(p),uv);
        }
    }
    return {wall};
}
