const maximumVoices = 3;
const envelopeFloor = 0.0001;
const cues = new Set([
  "lift", "swing", "slam", "slash", "leap", "cast",
  "heal", "ward", "bolt", "nova", "meteor", "thrust", "parry",
]);

/**
 * @typedef {{
 *   bus: GainNode,
 *   nodes: AudioNode[],
 *   sources: Set<AudioScheduledSourceNode>,
 * }} Voice
 */

/** Local, procedural Web Audio cues for the authored animation markers. */
export function createSound() {
  /** @type {AudioContext | undefined} */
  let context;
  /** @type {AudioNode | undefined} */
  let output;
  /** @type {AudioBuffer | undefined} */
  let noiseBuffer;
  /** @type {Promise<void> | undefined} */
  let resumePending;
  /** @type {Set<Voice>} */
  const voices = new Set();

  async function enable() {
    if (!context) {
      const audio = new AudioContext();
      const limiter = audio.createDynamicsCompressor();
      limiter.threshold.value = -15;
      limiter.knee.value = 12;
      limiter.ratio.value = 6;
      limiter.attack.value = 0.002;
      limiter.release.value = 0.16;

      const gain = audio.createGain();
      gain.gain.value = 0.68;
      limiter.connect(gain).connect(audio.destination);

      const buffer = audio.createBuffer(1, audio.sampleRate * 2, audio.sampleRate);
      const samples = buffer.getChannelData(0);
      for (let i = 0; i < samples.length; i++) samples[i] = Math.random() * 2 - 1;
      noiseBuffer = buffer;
      output = limiter;
      context = audio;
    }
    if (context.state === "running") return;
    if (!resumePending) {
      resumePending = context.resume().finally(() => { resumePending = undefined; });
    }
    await resumePending;
  }

  /** @param {Voice} voice @param {number} time */
  function release(voice, time) {
    voices.delete(voice);
    voice.bus.gain.setTargetAtTime(0, time, 0.003);
    for (const source of voice.sources) source.stop(time + 0.015);
  }

  function stop() {
    if (!context) return;
    const time = context.currentTime;
    for (const voice of voices) release(voice, time);
  }

  /** @param {string} cue @param {string} palette */
  function play(cue, palette) {
    const audio = context;
    const noiseSamples = noiseBuffer;
    if (audio?.state !== "running" || !noiseSamples || !output) return;
    if (!cues.has(cue)) return;
    const time = audio.currentTime;
    const oldest = voices.values().next().value;
    if (voices.size >= maximumVoices && oldest) release(oldest, time);
    const bus = audio.createGain();
    bus.connect(output);
    /** @type {Voice} */
    const voice = { bus, nodes: [bus], sources: new Set() };
    voices.add(voice);

    /**
     * @param {AudioScheduledSourceNode} source @param {AudioNode} signal
     * @param {number} start @param {number} duration @param {number} attack
     * @param {number} level @param {number} pan
     */
    function layer(source, signal, start, duration, attack, level, pan) {
      const amplitude = /** @type {AudioContext} */ (audio).createGain();
      amplitude.gain.setValueAtTime(envelopeFloor, start);
      amplitude.gain.linearRampToValueAtTime(level, start + attack);
      const bodyEnd = start + attack + (duration - attack) * 0.55;
      amplitude.gain.exponentialRampToValueAtTime(level * 0.10, bodyEnd);
      amplitude.gain.exponentialRampToValueAtTime(envelopeFloor, start + duration);
      signal.connect(amplitude);
      voice.nodes.push(source, amplitude);
      if (pan) {
        const stereo = /** @type {AudioContext} */ (audio).createStereoPanner();
        stereo.pan.value = pan;
        amplitude.connect(stereo).connect(bus);
        voice.nodes.push(stereo);
      } else {
        amplitude.connect(bus);
      }
      voice.sources.add(source);
      source.onended = () => {
        voice.sources.delete(source);
        if (voice.sources.size) return;
        voices.delete(voice);
        for (const node of voice.nodes) node.disconnect();
      };
    }

    /**
     * @param {number} delay @param {number} duration @param {number} attack
     * @param {number} from @param {number} to @param {number} level @param {number} [pan]
     * @param {OscillatorType} [shape]
     */
    function tone(delay, duration, attack, from, to, level, pan = 0, shape = "sine") {
      const start = time + delay;
      const oscillator = /** @type {AudioContext} */ (audio).createOscillator();
      oscillator.type = shape;
      oscillator.frequency.setValueAtTime(from, start);
      oscillator.frequency.exponentialRampToValueAtTime(to, start + duration * 0.62);
      layer(oscillator, oscillator, start, duration, attack, level, pan);
      oscillator.start(start);
      oscillator.stop(start + duration);
    }

    /**
     * @param {number} delay @param {number} duration @param {number} attack
     * @param {number} from @param {number} to @param {number} level
     * @param {number} [resonance] @param {number} [pan] @param {BiquadFilterType} [type]
     */
    function noise(delay, duration, attack, from, to, level,
      resonance = 0.8, pan = 0, type = "bandpass") {
      const start = time + delay;
      const audioContext = /** @type {AudioContext} */ (audio);
      const source = audioContext.createBufferSource();
      source.buffer = /** @type {AudioBuffer} */ (noiseSamples);
      const filter = audioContext.createBiquadFilter();
      filter.type = type;
      filter.Q.value = resonance;
      filter.frequency.setValueAtTime(from, start);
      filter.frequency.exponentialRampToValueAtTime(to, start + duration * 0.78);
      source.connect(filter);
      voice.nodes.push(filter);
      layer(source, filter, start, duration, attack, level, pan);
      source.start(start, Math.random() * (2 - duration));
      source.stop(start + duration);
    }

    /** @param {number} level @param {number} pan @param {number} pitch */
    function steel(level, pan, pitch) {
      noise(0, 0.38, 0.026, 1760 * pitch, 460, level, 2.4, pan);
      tone(0.023, 0.45, 0.007, 723 * pitch, 668 * pitch, level * 0.24, pan);
      tone(0.028, 0.28, 0.005, 1613 * pitch, 1532 * pitch, level * 0.11, -pan);
      tone(0.046, 0.17, 0.004, 2521 * pitch, 2390 * pitch, level * 0.06, pan);
    }

    /** @param {number} level @param {number} pitch */
    function stone(level, pitch) {
      tone(0, 0.47, 0.003, 104 * pitch, 41 * pitch, level * 0.61, 0, "triangle");
      noise(0, 0.48, 0.004, 850, 112, level, 0.8, 0, "lowpass");
      noise(0, 0.12, 0.002, 2650, 510, level * 0.63);
      noise(0.092, 0.16, 0.006, 1060, 534, level * 0.32, 1.5, -0.39);
      noise(0.161, 0.20, 0.003, 1640, 600, level * 0.21, 1.8, 0.47);
      noise(0.235, 0.15, 0.004, 730, 315, level * 0.14, 1.2, -0.24);
    }

    switch (cue) {
      case "lift":
        noise(0, 0.74, 0.14, 180, 810, 0.34, 1.1, -0.25);
        steel(0.17, -0.10, 0.71);
        tone(0, 0.58, 0.105, 50, 84, 0.16, 0, "triangle");
        break;
      case "swing":
        noise(0, 0.55, 0.081, 420, 108, 0.55, 1.0, -0.35);
        noise(0.035, 0.44, 0.046, 1380, 220, 0.37, 1.6, 0.38);
        tone(0, 0.39, 0.075, 117, 51, 0.29);
        steel(0.33, 0.29, 0.87);
        break;
      case "slam":
        stone(0.77, 1);
        steel(0.21, 0.12, 0.60);
        break;
      case "slash":
        noise(0, 0.34, 0.021, 2450, 280, 0.57, 1.6, -0.47);
        noise(0.025, 0.30, 0.037, 645, 158, 0.41, 1.2, 0.41);
        tone(0.018, 0.27, 0.02, 151, 59, 0.25);
        steel(0.36, 0.37, 1.12);
        break;
      case "leap":
        stone(0.47, 0.91);
        noise(0.015, 0.63, 0.085, 865, 170, 0.30, 1.5, -0.31);
        break;
      case "cast":
        noise(0, 1.24, 0.10, 430, 1610, 0.36, 2.8, -0.37);
        noise(0.025, 0.92, 0.063, 1320, 760, 0.21, 3.4, 0.42);
        tone(0.012, 1.12, 0.12, 130, 178, 0.24, 0, "triangle");
        tone(0.048, 1.27, 0.09, 448, 347, 0.13, -0.28);
        tone(0.068, 1.32, 0.14, 667, 469, 0.12, 0.29);
        break;
      case "heal":
        tone(0, 0.94, 0.024, 392, 392, 0.13, -0.20);
        tone(0.11, 0.83, 0.026, 494, 494, 0.11, 0.14);
        tone(0.23, 1.15, 0.038, 587, 587, 0.12, 0.29);
        tone(0.24, 0.85, 0.020, 1175, 1175, 0.043, -0.26);
        noise(0.03, 1.03, 0.25, 1150, 2140, 0.12, 2.6, 0.17);
        break;
      case "ward":
        tone(0, 1.26, 0.073, 109, 110, 0.24, 0, "triangle");
        tone(0.04, 1.25, 0.14, 165, 165, 0.15, -0.30);
        tone(0.07, 1.25, 0.16, 220, 220, 0.13, 0.30);
        tone(0.09, 0.92, 0.058, 330, 330, 0.068, -0.18);
        noise(0, 0.75, 0.061, 740, 410, 0.23, 2.8, 0.24);
        break;
      case "bolt":
        noise(0, 0.12, 0.002, 2600, 510, 0.48, 1.9, -0.13);
        tone(0, 0.21, 0.003, 247, 66, 0.24, 0, "triangle");
        noise(0.046, 0.18, 0.004, 1690, 1030, 0.22, 3.1, 0.42);
        noise(0.105, 0.19, 0.003, 1490, 560, 0.15, 2.1, -0.34);
        break;
      case "nova":
        tone(0, 0.86, 0.027, 136, 55, 0.34, 0, "triangle");
        noise(0, 1.08, 0.11, 370, 826, 0.37, 1.4);
        noise(0.048, 1.24, 0.16, 780, 1730, 0.24, 2.5, -0.53);
        noise(0.083, 1.19, 0.19, 1010, 2090, 0.22, 2.1, 0.53);
        tone(0.11, 1.14, 0.12, 293, 436, 0.095, 0.34);
        break;
      case "meteor":
        stone(0.61, 0.78);
        noise(0, 1.59, 0.047, 560, 92, 0.47, 0.8, 0, "lowpass");
        noise(0.06, 1.19, 0.10, 1870, 480, 0.28, 1.6, 0.35);
        noise(0.20, 0.31, 0.024, 455, 122, 0.32, 1.5, -0.4);
        noise(0.34, 0.48, 0.016, 1170, 390, 0.21, 1.4, 0.18);
        break;
      case "thrust":
        noise(0, 0.25, 0.019, 880, 3410, 0.42, 2.3, 0.16);
        tone(0.015, 0.21, 0.016, 678, 1520, 0.12, 0.28);
        noise(0.083, 0.16, 0.003, 2810, 940, 0.21, 2, -0.15);
        break;
      case "parry":
        noise(0, 0.095, 0.002, 2460, 1120, 0.43, 1.7);
        tone(0, 0.65, 0.004, 649, 640, 0.22, -0.16);
        tone(0.004, 0.78, 0.006, 1111, 1107, 0.13, 0.25);
        tone(0.01, 0.52, 0.004, 1819, 1795, 0.092, -0.30);
        tone(0.016, 0.29, 0.004, 2758, 2701, 0.052, 0.39);
        break;
    }

    const accent = cue === "cast" ? 1 : 0.53;
    switch (palette) {
      case "ember":
        noise(0.008, 0.41, 0.019, 1960, 480, accent * 0.34, 1.1, -0.27);
        noise(0.091, 0.16, 0.003, 2650, 1070, accent * 0.17, 2.3, 0.47);
        tone(0.026, 0.36, 0.014, 237, 86, accent * 0.13, 0, "triangle");
        break;
      case "frost":
        noise(0.014, 0.55, 0.023, 3870, 1480, accent * 0.25, 4, 0.32);
        tone(0.027, 0.70, 0.012, 1293, 1271, accent * 0.085, -0.53);
        tone(0.083, 0.62, 0.015, 1913, 1905, accent * 0.047, 0.48);
        break;
      case "void":
        noise(0, 0.77, 0.074, 780, 156, accent * 0.39, 3, -0.35);
        tone(0.006, 0.79, 0.059, 277, 139, accent * 0.19, 0.27);
        tone(0.033, 0.73, 0.093, 294, 147, accent * 0.13, -0.37);
        break;
      case "jade":
        noise(0.018, 0.74, 0.09, 670, 1620, accent * 0.21, 2.8, -0.31);
        tone(0.027, 0.66, 0.067, 294, 311, accent * 0.086, 0.22);
        tone(0.072, 0.58, 0.043, 466, 523, accent * 0.064, -0.27);
        break;
      case "gold":
        tone(0.007, 0.66, 0.012, 523, 523, accent * 0.11, -0.21);
        tone(0.047, 0.76, 0.014, 784, 784, accent * 0.088, 0.24);
        tone(0.074, 0.61, 0.017, 1047, 1047, accent * 0.062, -0.26);
        break;
    }
  }

  return { enable, play, stop };
}
