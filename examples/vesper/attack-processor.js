// Timestamp attacks on the audio thread, independently of shader frame time.
function crossover(hz,highpass){
 const w=2*Math.PI*hz/sampleRate,cos=Math.cos(w),a0=1+Math.sin(w)/Math.SQRT2;
 const b0=(highpass?1+cos:1-cos)/(2*a0),b1=highpass?-2*b0:2*b0;
 const a1=-2*cos/a0,a2=(2-a0)/a0;
 let z1=0,z2=0;
 return x=>{
  const y=b0*x+z1;
  z1=b1*x-a1*y+z2;z2=b0*x-a2*y;
  return y;
 };
}
class VesperAttacks extends AudioWorkletProcessor {
 constructor(){
  super();
  this.hop=Math.round(sampleRate*.010);
  this.count=0;
  this.low=crossover(145,false);
  this.cutBass=crossover(300,true);this.cutAir=crossover(1850,false);
  this.air=crossover(4200,true);
  this.power=new Float64Array(3);this.levels=new Float64Array(3);
  this.fast=new Float64Array(3);
  this.floor=new Float64Array(3);
  this.last=new Float64Array(3).fill(-Infinity);
  this.min=[.003,.0025,.0008];
  this.gap=[.19,.115,.075];
 }
 process(inputs){
  const channels=inputs[0],left=channels[0],right=channels[1]??left;
  if(!left)return true;
  const p=this.power,r=this.levels;
  for(let i=0;i<left.length;i++){
   const x=(left[i]+right[i])*.5;
   const low=this.low(x),mid=this.cutAir(this.cutBass(x)),hi=this.air(x);
   p[0]+=low*low;p[1]+=mid*mid;p[2]+=hi*hi;
   if(++this.count!==this.hop)continue;
   const time=(currentFrame+i+1-this.hop*.5)/sampleRate;
   for(let j=0;j<3;j++)r[j]=Math.sqrt(p[j]/this.hop);
   for(let j=0;j<3;j++){
    const rms=r[j],rise=rms-this.fast[j];
    // Reject filter bleed while allowing simultaneous kick and cymbal attacks.
    const bleed=j===0?.14*r[1]+.12*r[2]:j===1?.15*r[0]+.16*r[2]:.035*r[0]+.05*r[1];
    const threshold=Math.max(this.min[j],.35*this.floor[j],.26*this.fast[j]);
    if(time-this.last[j]>=this.gap[j] && rms>bleed && rise>threshold && rms>1.22*this.floor[j]){
     this.port.postMessage([j,time,Math.min(1,.32+.32*rise/threshold)]);
     this.last[j]=time;
    }
    this.fast[j]+=.46*(rms-this.fast[j]);
    this.floor[j]+=.045*(rms-this.floor[j]);
    p[j]=0;
   }
   this.count=0;
  }
  return true;
 }
}
registerProcessor('vesper-attacks',VesperAttacks);
