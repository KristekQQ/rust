import {geometry,clockCountdownFace,signalMint} from './mill-scale.js';

// One enamel starter in the meadow, 1.65 m down the starting sightline.
// It stays where the player first sees it when they turn their head.
export function createStartSignal(scene) {
    const yaw=.085, distance=1.65;
    const origin=[-Math.sin(yaw)*distance,1.58-.075,-Math.cos(yaw)*distance];
    const face={castsShadow:false,receivesShadow:false};
    const midnight=[.018,.055,.061], teal=[.036,.19,.19], mint=signalMint;
    const brass=[.63,.40,.18], ivory=[1,.94,.76];
    const pieces=[];
    function mount(object,x,y,z,group) {
        const position=[origin[0]+x*Math.cos(yaw)+z*Math.sin(yaw),origin[1]+y,
            origin[2]-x*Math.sin(yaw)+z*Math.cos(yaw)];
        object.setRotation([0,yaw,0]).setRenderOptions(face).setPosition([0,-1000,0]);
        pieces.push({object,position,group});
        return object;
    }
    const backing=geometry();
    backing.bevelRect(.065,0,.82,.285,.038,-.023,.002,brass);
    backing.bevelRect(.065,0,.807,.272,.033,.002,.006,midnight);
    backing.bevelRect(.065,-.124,.71,.003,.001,.006,.008,teal);
    for(const y of [-.107,.107])
        backing.lathe([[.005,.006],[.005,.012]],[brass],[.443,y,0],false,10);
    mount(backing.mesh(scene).setEmission(.28),0,0,0,'board');

    const dial=geometry();
    dial.lathe([[.148,-.025],[.157,-.012],[.157,.013],[.146,.024],[.137,.025]],
        [midnight,brass,brass,teal,midnight],[0,0,0]);
    for(let i=0;i<36;i++){
        const a=i*Math.PI/18, c=Math.cos(a), s=Math.sin(a);
        const point=(r,w)=>[c*r-s*w,s*r+c*w];
        dial.plate([point(i%3?.127:.121,-.0017),point(.133,-.0017),
            point(.133,.0017),point(i%3?.127:.121,.0017)],.025,.027,i%3?teal:brass);
    }
    const bezel=mount(dial.mesh(scene).setEmission(.38),-.288,0,.012,'dial');
    const font=scene.builtinFont3D('pixel');
    function text(value,x,y,z,size,maxWidth,color,group,align='left'){
        return mount(font.createText(value,{size,maxWidth,align,color})
            .setScale([1,1,.1]).setEmission(.72),x,y,z,group);
    }
    text('GET READY',-.105,.041,.013,.056,.525,ivory,'board');
    text('AIM EITHER BLASTER',-.105,-.027,.013,.031,.51,ivory,'board');
    text('PULL THE TRIGGER TO FIRE',-.105,-.078,.013,.031,.51,ivory,'board');
    const number=text('',-.286,-.082,.041,.159,.219,mint,'dial','center');
    const lamps=geometry();
    for(const x of [-.054,0,.054])
        lamps.lathe([[.014,0],[.014,.003]], [mint],[x,0,0],false,16);
    mount(lamps.mesh(scene).setEmission(.8),-.288,0,.042,'ready');

    const hidden=[0,-1000,0];
    const startOf=object=>pieces.find(part=>part.object===object).position;
    const numeralStart=startOf(number), bezelStart=startOf(bezel);
    const target=clockCountdownFace.position;
    const bezelTarget=[target[0],target[1]+.178,target[2]-.035];
    const nearSize=.159/clockCountdownFace.size;
    let previous, previousProgress;
    return (cue,progress=0)=>{
        if(cue===previous && progress===previousProgress) return;
        if(cue!==previous){
            const one=cue===1;
            number.setText(cue>0 && cue<4?String(cue):'',{
                size:one?clockCountdownFace.size:.159, maxWidth:one?clockCountdownFace.maxWidth:.219,
            });
            number.setRotation([0,yaw,0]).setScale(one
                ?[nearSize,nearSize,nearSize*clockCountdownFace.thickness]:[1,1,.1]);
            bezel.setScale([1,1,1]);
            for(const {object,position,group} of pieces){
                const visible=group==='ready'?cue===4:cue>0;
                object.setPosition(visible?position:hidden);
            }
        }
        previous=cue;
        previousProgress=progress;
        if(cue!==1 || progress<=0) return;
        // The last numeral arrives at the exact baseline, scale and orientation of the mill glyph.
        const t=progress*progress*(3-2*progress);
        const travel=t*numeralStart[2]/((1-t)*target[2]+t*numeralStart[2]);
        const towards=(a,b)=>a.map((v,i)=>v+(b[i]-v)*travel);
        if(t===1){
            number.setPosition(hidden);
            bezel.setPosition(hidden);
        } else {
            const size=nearSize+(1-nearSize)*travel;
            number.setPosition(towards(numeralStart,target)).setRotation([0,yaw*(1-travel),0])
                .setScale([size,size,size*clockCountdownFace.thickness]);
            const rimSize=1-t*t;
            bezel.setPosition(towards(bezelStart,bezelTarget)).setScale([rimSize,rimSize,rimSize]);
        }
        for(const {object,group} of pieces)
            if(group==='board') object.setPosition(hidden);
    };
}
