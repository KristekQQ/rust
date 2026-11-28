// One score texture per WebGL context. RGB = kick, snare, high attack envelopes.
// Alpha distinguishes measured silence from an unavailable part of the score.
const musicTimelineWidth=128, musicTimelineNow=96, musicTimelineHz=50;
const musicTimelineGLSL=`
uniform sampler2D musicTimeline;
uniform float musicFuture;
vec4 musicAt(float seconds){
 float index=${musicTimelineNow}.+seconds*${musicTimelineHz}.;
 if(index<0. || index>${musicTimelineWidth-1}. || seconds>musicFuture)return vec4(0.);
 #if __VERSION__ >= 300
 vec4 note=texture(musicTimeline,vec2((index+.5)/${musicTimelineWidth}.,.5));
 #else
 vec4 note=texture2D(musicTimeline,vec2((index+.5)/${musicTimelineWidth}.,.5));
 #endif
 return note.a>.999?note:vec4(0.);
}`;

function createMusicTimeline(gl){
 const width=musicTimelineWidth,nowIndex=musicTimelineNow,hz=musicTimelineHz;
 const pixels=new Uint8Array(width*4),history=new Uint8Array(width*4);
 const previous=new Float32Array(3);
 let stamp=-Infinity,source=null,revision=-1,version=0,uploaded=-1,texture=null;
 function put(target,index,a,b,c){
  target[index]=Math.round(255*a);target[index+1]=Math.round(255*b);
  target[index+2]=Math.round(255*c);target[index+3]=255;
 }
 function update(time,accents,sourceRevision,input,map){
  if(time===stamp && sourceRevision===revision && input===source)return;
  const gap=time-stamp;
  const reset=sourceRevision!==revision || input!==source || gap<0 || gap>.15;
  if(reset)history.fill(0);
  const tick=Math.floor(time*hz);
  if(map){
   for(let i=0;i<width;i++)map.writeMusic(time+(i-nowIndex)/hz,pixels,4*i);
  }else{
   // Resample actual packet times onto a fixed grid. Never bridge a dropout.
   const start=reset?Math.ceil(time*hz):Math.floor(stamp*hz)+1;
   for(let j=start;j<=tick;j++){
    const f=reset?1:Math.min(1,Math.max(0,(j/hz-stamp)/gap));
    put(history,(j%width)*4,previous[0]+f*(accents[0]-previous[0]),
        previous[1]+f*(accents[1]-previous[1]),previous[2]+f*(accents[2]-previous[2]));
   }
   const frac=time*hz-tick;
   for(let i=0;i<nowIndex;i++){
    const j=(tick+i-nowIndex)%width,offset=4*i;
    if(j<0){pixels.fill(0,offset,offset+4);continue;}
    const a=j*4,b=((j+1)%width)*4;
    const valid=history[a+3] && (frac<1e-6 || history[b+3]);
    for(let k=0;k<3;k++)pixels[offset+k]=valid?Math.round(history[a+k]+frac*(history[b+k]-history[a+k])):0;
    pixels[offset+3]=valid?255:0;
   }
   put(pixels,4*nowIndex,accents[0],accents[1],accents[2]);
   pixels.fill(0,4*(nowIndex+1));
  }
  previous[0]=accents[0];previous[1]=accents[1];previous[2]=accents[2];
  source=input;stamp=time;revision=sourceRevision;version++;
 }
 function bind(location,future,unit){
  if(location===null)return;
  gl.activeTexture(gl.TEXTURE0+unit);
  if(!texture){
   texture=gl.createTexture();gl.bindTexture(gl.TEXTURE_2D,texture);
   gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR);
   gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.LINEAR);
   gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_S,gl.CLAMP_TO_EDGE);
   gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_WRAP_T,gl.CLAMP_TO_EDGE);
   gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,width,1,0,gl.RGBA,gl.UNSIGNED_BYTE,null);
  }else gl.bindTexture(gl.TEXTURE_2D,texture);
  if(uploaded!==version){
   gl.texSubImage2D(gl.TEXTURE_2D,0,0,0,width,1,gl.RGBA,gl.UNSIGNED_BYTE,pixels);
   uploaded=version;
  }
  gl.uniform1i(location,unit);
  gl.uniform1f(future,source==='file'?(width-1-nowIndex)/hz:0);
 }
 return {update,bind};
}

