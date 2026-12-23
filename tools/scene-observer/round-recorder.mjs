import {AudioMixer} from '../../js/audio.js';
// Sample the uploaded alpha directly, including its 16:9 transparent padding.
// A passer-by at the edge should not arm a round for an empty play space.
export function playerMatteAt(rgba,width,height,torso) {
  if(!torso||!torso.every(Number.isFinite))return false;
  const [u,v]=torso;
  let hits=0;
  for(let j=-2;j<=2;j++)for(let i=-4;i<=4;i++){
    const x=Math.floor(u*width+i*.02*height),y=Math.floor((v+j*.024)*height);
    if(x>=0&&x<width&&y>=0&&y<height&&rgba[(y*width+x)*4+3]>64)hits++;
  }
  return hits>=5;
}

// Only the rendered person layer is included in canvas.captureStream.
// The DOM camera preview, or a fresh but empty matte, is not a mixed frame.
export function mixedRoundIssue({live,floor,pose,cameraId,opacity,frameAge,coverage,playerAge,synchronized}) {
  if(!live)return 'Čekám na živou arénu';
  if(!floor?.session||floor.state!=='complete'||floor.alignmentRequired)return 'Čekám na zarovnání Questu';
  if(!pose||pose.session!==floor.session)return 'Zkontroluj kalibraci iPhonu';
  if(!cameraId||cameraId!==pose.cameraId||!(frameAge>=0&&frameAge<1000))return 'Čekám na iPhone';
  if(!(opacity>0))return 'Zapni vrstvu Osoba';
  if(!Number.isFinite(coverage)||coverage<.01||!(playerAge>=0&&playerAge<500))return 'Čekám na hráče v záběru';
  if(!synchronized)return 'Čekám na společný čas obrazu a scény';
  return '';
}

export function installRoundRecorder(canvas,controls,{allowStandby=false}={}) {
  const button=document.createElement('button');
  button.className='button';button.textContent='Nahrát příští kolo';
  controls.append(button);
  let mode='off',mixer,stream,rec,prev,timer,tail,compositeReady=false,incomplete=false;
  button.disabled=!allowStandby;
  let pendingStart=false,waiting='Čekám na spojení';
  function showArmed(){
    const text=compositeReady?'● Čekám na Start · zrušit':'● '+waiting+' · zrušit';
    if(button.textContent!==text)button.textContent=text;
    button.disabled=false;
  }
  const post=async(path,body)=>{
    const r=await fetch('/api/round/'+path,{method:'POST',body,signal:AbortSignal.timeout(110000)});
    const data=await r.json();if(!r.ok)throw Error(data.error||'Chyba záznamu');return data;
  };
  function reset(text){
    pendingStart=false;
    clearTimeout(timer);clearTimeout(tail);tail=null;
    stream?.getTracks().forEach(t=>t.stop());stream=null;
    void mixer?.dispose();mixer=null;mode='off';button.textContent=text;button.disabled=!allowStandby&&!compositeReady;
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
          // Standby tests the encoder and upload only. A real round still
          // requires a synchronized camera and a new start from the game.
          if(!allowStandby&&(!compositeReady||incomplete))throw Error('Chybí živý výřez z iPhonu');
          mode='armed';showArmed();
          button.title='Zkušební video '+result.size;
        }else reset(incomplete?'Uloženo · zkontroluj výpadek nebo konec kola':'Uloženo · nahrát další kolo');
      }catch(e){reset('Chyba videa · '+e.message);}
    };
    rec.start(1000);
    timer=setTimeout(()=>{if(!test)incomplete=true;if(rec.state==='recording')rec.stop();},test?2400:150000);
  }
  button.onclick=async()=>{
    if(mode==='armed'){reset('Nahrát příští kolo');return;}
    if(mode!=='off'||(!allowStandby&&!compositeReady))return;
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
  return (meta,ready,reason)=>{
    waiting=reason||'Čekám na spojení';
    compositeReady=ready;
    if(mode==='off'){
      button.disabled=!allowStandby&&!ready;
      button.title=ready?'':allowStandby?'Připravit záznam před připojením brýlí a iPhonu':'Čekám na živou scénu a kalibrovaný výřez osoby z iPhonu';
    }
    if(mode==='armed'&&allowStandby)showArmed();
    if(mode==='running'){
      const label=ready?'● Nahrávám kolo':'⚠ '+waiting;
      if(button.textContent!==label)button.textContent=label;
    }
    if(!ready){
      if(mode==='armed'&&!allowStandby)reset('Výřez není dostupný · zkusit znovu');
      // Keep the user's recording, but don't claim uninterrupted mixed reality.
      if(mode==='running'||mode==='test')incomplete=true;
    }
    if(!meta?.state||meta===prev)return;
    const s=meta.state,r=s.round,was=prev?.state;prev=meta;
    const starting=r&&!r.finished&&r.remaining>r.duration-4;
    if(mode==='armed'&&starting&&
        (!was?.round||was.round.finished||was.audio?.epoch!==s.audio?.epoch||r.remaining>was.round.remaining+1)){
      pendingStart=true;
    }
    // A missed camera frame at the start edge can recover during countdown.
    if(mode==='armed'&&pendingStart){
      if(!starting){reset('Nenahráno · '+waiting);return;}
      if(compositeReady){
        pendingStart=false;
        begin(false).catch(e=>reset('Chyba · '+e.message));
      }
    }
    if(mode==='running'||mode==='test')mixer.ingest(s.audio);
    if(mode==='running'&&r?.finished&&!tail)tail=setTimeout(()=>{if(rec.state==='recording')rec.stop();},1800);
  };
}
