import {playCue} from './observer-audio.js';

// Slot Birds signals Start by entering the countdown. Its audio epoch
// belongs to the process and does not change between rounds.
export function roundMeta(s) {
    const intro=s.introCue>0;
    const finished=!intro && (!s.played || s.seconds<=0);
    return {state:{round:{duration:64,remaining:intro?60+s.introCue:s.seconds,finished},
        audio:{...s.audio,sampledAt:s.sampledAt}}};
}

// Scoped to the station recorder. Recording has its own output so muting
// the operator's monitor doesn't mute the saved game.
export class AudioMixer {
    context=new AudioContext();
    limiter=this.context.createDynamicsCompressor();
    constructor(){this.limiter.connect(this.context.destination);}
    resume(){return this.context.resume();}
    dispose(){return this.context.close();}
    async load(){
        this.buffers={};
        await Promise.all(['shot','pan'].map(async kind=>{
            const response=await fetch(new URL('./audio/'+kind+'.wav',import.meta.url));
            if(!response.ok)throw Error('Chybí zvuk '+kind);
            this.buffers[kind]=await this.context.decodeAudioData(await response.arrayBuffer());
        }));
    }
    ingest(audio){
        if(!audio?.events)return;
        if(this.epoch!==audio.epoch){
            this.epoch=audio.epoch;
            this.cursor=audio.events.at(-1)?.id??0;
            return;
        }
        for(const e of audio.events){
            if(e.id<=this.cursor)continue;
            if(e.at>audio.sampledAt)break;
            this.cursor=e.id;
            if(audio.sampledAt-e.at<=250 && this.buffers[e.kind])
                playCue(this.context,this.buffers[e.kind],e,this.limiter);
        }
    }
}
