#!/usr/bin/env node
// Generates tiny 8-bit-style sounds into ui/sounds/ as 16-bit mono WAVs.
//   bark.wav — attention alert (two descending square-wave chirps)
//   yip.wav  — done/happy (one rising chirp)

const fs = require('fs');
const path = require('path');

const RATE = 22050;
const OUT = path.join(__dirname, '..', 'ui', 'sounds');

function wav(samples) {
  const data = Buffer.alloc(samples.length * 2);
  samples.forEach((s, i) => data.writeInt16LE(Math.max(-1, Math.min(1, s)) * 0x7fff, i * 2));
  const h = Buffer.alloc(44);
  h.write('RIFF', 0); h.writeUInt32LE(36 + data.length, 4); h.write('WAVE', 8);
  h.write('fmt ', 12); h.writeUInt32LE(16, 16); h.writeUInt16LE(1, 20); h.writeUInt16LE(1, 22);
  h.writeUInt32LE(RATE, 24); h.writeUInt32LE(RATE * 2, 28); h.writeUInt16LE(2, 32); h.writeUInt16LE(16, 34);
  h.write('data', 36); h.writeUInt32LE(data.length, 40);
  return Buffer.concat([h, data]);
}

// square-wave chirp from f0 to f1 over `ms`, with decay envelope
function chirp(f0, f1, ms, vol = 0.25) {
  const n = Math.floor((RATE * ms) / 1000);
  const out = new Array(n);
  let phase = 0;
  for (let i = 0; i < n; i++) {
    const t = i / n;
    const f = f0 + (f1 - f0) * t;
    phase += f / RATE;
    const env = 1 - t;
    out[i] = (Math.sin(2 * Math.PI * phase) > 0 ? 1 : -1) * vol * env;
  }
  return out;
}

const silence = (ms) => new Array(Math.floor((RATE * ms) / 1000)).fill(0);

fs.mkdirSync(OUT, { recursive: true });
fs.writeFileSync(path.join(OUT, 'bark.wav'), wav([...chirp(420, 200, 90), ...silence(50), ...chirp(380, 180, 90)]));
fs.writeFileSync(path.join(OUT, 'yip.wav'), wav(chirp(300, 650, 130)));
console.log('✓ sounds → ui/sounds/');
