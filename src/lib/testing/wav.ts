// A WAV file built in a test (0.4.1 T5): PCM with the given samples (-1..1).
/** A WAV file: `format` 1 (PCM) with `bits` per sample, `channels`, at `rate`, of `samples`. */
export function wav(samples: number[], opts: { rate?: number; channels?: number; bits?: number; format?: number; extra?: boolean } = {}): ArrayBuffer {
  const rate = opts.rate ?? 24_000;
  const channels = opts.channels ?? 1;
  const bits = opts.bits ?? 16;
  const format = opts.format ?? 1;
  const bytesPer = bits / 8;
  const data = samples.length * bytesPer;
  // An extra chunk before "data" (as some writers add "LIST"), of odd length to test padding.
  const extra = opts.extra ? 8 + 3 + 1 : 0;
  const buf = new ArrayBuffer(44 + extra + data);
  const v = new DataView(buf);
  const text = (at: number, s: string) => [...s].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0)));
  text(0, "RIFF");
  v.setUint32(4, 36 + extra + data, true);
  text(8, "WAVE");
  text(12, "fmt ");
  v.setUint32(16, 16, true);
  v.setUint16(20, format, true);
  v.setUint16(22, channels, true);
  v.setUint32(24, rate, true);
  v.setUint32(28, rate * channels * bytesPer, true);
  v.setUint16(32, channels * bytesPer, true);
  v.setUint16(34, bits, true);
  let at = 36;
  if (opts.extra) {
    text(at, "LIST");
    v.setUint32(at + 4, 3, true);
    at += 12;
  }
  text(at, "data");
  v.setUint32(at + 4, data, true);
  at += 8;
  samples.forEach((x, i) => {
    if (bits === 16) v.setInt16(at + i * 2, Math.round(x * 32767), true);
    else v.setUint8(at + i, 128);
  });
  return buf;
}
