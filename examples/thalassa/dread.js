// Recorded voices and synthesized ambience share one stereo cavern response.
const between = (min = 0, max = 1) => min + (max - min) * Math.random();
const SILENT = 0.00005;

/** @param {BaseAudioContext} context */
function makeBuffers(context) {
    const rate = context.sampleRate;
    const noise = context.createBuffer(1, 22050 * 12, 22050);
    const samples = noise.getChannelData(0);
    for (let i = 0; i < samples.length; i++) samples[i] = between(-1, 1);

    const cavern = context.createBuffer(2, rate * 3.2, rate);
    for (let channel = 0; channel < 2; channel++) {
        const response = cavern.getChannelData(channel);
        const firstReflection = Math.round(rate * (0.047 + channel * 0.013));
        let dark = 0;
        for (let i = firstReflection; i < response.length; i++) {
            const t = (i - firstReflection) / rate;
            dark += (between(-1, 1) - dark) * 0.18;
            response[i] = dark * Math.min(1, t * 38) * Math.exp(-t * 2.45);
        }
        for (const [seconds, gain] of [[0.071, 0.5], [0.137, -0.36], [0.231, 0.21]]) {
            response[Math.round(rate * (seconds + channel * 0.021))] += gain;
        }
    }
    return {noise, cavern};
}