// The gallery and the storm can render the same audio sample during a transition.
function createLivePerformance(){
 const anticipate=createCurtainLead();
 const result={beat:0,prepare:0,impact:0,grain:0,trail:new Float32Array(3)};
 let previous=-Infinity,revision=-1,source='',kickTime=-Infinity,beatCount=0,period=.5;
 let energyFloor=0,grain=0,birth=-Infinity,power=0,older=-Infinity,olderPower=0;
 function impactAt(t){
  const decay=(age,strength)=>age<0?0:strength*Math.exp(-age/.16);
  return Math.max(decay(t-birth,power),decay(t-older,olderPower));
 }
 return (time,bands,accents,hits,rev,input)=>{
  if(time===previous && rev===revision && source===input)return result;
  let dt=time-previous;
  const energy=.45*bands[0]+.35*bands[1]+.20*bands[2];
  if(rev!==revision || source!==input || dt<0 || dt>.7){
   kickTime=birth=older=-Infinity;beatCount=0;period=.5;result.beat=0;
   energyFloor=energy;grain=power=olderPower=0;dt=0;
  }
  previous=time;source=input;revision=rev;
  const stamp=time-hits[0];
  const fresh=hits[1]>.15 && hits[0]<.18 && stamp>kickTime+.16;
  if(fresh){
   const gap=stamp-kickTime;
   if(gap>.25 && gap<1.)period+=.35*(gap-period);
   kickTime=stamp;beatCount++;
  }
  const novelty=Math.max(0,(energy-energyFloor)/(.12+energyFloor));
  energyFloor+=(energy-energyFloor)*(-Math.expm1(-dt/1.7));
  const attack=Math.max(accents[1],accents[2]*.85);
  if(fresh && stamp-birth>.36){
   const strength=Math.min(1,hits[1]*(.21+.64*attack+novelty));
   older=birth;olderPower=power;birth=stamp;power=strength;
  }
  if(beatCount)result.beat=Math.max(result.beat,beatCount-1+Math.min(.98,(time-kickTime)/period));
  result.prepare=anticipate(time,stamp,hits[1],rev);
  result.impact=impactAt(time);
  for(let i=0;i<3;i++)result.trail[i]=impactAt(time-(i+1)*.08);
  const texture=Math.min(1,Math.max(0,bands[2]-.25*bands[0])/(.18+energy));
  grain+=(texture-grain)*(-Math.expm1(-dt/.3));result.grain=grain;
  return result;
 };
}

// Follow the level and colour of syllable-like sounds in a full mix.
function createVocalFollower(sampleRate,fftSize){
 const bounds=[260,670,1550,3400].map(hz=>Math.round(hz*fftSize/sampleRate));
 const energy=new Float32Array(3),shape=new Float32Array(3);
 let previous=-Infinity,revision=-1,bed=0,peakLevel=0,midBed=null;
 return (db,time,sourceRevision)=>{
  let dt=time-previous;
  if(revision!==sourceRevision || dt<0 || dt>.5){
   dt=1/60;shape.fill(0);bed=peakLevel=0;midBed=null;
  }
  if(!dt)return shape;
  previous=time;revision=sourceRevision;
  let peaks=0,total=0;
  for(let j=0;j<3;j++){
   let sum=0,peak=0;
   for(let i=bounds[j];i<bounds[j+1];i++){
    const p=10**(db[i]*.1);
    sum+=p;peak=Math.max(peak,p);
   }
   const mean=sum/(bounds[j+1]-bounds[j]);
   energy[j]=Math.sqrt(mean);
   peaks+=peak;total+=sum;
  }
  // Vowels distribute energy over several resonances. A lone bass note
  // and a broadband hat should contribute little even at the same loudness.
  const warmth=energy[0],centre=energy[1],presence=energy[2];
  const level=Math.sqrt(warmth*(centre+.42*presence));
  bed+=(level-bed)*(-Math.expm1(-dt/1.15));
  const tonal=Math.min(1,Math.max(0,8*peaks/(total+1e-9)-.42));
  // A close, quiet voice can sit well below a mastered chorus. Follow the
  // local resonant peaks; preserve a gate for room noise and rests.
  peakLevel=Math.max(level,peakLevel*Math.exp(-dt/2.2));
  const audible=Math.max(0,level-.00022);
  const local=Math.min(1,audible/Math.max(.0015,.85*peakLevel));
  const syllable=Math.max(0,level-.72*bed)/(.00065+bed);
  const target=tonal*local*Math.min(1,.31+.96*syllable);
  const colour=(presence+.45*centre)/(.001+warmth+centre+presence);
  shape[0]+=(target-shape[0])*(-Math.expm1(-dt/(target>shape[0]?.052:.145)));
  shape[1]+=(colour-shape[1])*(-Math.expm1(-dt/.10));
  // A belted vowel can move forward in a limited mix without a volume jump.
  // Compare its resonant middle register to the preceding phrase.
  const forward=centre/(.0005+centre+warmth);
  if(midBed===null && level>.0015)midBed=forward;
  const prominence=Math.max(0,forward-(midBed??forward)-.022);
  const belt=local*tonal*Math.min(1,prominence*10)*Math.min(1,audible/.003);
  if(level>.0015)midBed+=(forward-midBed)*(-Math.expm1(-dt/3.4));
  shape[2]+=(belt-shape[2])*(-Math.expm1(-dt/(belt>shape[2]?.085:.30)));
  return shape;
 };
}

