import {AudioMixer} from '../../js/audio.js';
export function installRoundRecorder(canvas,controls) {
  const button=document.createElement('button');
  button.className='button';button.textContent='Nahrát příští kolo';
  controls.append(button);
  let mode='off',mixer,stream,rec,prev,timer,tail,compositeReady=false,incomplete=false;
  button.disabled=true;
  const post=async(path,body)=>{
    const r=await fetch('/api/round/'+path,{method:'POST',body,signal:AbortSignal.timeout(110000)});
    const data=await r.json();if(!r.ok)throw Error(data.error||'Chyba záznamu');return data;
  };
  function reset(text){
    clearTimeout(timer);clearTimeout(tail);tail=null;
    stream?.getTracks().forEach(t=>t.stop());stream=null;
    void mixer?.dispose();mixer=null;mode='off';button.textContent=text;button.disabled=!compositeReady;
  }
  async function begin(test){
    incomplete=false;button.disabled=true;mode=test?'test':'running';
    button.textContent=test?'Ověřuji video…':'● Nahrávám kolo';
    let seq=0,failed=null;
    const type=['video/mp4;codecs=avc1.42E01E,mp4a.40.2','video/mp4','video/webm;codecs=vp8,opus'].find(t=>MediaRecorder.isTypeSupported(t));
    rec=new MediaRecorder(stream,{...(type?{mimeType:type}:{}),videoBitsPerSecond:6500000});
    let queue=post(test?'begin?test=1':'begin').catch(e=>{failed=e;return null;});
    rec.ondataavailable=({data})=>{
      if(!data.size)return;
      queue=queue.then(async job=>{
        if(failed)return null;
        await post('chunk?id='+job.id+'&seq='+seq++,data);return job;
      }).catch(e=>{failed=e;return null;});
    };
    rec.onerror=e=>{failed=e.error||Error('Chyba kodéru');};
    rec.onstop=async()=>{
      clearTimeout(timer);clearTimeout(tail);tail=null;button.textContent='Ukládám video…';mode='saving';
      try{
        const job=await queue;if(!job)throw failed;
        const result=await post('end?id='+job.id+'&seq='+seq);
        if(failed)throw failed;
        if(test){
          if(!compositeReady||incomplete)throw Error('Chybí živý výřez z iPhonu');
          mode='armed';button.disabled=false;button.textContent='● Čekám na Start · zrušit';
          button.title='Zkušební video '+result.size;
        }else reset(incomplete?'Uloženo · zkontroluj výpadek nebo konec kola':'Uloženo · nahrát další kolo');
      }catch(e){reset('Chyba videa · '+e.message);}
    };
    rec.start(1000);
    timer=setTimeout(()=>{if(!test)incomplete=true;if(rec.state==='recording')rec.stop();},test?2400:150000);
  }
  button.onclick=async()=>{
    if(mode==='armed'){reset('Nahrát příští kolo');return;}
    if(mode!=='off'||!compositeReady)return;
    button.disabled=true;mode='loading';button.textContent='Připravuji záznam…';
    try{
      mixer=new AudioMixer();
      mixer.limiter.disconnect(mixer.context.destination);
      const sink=mixer.context.createMediaStreamDestination();mixer.limiter.connect(sink);
      await Promise.all([mixer.resume(),mixer.load(new URL('../../assets/audio/neon/manifest.json',import.meta.url))]);
      stream=canvas.captureStream(30);stream.addTrack(sink.stream.getAudioTracks()[0]);
      await begin(true);
    }catch(e){reset('Chyba · '+e.message);}
  };
  return (meta,ready)=>{
    compositeReady=ready;
    if(mode==='off'){
      button.disabled=!ready;
      button.title=ready?'':'Čekám na živou scénu a kalibrovaný výřez osoby z iPhonu';
    }
    if(!ready){
      if(mode==='armed')reset('Výřez není dostupný · zkusit znovu');
      // Keep the user's recording, but don't claim uninterrupted mixed reality.
      if(mode==='running'||mode==='test')incomplete=true;
    }
    if(!meta?.state||meta===prev)return;
    const s=meta.state,r=s.round,was=prev?.state;prev=meta;
    if(compositeReady&&mode==='armed'&&r&&!r.finished&&r.remaining>r.duration-4&&
        (!was?.round||was.round.finished||was.audio?.epoch!==s.audio?.epoch||r.remaining>was.round.remaining+1)){
      begin(false).catch(e=>reset('Chyba · '+e.message));
    }
    if(mode==='running'||mode==='test')mixer.ingest(s.audio);
    if(mode==='running'&&r?.finished&&!tail)tail=setTimeout(()=>{if(rec.state==='recording')rec.stop();},1800);
  };
}
