/**
 * Optional live microphone *levels* for the hero demo.
 *
 * Privacy: the stream goes into a Web Audio AnalyserNode and nowhere else — it is never recorded,
 * never connected to an output, never sent over the network, and there is no speech recognition.
 * Stopping releases the device (the browser's mic indicator turns off).
 */
export type MicError = 'unsupported' | 'denied' | 'no-device' | 'busy' | 'failed';

export class MicLevels {
  private stream: MediaStream | null = null;
  private ctx: AudioContext | null = null;
  private analyser: AnalyserNode | null = null;
  private time: Float32Array<ArrayBuffer> | null = null;
  private freq: Uint8Array<ArrayBuffer> | null = null;
  private bandEdges: Uint16Array | null = null;
  private bandCount = 0;
  private startId = 0;

  get active(): boolean {
    return this.analyser !== null;
  }

  async start(): Promise<void> {
    if (this.active) return;
    if (!navigator.mediaDevices?.getUserMedia || !('AudioContext' in window)) throw 'unsupported' satisfies MicError;
    const id = ++this.startId;
    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true },
        video: false,
      });
    } catch (err) {
      const name = (err as DOMException | undefined)?.name ?? '';
      if (name === 'NotAllowedError' || name === 'SecurityError') throw 'denied' satisfies MicError;
      if (name === 'NotFoundError' || name === 'OverconstrainedError') throw 'no-device' satisfies MicError;
      if (name === 'NotReadableError' || name === 'AbortError') throw 'busy' satisfies MicError;
      throw 'failed' satisfies MicError;
    }
    if (id !== this.startId) {
      stream.getTracks().forEach((t) => t.stop());
      return;
    }
    this.stream = stream;
    try {
      const ctx = new AudioContext();
      this.ctx = ctx;
      const source = ctx.createMediaStreamSource(stream);
      const analyser = ctx.createAnalyser();
      analyser.fftSize = 1024;
      analyser.smoothingTimeConstant = 0.55;
      source.connect(analyser); // analysis only — deliberately NOT connected to ctx.destination
      this.analyser = analyser;
      this.time = new Float32Array(analyser.fftSize);
      this.freq = new Uint8Array(analyser.frequencyBinCount);
      if (ctx.state === 'suspended') await ctx.resume().catch(() => {});
      if (id !== this.startId) {
        this.stop();
      }
    } catch {
      this.stop();
      throw 'failed' satisfies MicError;
    }
  }

  stop(): void {
    this.startId++;
    this.stream?.getTracks().forEach((t) => t.stop());
    this.ctx?.close().catch(() => {});
    this.stream = null;
    this.ctx = null;
    this.analyser = null;
    this.time = null;
    this.freq = null;
    this.bandEdges = null;
    this.bandCount = 0;
  }

  /** Loudness 0..1 (RMS, perceptually stretched). */
  level(): number {
    if (!this.analyser || !this.time) return 0;
    this.analyser.getFloatTimeDomainData(this.time);
    let sum = 0;
    for (let i = 0; i < this.time.length; i++) sum += this.time[i] * this.time[i];
    const rms = Math.sqrt(sum / this.time.length);
    return Math.min(1, Math.sqrt(rms * 6));
  }

  /** `n` log-spaced band magnitudes 0..1 across the voice range (~90 Hz – 6 kHz). */
  bands(out: Float32Array): void {
    if (!this.analyser || !this.freq || !this.ctx) return;
    this.analyser.getByteFrequencyData(this.freq);
    const n = out.length;
    if (!this.bandEdges || this.bandCount !== n) {
      const nyquist = this.ctx.sampleRate / 2;
      const bins = this.freq.length;
      const lo = 90;
      const hi = 6000;
      const ratio = hi / lo;
      const edges = new Uint16Array(n * 2);
      for (let b = 0; b < n; b++) {
        const f0 = lo * Math.pow(ratio, b / n);
        const f1 = lo * Math.pow(ratio, (b + 1) / n);
        const i0 = Math.max(0, Math.floor((f0 / nyquist) * bins));
        const i1 = Math.min(bins - 1, Math.max(i0 + 1, Math.ceil((f1 / nyquist) * bins)));
        edges[b * 2] = i0;
        edges[b * 2 + 1] = i1;
      }
      this.bandEdges = edges;
      this.bandCount = n;
    }
    const edges = this.bandEdges;
    for (let b = 0; b < n; b++) {
      const i0 = edges[b * 2];
      const i1 = edges[b * 2 + 1];
      let max = 0;
      for (let i = i0; i < i1; i++) max = Math.max(max, this.freq[i]);
      out[b] = Math.pow(max / 255, 1.6);
    }
  }
}

export function micErrorMessage(code: unknown): string {
  switch (code as MicError) {
    case 'denied':
      return 'Mic access was blocked — no problem, the demo works without it. (You can allow it in your browser’s site settings.)';
    case 'no-device':
      return 'No microphone found. The demo works fine without one.';
    case 'busy':
      return 'Your mic is busy in another app. The demo works fine without it.';
    case 'unsupported':
      return 'This browser can’t share mic levels here. The demo works fine without it.';
    default:
      return 'Couldn’t start the mic. The demo works fine without it.';
  }
}
