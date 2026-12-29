// How loud a WAV is along its length, for drawing it (a clip's seek bar). Read straight from the
// file's samples: nothing is decoded and no audio device is opened, and only some samples of each
// stretch are looked at, so a clip of minutes costs a millisecond or two.

/** How many samples of one stretch are looked at, at most. */
const LOOKED_AT = 160;

interface Sound {
  data: DataView;
  /** Bytes of one frame (every channel's sample). */
  frame: number;
  frames: number;
  read: (view: DataView, at: number) => number;
}

/** Where the samples of a WAV are and how to read one, or null for anything that is not a plain
 *  16-bit or 32-bit float WAV. Every length in the file is checked against the file's own. */
function open(bytes: ArrayBuffer): Sound | null {
  if (bytes.byteLength < 44) return null;
  const view = new DataView(bytes);
  const tag = (at: number) => String.fromCharCode(view.getUint8(at), view.getUint8(at + 1), view.getUint8(at + 2), view.getUint8(at + 3));
  if (tag(0) !== "RIFF" || tag(8) !== "WAVE") return null;
  let format: { kind: number; channels: number; bits: number } | null = null;
  for (let at = 12; at + 8 <= bytes.byteLength; ) {
    const name = tag(at);
    const size = Math.min(view.getUint32(at + 4, true), bytes.byteLength - at - 8);
    const body = at + 8;
    if (name === "fmt " && size >= 16) {
      const kind = view.getUint16(body, true);
      // 0xFFFE says its real kind further on.
      format = {
        kind: kind === 0xfffe && size >= 26 ? view.getUint16(body + 24, true) : kind,
        channels: view.getUint16(body + 2, true),
        bits: view.getUint16(body + 14, true),
      };
    } else if (name === "data") {
      if (!format || format.channels === 0) return null;
      const read =
        format.kind === 1 && format.bits === 16
          ? (v: DataView, i: number) => v.getInt16(i, true) / 32768
          : format.kind === 3 && format.bits === 32
            ? (v: DataView, i: number) => v.getFloat32(i, true)
            : null;
      if (!read) return null;
      const frame = (format.bits / 8) * format.channels;
      const frames = Math.floor(size / frame);
      return frames === 0 ? null : { data: new DataView(bytes, body, frames * frame), frame, frames, read };
    }
    // Chunks start at even places.
    at = body + size + (size % 2);
  }
  return null;
}

/** `count` heights, 0 to 1, of the sound in `bytes`: the loudest of each stretch against the
 *  loudest of all, lifted a little so quiet words are seen. Null when it cannot be read, or has
 *  no sound in it. */
export function wavPeaks(bytes: ArrayBuffer, count: number): number[] | null {
  const sound = open(bytes);
  if (!sound || count < 1) return null;
  const { data, frame, frames, read } = sound;
  const peaks: number[] = [];
  let top = 0;
  for (let i = 0; i < count; i++) {
    const from = Math.floor((i * frames) / count);
    const to = Math.max(from + 1, Math.floor(((i + 1) * frames) / count));
    const step = Math.max(1, Math.floor((to - from) / LOOKED_AT));
    let peak = 0;
    for (let f = from; f < to && f < frames; f += step) {
      const v = Math.abs(read(data, f * frame));
      if (v > peak) peak = v;
    }
    peaks.push(peak);
    if (peak > top) top = peak;
  }
  // Also what is not a number at all (a broken file).
  if (!(top > 0.001) || !Number.isFinite(top)) return null;
  return peaks.map((p) => Math.pow(p / top, 0.7));
}

/** `count` heights made of `peaks`: the loudest of what falls together. */
export function resample(peaks: readonly number[], count: number): number[] {
  if (count >= peaks.length) return [...peaks];
  return Array.from({ length: count }, (_, i) => {
    const from = Math.floor((i * peaks.length) / count);
    const to = Math.max(from + 1, Math.floor(((i + 1) * peaks.length) / count));
    return Math.max(...peaks.slice(from, to));
  });
}