// Compare the current passage with the song's own recent level, before the FFT's dB display compression.
function createSectionFollower(){
 const wave=new Float32Array(1024);
 let previous=-Infinity,revision=-1,age=0,power=0,reference=null,spread=0;
 return (meter,time,sourceRevision)=>{
  let dt=time-previous;
  if(sourceRevision!==revision || dt<0 || dt>.75){
   previous=-Infinity;revision=sourceRevision;age=power=spread=0;reference=null;dt=.04;
  }
  if(previous!==-Infinity && dt<.04)return spread;
  previous=time;meter.getFloatTimeDomainData(wave);
  let sum=0;
  for(let i=0;i<wave.length;i+=2)sum+=wave[i]*wave[i];
  power+=(2*sum/wave.length-power)*(-Math.expm1(-dt/.40));
  const db=10*Math.log10(Math.max(1e-9,power));
  if(db>-52){
   age+=dt;
   if(reference===null)reference=db;
   const tau=age<2?.45:db<reference?3.8:44;
   reference+=(db-reference)*(-Math.expm1(-dt/tau));
  }
  const contrast=reference===null?0:Math.max(0,Math.min(1,(db-reference+1.3)/8));
  const target=contrast*contrast*(3-2*contrast);
  spread+=(target-spread)*(-Math.expm1(-dt/(target>spread?.58:1.20)));
  return spread;
 };
}

// Detect repeated pitched attacks from changes in the midrange spectrum.
// The grid tests their spacing; only a measured attack can launch a crest.
function createRiffFollower(sampleRate,fftSize){
 const step=sampleRate/fftSize,lo=Math.ceil(340/step),hi=Math.ceil(2350/step);
 const floor=new Float32Array(hi-lo),stamps=new Float64Array(7);
 const cue=new Float32Array([2,0,2,0]);
 let previous=-Infinity,revision=-1,count=0,last=-Infinity,older=-Infinity;
 let noise=0,peak=0,armed=true,side=1;
 return (bins,time,sourceRevision)=>{
  const dt=time-previous,reset=dt<0 || dt>.30 || sourceRevision!==revision;
  if(!reset && dt<.009)return cue;
  let flux=0,weight=0,strongest=0;
  const blend=reset?1:-Math.expm1(-dt/.046);
  for(let i=lo;i<hi;i++){
   const level=Math.max(0,Math.min(55,bins[i]+83));
   const w=Math.max(0,level-12);
   flux+=w*Math.max(0,level-floor[i-lo]);
   weight+=w;strongest=Math.max(strongest,level);
   floor[i-lo]+=(level-floor[i-lo])*blend;
  }
  flux/=Math.max(1,weight);
  if(reset){
   count=0;noise=peak=0;last=older=-Infinity;cue.fill(0);armed=true;side=1;
  }else{
   const threshold=Math.max(.95,noise*1.35);
   if(flux<Math.max(threshold,.60*peak))armed=true;
   if(armed && strongest>26 && flux>threshold && (!count || time-stamps[count-1]>.090)){
    if(count===stamps.length){stamps.copyWithin(0,1);count--;}
    stamps[count++]=time;armed=false;peak=flux;
    // A missing note can span two or three subdivisions; favour recent evidence.
    let aligned=false;
    for(let k=count-1;k>0 && !aligned;k--){
     const period=stamps[k]-stamps[k-1];
     if(period<.105 || period>.31)continue;
     let run=0,singles=0;
     for(let j=count-1;j>0;j--){
      const gap=stamps[j]-stamps[j-1],n=Math.round(gap/period);
      if(n<1 || n>3 || Math.abs(gap-n*period)>Math.min(.048,.17*period+.008))break;
      run++;if(n===1)singles++;
     }
     aligned=run>=3 && singles>=2;
    }
    if(aligned){
     older=last;cue[3]=cue[1];last=time;
     side=-side;cue[1]=side*Math.min(1,.48+.22*flux/threshold);
    }
   }
   noise+=(flux-noise)*(-Math.expm1(-dt/.64));
  }
  cue[0]=Math.min(2,time-last);cue[2]=Math.min(2,time-older);
  previous=time;revision=sourceRevision;return cue;
 };
}
