const clips = ['shot', 'pan'];
const maxAgeMs = 250;

// Use the same mono cues, stereo spread and impact gain as the headset.
export function playCue(context, buffer, event, output=context.destination) {
    const source = context.createBufferSource();
    const gain = context.createGain();
    const panner = context.createStereoPanner();
    source.buffer = buffer;
    gain.gain.value = Math.max(0, Math.min(1.35, event.gain)) * .8;
    panner.pan.value = Math.max(-1, Math.min(1, event.pan)) * .85;
    source.connect(gain).connect(panner).connect(output);
    source.onended = () => { source.disconnect(); gain.disconnect(); panner.disconnect(); };
    source.start();
    return source;
}

export function createObserverAudio(button) {
    let context, buffers, enabled = false, epoch, cursor = 0, pending = [];
    const playing = new Set();
    function stop() {
        pending = [];
        for (const voice of playing) voice.stop();
        playing.clear();
    }
    function reset() { stop(); epoch = undefined; cursor = 0; }
    function updateButton() {
        const on = enabled && context?.state === 'running';
        button.setAttribute('aria-pressed',String(on));
        button.textContent = on ? 'Ztlumit zvuk' : 'Zapnout zvuk';
    }
    button.onclick = async () => {
        if (enabled && context.state === 'running') {
            enabled = false; stop(); updateButton(); return;
        }
        button.disabled = true;
        try {
            context ??= new AudioContext();
            context.onstatechange = updateButton;
            await context.resume();
            if (!buffers) {
                buffers = Object.fromEntries(await Promise.all(clips.map(async kind => {
                    const response = await fetch(new URL('./audio/'+kind+'.wav',import.meta.url));
                    if (!response.ok) throw Error('Missing audio clip '+kind);
                    return [kind, await context.decodeAudioData(await response.arrayBuffer())];
                })));
            }
            enabled = true; pending = []; updateButton();
        } catch (error) {
            enabled = false; updateButton(); button.textContent='Retry sound'; console.error(error);
        } finally { button.disabled = false; }
    };
    document.addEventListener('visibilitychange',()=>{ if(document.hidden)stop(); });
    function ingest(audio, sourceTime) {
        if (!audio || !Array.isArray(audio.events)) return;
        if (epoch !== audio.epoch) {
            stop(); epoch=audio.epoch; cursor=audio.events.at(-1)?.id ?? 0; return;
        }
        for (const e of audio.events) {
            if (e.id <= cursor) continue;
            cursor=e.id;
            if (enabled && context.state==='running' && !document.hidden && buffers[e.kind]
                && sourceTime-e.at<=maxAgeMs) pending.push(e);
        }
    }
    function draw(sourceTime) {
        while (pending.length && pending[0].at <= sourceTime) {
            const e=pending.shift();
            if (sourceTime-e.at>maxAgeMs || document.hidden || !enabled || context.state!=='running') continue;
            const level=Number(document.querySelector?.('#volume')?.value??100)/100;
            const source=playCue(context,buffers[e.kind],{...e,gain:e.gain*level});
            playing.add(source);
            source.addEventListener('ended',()=>playing.delete(source),{once:true});
        }
    }
    return {ingest,draw,reset};
}
