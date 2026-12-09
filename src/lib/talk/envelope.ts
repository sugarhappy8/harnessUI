// How loud a sound is over time, read from its WAV bytes (0.4.1 T5): the talk circle grows with
// the reply's sound while it speaks. Read from the bytes read aloud already holds, so how the
// sound is played is not touched (no Web Audio graph on the <audio> element).
//
// Only plain PCM WAV with 16-bit samples is read (what the voice engine writes); anything else is
// `null`, and the circle pulses instead.

/** The envelope's step: one RMS for each 20 ms. */
export const ENVELOPE_FRAME_S = 0.02;

export interface Envelope {
  frameSeconds: number;
  /** The RMS (0..1) of each frame, the channels mixed. */
  rms: Float32Array;
}

function tag(v: DataView, at: number): string {
  return String.fromCharCode(v.getUint8(at), v.getUint8(at + 1), v.getUint8(at + 2), v.getUint8(at + 3));
}

/** The 20 ms RMS envelope of a PCM16 WAV file; `null` for any other bytes. */
export function wavEnvelope(bytes: ArrayBuffer): Envelope | null {
  if (bytes.byteLength < 12) return null;
  const v = new DataView(bytes);
  if (tag(v, 0) !== "RIFF" || tag(v, 8) !== "WAVE") return null;
  let channels = 0;
  let rate = 0;
  let pcm16 = false;
  let at = 12;
  while (at + 8 <= bytes.byteLength) {
    const id = tag(v, at);
    const size = v.getUint32(at + 4, true);
    const body = at + 8;
    if (id === "fmt " && size >= 16 && body + 16 <= bytes.byteLength) {
      const format = v.getUint16(body, true);
      channels = v.getUint16(body + 2, true);
      rate = v.getUint32(body + 4, true);
      pcm16 = format === 1 && v.getUint16(body + 14, true) === 16;
    } else if (id === "data") {
      if (!pcm16 || channels < 1 || rate < 1) return null;
      const end = Math.min(bytes.byteLength, body + size);
      const frames = Math.floor((end - body) / (2 * channels));
      const per = Math.max(1, Math.round(rate * ENVELOPE_FRAME_S));
      const rms = new Float32Array(Math.ceil(frames / per));
      for (let f = 0; f < rms.length; f++) {
        const first = f * per;
        const last = Math.min(frames, first + per);
        let sum = 0;
        for (let i = first; i < last; i++) {
          for (let c = 0; c < channels; c++) {
            const x = v.getInt16(body + (i * channels + c) * 2, true) / 32768;
            sum += x * x;
          }
        }
        rms[f] = Math.sqrt(sum / ((last - first) * channels));
      }
      return { frameSeconds: per / rate, rms };
    }
    // Chunks are padded to an even length.
    at = body + size + (size % 2);
  }
  return null;
}

/** The envelope's RMS at `seconds` into the sound; 0 outside it. */
export function envelopeAt(env: Envelope, seconds: number): number {
  if (!(seconds >= 0)) return 0;
  return env.rms[Math.floor(seconds / env.frameSeconds)] ?? 0;
}
