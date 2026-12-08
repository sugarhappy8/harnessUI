// A fake microphone, audio context and worklet node (jsdom has none), shared by the tests of the
// 0.4.0 recorder and the 0.4.1 listener (src/lib/dictate/recorder.test.ts,
// src/lib/talk/listener.test.ts): what was asked for, what was made, and what was let go.
// `feed` posts a block of sound as the worklet would. `hold*` keeps a step waiting until the
// test lets it finish, so a close or an abort can land in the middle of opening. `loseTrack`
// ends the track as the browser does when the microphone is lost (unplugged, taken, revoked).
import { vi } from "vitest";

export interface FakeMicrophoneOptions {
  /** `getUserMedia` refuses with an error of this name. */
  refuse?: string;
  /** The audio context's sample rate (48 kHz unless given). */
  rate?: number;
  /** `getUserMedia` waits for `grantMic()`. */
  holdMic?: boolean;
  /** `addModule` waits for `loadModule()` (or `failModule(name)`). */
  holdModule?: boolean;
  /** `addModule` fails with an error of this name. */
  failModule?: string;
  /** The worklet node cannot be made. */
  failNode?: boolean;
  /** The audio context's state when made ("running" unless given). */
  state?: AudioContextState;
  /** Called when the source is connected to the node: the last step of opening. */
  onConnect?: () => void;
}

type Port = { onmessage: ((e: { data: Float32Array }) => void) | null };

const named = (name: string) => Object.assign(new Error(name), { name });

function deferred() {
  let resolve!: () => void;
  let reject!: (err: unknown) => void;
  const promise = new Promise<void>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

export function fakeMicrophone(opts: FakeMicrophoneOptions = {}) {
  const ended = new Set<() => void>();
  const track = {
    stop: vi.fn(),
    addEventListener: vi.fn((type: string, fn: () => void) => {
      if (type === "ended") ended.add(fn);
    }),
    removeEventListener: vi.fn((type: string, fn: () => void) => {
      if (type === "ended") ended.delete(fn);
    }),
  };
  const stream = { getTracks: () => [track] };
  const mic = deferred();
  if (!opts.holdMic) mic.resolve();
  const getUserMedia = vi.fn<(constraints?: MediaStreamConstraints) => Promise<typeof stream>>(async () => {
    await mic.promise;
    if (opts.refuse) throw named(opts.refuse);
    return stream;
  });
  const module = deferred();
  if (!opts.holdModule && !opts.failModule) module.resolve();
  // A failure is made when the module is asked for, not before: no rejection left unhandled.
  const addModule = vi.fn<(url: string) => Promise<void>>(() =>
    opts.failModule && !opts.holdModule ? Promise.reject(named(opts.failModule)) : module.promise,
  );
  const close = vi.fn(() => Promise.resolve());
  // As WebKit's can: a resume that never settles.
  const resume = vi.fn(() => new Promise<void>(() => undefined));
  const contexts: unknown[] = [];
  const ports: Port[] = [];
  const sources: { connect: ReturnType<typeof vi.fn>; disconnect: ReturnType<typeof vi.fn> }[] = [];
  const nodes: { disconnect: ReturnType<typeof vi.fn> }[] = [];
  class FakeContext {
    sampleRate = opts.rate ?? 48_000;
    state: AudioContextState = opts.state ?? "running";
    audioWorklet = { addModule };
    close = close;
    resume = resume;
    constructor() {
      contexts.push(this);
    }
    createMediaStreamSource() {
      const source = { connect: vi.fn(() => opts.onConnect?.()), disconnect: vi.fn() };
      sources.push(source);
      return source;
    }
  }
  class FakeNode {
    port: Port = { onmessage: null };
    disconnect = vi.fn();
    constructor() {
      if (opts.failNode) throw named("InvalidStateError");
      ports.push(this.port);
      nodes.push(this);
    }
  }
  vi.stubGlobal("navigator", { mediaDevices: { getUserMedia }, platform: "Win32" });
  vi.stubGlobal("AudioContext", FakeContext);
  vi.stubGlobal("AudioWorkletNode", FakeNode);
  /** A block of sound from the worklet, as long as there is a node listening. */
  const feed = (samples: Float32Array) => ports[0]?.onmessage?.({ data: samples });
  return {
    track,
    getUserMedia,
    addModule,
    close,
    resume,
    contexts,
    ports,
    sources,
    nodes,
    feed,
    grantMic: () => mic.resolve(),
    loadModule: () => module.resolve(),
    failModule: (name: string) => module.reject(named(name)),
    /** The browser ends the track: the microphone is gone. */
    loseTrack: () => {
      for (const fn of [...ended]) fn();
    },
    /** How many "ended" handlers are listening now. */
    endedListeners: () => ended.size,
  };
}

export type FakeMicrophone = ReturnType<typeof fakeMicrophone>;
