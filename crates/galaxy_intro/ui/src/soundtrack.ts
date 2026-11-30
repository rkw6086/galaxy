// An original eight-second cue. Soft triangle pads carry the harmony under a
// small electric-piano motif, voiced in D major with added sixths and ninths.
type Note = [start: number, midi: number, length: number, level: number, pad?: boolean];

const notes: Note[] = [
  [0.25, 50, 3.4, 0.13, true], [0.32, 57, 3.4, 0.10, true],
  [0.43, 66, 3.3, 0.07, true], [0.61, 64, 3.0, 0.065, true],
  [0.76, 69, 1.35, 0.18], [1.39, 73, 1.4, 0.13], [2.1, 76, 1.55, 0.12],
  [2.82, 74, 1.3, 0.14], [3.34, 55, 2.4, 0.11, true],
  [3.42, 62, 2.3, 0.08, true], [3.48, 71, 2.2, 0.06, true],
  [3.83, 71, 1.55, 0.14], [4.61, 69, 1.48, 0.15],
  [5.26, 50, 2.45, 0.10, true], [5.36, 57, 2.34, 0.09, true],
  [5.44, 66, 2.2, 0.06, true], [5.65, 74, 2.06, 0.13],
];

export function playScore(context: AudioContext, elapsed: number) {
  const master = context.createGain();
  master.gain.value = 0.34;
  master.connect(context.destination);

  for (const [start, midi, duration, level, pad] of notes) {
    if (start + duration <= elapsed) continue;
    const oscillator = context.createOscillator();
    const envelope = context.createGain();
    oscillator.type = pad ? "triangle" : "sine";
    oscillator.frequency.value = 440 * 2 ** ((midi - 69) / 12);
    const when = context.currentTime + Math.max(0, start - elapsed);
    const remaining = duration - Math.max(0, elapsed - start);
    const attack = Math.min(pad ? 0.52 : 0.016, remaining / 3);
    const end = when + remaining;
    envelope.gain.setValueAtTime(0.0001, when);
    envelope.gain.exponentialRampToValueAtTime(level, when + attack);
    if (pad) envelope.gain.setValueAtTime(level, Math.max(when + attack, end - 0.8));
    envelope.gain.exponentialRampToValueAtTime(0.0001, end);
    oscillator.connect(envelope);
    envelope.connect(master);
    oscillator.onended = () => {
      oscillator.disconnect();
      envelope.disconnect();
    };
    oscillator.start(when);
    oscillator.stop(end);
  }
  return master;
}