/** @param {BaseAudioContext} context @param {GainNode} master */
async function makeVoices(context, master, strict = false) {
    /** @param {string} name */
    async function load(name) {
        try {
            const response = await fetch(new URL(name + '.wav', import.meta.url));
            if (!response.ok) throw Error(name + ': HTTP ' + response.status);
            return await context.decodeAudioData(await response.arrayBuffer());
        } catch (error) {
            if (strict) throw error;
            console.warn('Thalassa sound unavailable', name, error);
            return null;
        }
    }
    const [gnash, grit, sob, lament] = await Promise.all(['gnash', 'grit', 'sob', 'lament'].map(load));
    const {noise, cavern} = makeBuffers(context);
    const reverb = context.createConvolver();
    reverb.buffer = cavern;
    const wet = context.createGain();
    wet.gain.value = 0.58;
    reverb.connect(wet).connect(master);

    /**
     * @param {AudioScheduledSourceNode} source @param {AudioNode} input
     * @param {number} time @param {number} length @param {number} pan
     * @param {number[][]} points @param {number} offset
     */
    function play(source, input, time, length, pan, points, offset = 0) {
        const envelope = context.createGain();
        const stereo = context.createStereoPanner();
        stereo.pan.value = pan;
        envelope.gain.setValueAtTime(SILENT, time);
        for (const [fraction, gain] of points) {
            envelope.gain.exponentialRampToValueAtTime(gain, time + fraction * length);
        }
        envelope.gain.exponentialRampToValueAtTime(SILENT, time + length);
        input.connect(envelope).connect(stereo);
        stereo.connect(master);
        stereo.connect(reverb);
        source.onended = () => {
            if (source !== input) source.disconnect();
            input.disconnect();
            envelope.disconnect();
            stereo.disconnect();
        };
        if (source instanceof AudioBufferSourceNode) source.start(time, offset);
        else source.start(time);
        source.stop(time + length);
    }

    /**
     * @param {number} time @param {number} length @param {number} frequency
     * @param {number} endFrequency @param {number} pan @param {number[][]} points
     */
    function tone(time, length, frequency, endFrequency, pan, points) {
        const oscillator = context.createOscillator();
        oscillator.frequency.setValueAtTime(frequency, time);
        oscillator.frequency.exponentialRampToValueAtTime(endFrequency, time + length);
        play(oscillator, oscillator, time, length, pan, points);
    }

    /**
     * @param {number} time @param {number} length @param {number} frequency
     * @param {number} endFrequency @param {number} q @param {number} pan
     * @param {number[][]} points
     */
    function air(time, length, frequency, endFrequency, q, pan, points) {
        const source = context.createBufferSource();
        source.buffer = noise;
        const filter = context.createBiquadFilter();
        filter.type = 'bandpass';
        filter.Q.value = q;
        filter.frequency.setValueAtTime(frequency, time);
        filter.frequency.exponentialRampToValueAtTime(endFrequency, time + length);
        source.connect(filter);
        play(source, filter, time, length, pan, points, between(0, noise.duration - length));
    }

    /** @param {number} time */
    function bell(time) {
        const pan = between(-0.45, 0.45);
        const root = between(89, 93);
        // Hum, prime, tierce, quint and nominal decay at different rates.
        const modes = [
            [0.5, 0.11, 12], [1, 0.13, 9.5], [1.19, 0.066, 6.7],
            [1.5, 0.043, 5.2], [2, 0.042, 4.2], [2.4, 0.019, 2.7], [3.01, 0.01, 1.8],
        ];
        for (const [ratio, level, length] of modes) {
            const frequency = root * ratio;
            tone(time, length, frequency, frequency, pan,
                [[0.009, level], [0.22, level * 0.28], [0.62, level * 0.04]]);
        }
        tone(time, 8, root * 1.009, root * 1.009, pan + 0.12, [[0.02, 0.036], [0.35, 0.009]]);
        air(time, 1.1, 740, 410, 0.8, pan, [[0.05, 0.12], [0.35, 0.012]]);
        return 12;
    }

    /** @param {number} time */
    function wind(time) {
        const length = between(6, 11);
        const pan = between(-0.6, 0.6);
        air(time, length, between(300, 410), between(110, 170), 0.55, pan,
            [[0.18, 0.08], [0.4, 0.21], [0.58, 0.076], [0.72, 0.13], [0.92, 0.018]]);
        air(time + 0.6, length - 0.6, 840, 320, 1.3, -pan,
            [[0.25, 0.027], [0.49, 0.09], [0.84, 0.018]]);
        return length;
    }

    /** @param {number} time */
    function chain(time) {
        const pan = between(-0.8, 0.8);
        const length = between(3.1, 5.2);
        air(time, length, 510, 160, 1.8, pan, [[0.17, 0.12], [0.46, 0.21], [0.67, 0.055]]);
        for (const frequency of [181, 263, 277, 413]) {
            tone(time + between(0, 0.18), length - 0.2, frequency, frequency * between(0.7, 0.86),
                pan, [[0.13, 0.008], [0.36, 0.018], [0.57, 0.007]]);
        }
        for (const delay of [between(0.55, 1.2), between(1.38, 2.1), between(2.35, 3)]) {
            air(time + delay, 0.52, between(460, 1100), 350, 4, pan, [[0.04, 0.22], [0.29, 0.033]]);
        }
        return length;
    }

    /** @param {number} time */
    function impact(time) {
        const pan = between(-0.7, 0.7);
        const count = Math.random() < 0.35 ? 2 : 1;
        for (let i = 0; i < count; i++) {
            const hit = time + i * between(0.7, 1.75);
            tone(hit, 1.5, 72, 43, pan, [[0.034, 0.085], [0.24, 0.027]]);
            air(hit, 1.9, 230, 93, 0.8, pan, [[0.065, 0.27], [0.38, 0.061]]);
        }
        return 3.7;
    }

    /** @param {number} time */
    function creature(time) {
        const pan = between(-0.32, 0.32);
        const length = between(6, 8.6);
        const root = between(61, 77);
        for (const [ratio, level] of [[1, 0.072], [2.03, 0.042], [2.98, 0.017], [4.1, 0.007]]) {
            const frequency = root * ratio;
            tone(time, length, frequency, frequency * 0.64, pan,
                [[0.12, level * 0.13], [0.35, level], [0.47, level * 0.28],
                 [0.58, level * 0.7], [0.86, level * 0.08]]);
        }
        air(time, length, 190, 86, 2.1, pan + 0.23,
            [[0.19, 0.063], [0.33, 0.18], [0.51, 0.072], [0.65, 0.13], [0.88, 0.02]]);
        air(time + 0.5, length - 0.5, 730, 280, 3.6, pan - 0.23,
            [[0.15, 0.08], [0.33, 0.17], [0.57, 0.05], [0.73, 0.12]]);
        return length;
    }

    // Alternate takes and sides. Keep the dry close sounds separate from
    // the voice across the ravine, including when both tails overlap.
    let side = Math.random() < 0.5 ? -1 : 1;
    let secondGrind = false, secondCry = false;
    /**
     * @param {AudioBuffer} buffer @param {number} time @param {number} speed
     * @param {number} level @param {number} pan
     */
    function sample(buffer, time, speed, level, pan) {
        const source = context.createBufferSource();
        source.buffer = buffer;
        source.playbackRate.value = speed;
        const length = buffer.duration / speed;
        play(source, source, time, length, pan, [[0.012 / length, level], [1 - 0.05 / length, level]]);
        return length;
    }
    /** @param {number} time */
    function teeth(time) {
        const take = secondGrind ? grit ?? gnash : gnash ?? grit;
        secondGrind = !secondGrind;
        side = -side;
        return take ? sample(take, time, between(0.79, 0.96), 0.38, side * between(0.45, 0.72)) : chain(time);
    }
    /** @param {number} time */
    function cry(time) {
        const take = secondCry ? lament ?? sob : sob ?? lament;
        secondCry = !secondCry;
        return take ? sample(take, time, between(0.93, 1.04), take === sob ? 0.45 : 0.23,
            -side * between(0.27, 0.52)) : creature(time);
    }
    return {bell, wind, chain, impact, creature, teeth, cry};
}

