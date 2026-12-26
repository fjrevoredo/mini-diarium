// Places recorded key presses at the times of the edit. See README.md for the recordings.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const RATE = 44100;

/** Reads a 16-bit mono WAV file as numbers from -1 to 1. */
function readWav(path) {
  const file = readFileSync(path);
  let format = '';
  for (let at = 12; at + 8 <= file.length; ) {
    const name = file.toString('latin1', at, at + 4);
    const size = file.readUInt32LE(at + 4);
    const body = at + 8;
    if (name === 'fmt ') format = [file.readUInt16LE(body), file.readUInt16LE(body + 2), file.readUInt32LE(body + 4), file.readUInt16LE(body + 14)].join();
    if (name === 'data') {
      if (format !== `1,1,${RATE},16`) throw new Error(`${path}: expected 16-bit mono at ${RATE} Hz`);
      return Float32Array.from({ length: size / 2 }, (_, i) => file.readInt16LE(body + i * 2) / 32768);
    }
    at = body + size + (size % 2);
  }
  throw new Error(`${path}: no sound data`);
}

const energy = (sound) => Math.sqrt(sound.reduce((sum, v) => sum + v * v, 0) / sound.length);

/** Writes a 16-bit mono WAV file. `keys` holds [time in seconds, is a large key]. */
export function writeKeySounds(path, folder, duration, keys) {
  const sounds = readdirSync(folder)
    .filter((name) => name.endsWith('.wav'))
    .sort()
    .map((name) => readWav(resolve(folder, name)))
    .sort((a, b) => energy(a) - energy(b));
  if (sounds.length < 12) throw new Error(`${folder}: the key recordings are missing`);
  // Enter uses one of the strongest recordings. The other keys use the middle ones, so no key jumps out.
  const large = sounds.at(-2);
  const small = sounds.slice(4, -4);
  const level = energy(small[small.length >> 1]);
  const mix = new Float32Array(Math.round(duration * RATE));
  keys.forEach(([at, isLarge], n) => {
    // A step that shares no factor with most lengths, so the same recording does not come twice in a row.
    const sound = isLarge ? large : small[(n * 7) % small.length];
    // Moves each key half of the way to the common level: natural, but even.
    const gain = Math.sqrt(level / energy(sound)) * (isLarge ? 1.2 : 1);
    const start = Math.round(at * RATE);
    for (let i = 0; i < sound.length && start + i < mix.length; i++) mix[start + i] += sound[i] * gain * Math.min(1, (sound.length - i) / 900);
  });
  const peak = mix.reduce((m, v) => Math.max(m, Math.abs(v)), 0);
  const wav = Buffer.alloc(44 + mix.length * 2);
  wav.write('RIFF', 0);
  wav.writeUInt32LE(36 + mix.length * 2, 4);
  wav.write('WAVEfmt ', 8);
  wav.writeUInt32LE(16, 16);
  wav.writeUInt16LE(1, 20);
  wav.writeUInt16LE(1, 22);
  wav.writeUInt32LE(RATE, 24);
  wav.writeUInt32LE(RATE * 2, 28);
  wav.writeUInt16LE(2, 32);
  wav.writeUInt16LE(16, 34);
  wav.write('data', 36);
  wav.writeUInt32LE(mix.length * 2, 40);
  mix.forEach((v, i) => wav.writeInt16LE(Math.round((v / peak) * 0.5 * 32767), 44 + i * 2));
  writeFileSync(path, wav);
}
