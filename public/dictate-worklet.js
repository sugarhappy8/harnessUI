// Speaking instead of typing (0.4.0): the microphone's sound, a block at a time, to the page
// (src/lib/dictate/recorder.ts). It copies the first channel and posts it; nothing else. It
// runs only while the person records, and keeps nothing.
class DictateCapture extends AudioWorkletProcessor {
  process(inputs) {
    const channel = inputs[0] && inputs[0][0];
    if (channel && channel.length > 0) {
      const chunk = new Float32Array(channel);
      this.port.postMessage(chunk, [chunk.buffer]);
    }
    return true;
  }
}

registerProcessor("dictate-capture", DictateCapture);