// Short, dry steel transients. The first hook can fire while the longer
// ambience samples are still downloading.
/** @param {GainNode} master @param {number} hand @param {boolean} caught @param {number} time */
function latch(master, hand, caught, time) {
    const ctx = master.context;
    const pan = ctx.createStereoPanner();
    pan.pan.value = hand ? .54 : -.54;
    pan.connect(master);
    const modes = caught
        ? [[0, 164, 83, .25, .12], [0, 1780, 1540, .08, .078], [.034, 945, 900, .12, .18], [.042, 2760, 2740, .044, .24]]
        : [[0, 1235, 720, .085, .075], [.018, 2170, 2050, .045, .12]];
    let live = modes.length;
    for (const [delay, hz, end, gain, seconds] of modes) {
        const source = ctx.createOscillator(), envelope = ctx.createGain();
        const t = time + delay;
        source.frequency.setValueAtTime(hz, t);
        source.frequency.exponentialRampToValueAtTime(end, t + seconds);
        envelope.gain.setValueAtTime(0, t);
        envelope.gain.linearRampToValueAtTime(gain, t + .002);
        envelope.gain.exponentialRampToValueAtTime(SILENT, t + seconds);
        source.connect(envelope).connect(pan);
        source.onended = () => {
            source.disconnect();
            envelope.disconnect();
            if (!--live) pan.disconnect();
        };
        source.start(t);
        source.stop(t + seconds);
    }
}

// Check each take in isolation before exercising the combined mix.
export async function checkDread(){
    const ctx=new OfflineAudioContext(2,24000*34,24000);
    const master=ctx.createGain();
    master.gain.value=.44;
    master.connect(ctx.destination);
    const voices=await makeVoices(ctx,master,true);
    latch(master, 0, true, .02);
    latch(master, 1, false, .33);
    let time=.6;
    const starts=[voices.teeth,voices.teeth,voices.cry,voices.cry].map(voice=>{
        const start=time;
        time+=voice(time)+.8;
        return start;
    });
    Object.values(voices).forEach((voice,i)=>voice(time+i*.28));
    const rendered=await ctx.startRendering();
    for (const [hand, start] of [[0, .02], [1, .33]]) {
        const power = (/** @type {number} */ channel) => rendered.getChannelData(channel)
            .subarray(start*ctx.sampleRate,(start+.12)*ctx.sampleRate).reduce((sum,v)=>sum+v*v,0);
        if (!(power(hand)>2*power(1-hand))) throw Error('Missing directional chain sound');
    }
    let peak=0;
    for(const channel of [0,1])for(const x of rendered.getChannelData(channel))peak=Math.max(peak,Math.abs(x));
    if(!(peak>.002&&peak<1))throw Error('Atmosphere audio peak '+peak);
    for(const start of starts){
        let energy=0;
        for(const channel of [0,1]){
            const samples=rendered.getChannelData(channel);
            for(let i=Math.floor((start+.15)*ctx.sampleRate);i<(start+1.9)*ctx.sampleRate;i++)energy+=samples[i]**2;
        }
        if(!(energy/ctx.sampleRate>1e-5))throw Error('Silent Thalassa sound at '+start);
    }
}
/** @typedef {Awaited<ReturnType<typeof makeVoices>>} Voices */
/** @typedef {keyof Voices} Cue */
export function createDread(highlands = false) {
    /** @type {AudioContext | undefined} */
    let context;
    /** @type {GainNode | undefined} */
    let master;
    /** @type {Voices | undefined} */
    let voices;
    let muted = false;
    let outputAudible = false;
    let disposed = false;
    let timer = 0;
    /** @type {Cue | undefined} */
    let previous;
    /** @type {Cue[]} */
    const opening = highlands ? ['wind', 'bell'] : ['teeth', 'cry', 'bell'];
    /** @type {Cue[]} */
    const order = highlands ? ['wind', 'wind', 'bell', 'chain'] : ['bell', 'wind', 'wind', 'chain', 'impact', 'creature', 'teeth', 'cry', 'teeth', 'cry'];
    /** @type {Cue[]} */
    let remaining = [];

    function stopScheduling() {
        window.clearTimeout(timer);
        timer = 0;
    }

    /** @param {number} delay */
    function schedule(delay) {
        timer = window.setTimeout(() => {
            timer = 0;
            if (!voices || context?.state !== 'running' || document.hidden || muted) return;
            let cue = opening.shift();
            if (!cue) {
                if (!remaining.length) remaining = [...order];
                const candidates = remaining.filter(name => name !== previous);
                const choices = candidates.length ? candidates : remaining;
                cue = choices[Math.floor(between(0, choices.length))];
                remaining.splice(remaining.indexOf(cue), 1);
            }
            previous = cue;
            const length = voices[cue](context.currentTime + 0.04);
            const gap = opening.length ? between(0.65, 1.1) : between(2.2, 7.5);
            schedule((length + gap) * 1000);
        }, delay);
    }

    function update() {
        if (!context || !master || disposed) return;
        const audible = !document.hidden && !muted && context.state === 'running';
        if (audible !== outputAudible) {
            outputAudible = audible;
            master.gain.setTargetAtTime(audible ? 0.44 : 0, context.currentTime, 0.035);
        }
        if (!audible) stopScheduling();
        else if (voices && !timer) schedule(previous ? between(3500, 7500) : 650);
    }

    function start() {
        if (muted || disposed || typeof window === 'undefined' || !window.AudioContext) return;
        if (!context) {
            try {
                context = new window.AudioContext();
            } catch {
                return;
            }
            master = context.createGain();
            master.gain.value = 0;
            master.connect(context.destination);
            void makeVoices(context, master).then(bank => {
                if (disposed) return;
                voices = bank;
                update();
            });
            document.addEventListener('visibilitychange', update);
            context.addEventListener('statechange', update);
        }
        if (context.state !== 'running' && !document.hidden) {
            void context.resume().then(update, () => {});
        }
        update();
    }

    /** @param {boolean} value */
    function setMuted(value) {
        muted = value;
        update();
    }

    function dispose() {
        disposed = true;
        if (!context) return;
        stopScheduling();
        document.removeEventListener('visibilitychange', update);
        context.removeEventListener('statechange', update);
        master?.disconnect();
        void context.close().catch(() => {});
        context = undefined;
    }

    /** @param {number} hand @param {boolean} caught */
    function hook(hand, caught) {
        if (context && master && !disposed && !document.hidden && !muted)
            latch(master, hand, caught, context.currentTime);
    }
    return {start, hook, setMuted, dispose};
}
