#!/usr/bin/env node
// Generates Pochita sprite sheets (authored at 32x32, upscaled 2x → 64x64 frames,
// horizontal strips) into ui/sprites/, plus src-tauri/icons/icon-source.png.
// Zero dependencies: PNG encoding done by hand (RGBA, filter 0, zlib via node:zlib).

const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

const ART = 32;          // authoring canvas
const SCALE = 2;         // output = 64x64
const SIZE = ART * SCALE;
const OUT = path.join(__dirname, '..', 'ui', 'sprites');

// ── PNG encoding ──────────────────────────────────────────────

const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(buf) {
  let c = 0xffffffff;
  for (const b of buf) c = CRC_TABLE[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([len, body, crc]);
}

function encodePNG(width, height, rgba) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 6; // RGBA
  const raw = Buffer.alloc(height * (1 + width * 4));
  for (let y = 0; y < height; y++) {
    rgba.copy(raw, y * (1 + width * 4) + 1, y * width * 4, (y + 1) * width * 4);
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    pngChunk('IHDR', ihdr),
    pngChunk('IDAT', zlib.deflateSync(raw, { level: 9 })),
    pngChunk('IEND', Buffer.alloc(0)),
  ]);
}

// ── Palette + grid ────────────────────────────────────────────

const PALETTE = {
  O: [235, 106, 45, 255],   // body orange
  P: [250, 152, 92, 255],   // highlight / inner ear
  D: [124, 44, 14, 255],    // dark outline
  Y: [248, 210, 152, 255],  // belly cream
  K: [26, 18, 12, 255],     // black
  W: [255, 255, 255, 255],  // white
  G: [172, 176, 182, 255],  // blade mid
  S: [98, 102, 110, 255],   // blade dark / teeth
  T: [228, 231, 236, 255],  // blade light
  R: [216, 44, 44, 255],    // alert red
  B: [116, 78, 42, 255],    // dirt
  Z: [132, 182, 236, 255],  // sleep z
  C: [88, 64, 46, 255],     // pull-cord
};

class Grid {
  constructor() { this.px = Buffer.alloc(ART * ART * 4); }
  set(x, y, c) {
    if (x < 0 || y < 0 || x >= ART || y >= ART) return;
    const col = PALETTE[c];
    col && Buffer.from(col).copy(this.px, (y * ART + x) * 4);
  }
  stamp(x, y, rows) {
    rows.forEach((row, j) => {
      for (let i = 0; i < row.length; i++) {
        const ch = row[i];
        if (ch !== '.' && ch !== ' ') this.set(x + i, y + j, ch);
      }
    });
  }
  // nearest-neighbor upscale to SIZE
  scaled() {
    const out = Buffer.alloc(SIZE * SIZE * 4);
    for (let y = 0; y < SIZE; y++) {
      for (let x = 0; x < SIZE; x++) {
        const src = (((y / SCALE) | 0) * ART + ((x / SCALE) | 0)) * 4;
        this.px.copy(out, (y * SIZE + x) * 4, src, src + 4);
      }
    }
    return out;
  }
}

// ── Pochita parts (facing right, true anatomy: one plump body, face on the
//    body, blade angling up from the front, grab-handle arcing over the back,
//    pull-cord tail at the rear) ──────────────────────────────

// Plump egg-shaped body with darker shading on the rear/belly.
const BODY = [
  '.......ddddddddd......',
  '.....ddOOOOOOOOOdd....',
  '....dOOOOOOOOOOOOOd...',
  '...dOOOOOOOOOOOOOOOd..',
  '..dOOOOOOOOOOOOOOOOOd.',
  '.dOOOOOOOOOOOOOOOOOOd.',
  '.dOOOOOOOOOOOOOOOOOOOd',
  'dOOOOOOOOOOOOOOOOOOOOd',
  'dOOOOOOOOOOOOOOOOOOOOd',
  'dODOOOOOOOOOOOOOOOOOOd',
  'dDDOOOOOOOOOOOOOOOOOOd',
  'dDDDOOOOOOOOOOOOOOOOd.',
  '.dDDDOOOOOOOOOOOOOOd..',
  '..ddDDDOOOOOOOOOOdd...',
  '....ddddddddddddd.....',
];

// One big round eye (side profile): white sclera ring, big black pupil, glint.
const EYES = {
  normal: [
    '..WWW..',
    '.WKKKW.',
    'WKKKWKW',
    'WKKKKKW',
    'WKKKKKW',
    '.WKKKW.',
    '..WWW..',
  ],
  happy: [
    '.......',
    '.......',
    '.KKKKK.',
    'K.....K',
    '.......',
    '.......',
    '.......',
  ],
  closed: [
    '.......',
    '.......',
    '.......',
    'KKKKKK.',
    '.......',
    '.......',
    '.......',
  ],
  x: [
    '.......',
    'K....K.',
    '.K..K..',
    '..KK...',
    '.K..K..',
    'K....K.',
    '.......',
  ],
};

// Chainsaw blade angling up-forward out of the face.
const BLADE = [
  '..........SS..',
  '.........STTS.',
  '........STTGS.',
  '.......STTGS..',
  '......STTGS...',
  '.....STTGS....',
  '....STTGS.....',
  '...STTGS......',
  '..STTGS.......',
  '.STTGS........',
  '.STGS.........',
  '.SGS..........',
  '.SS...........',
];

// Black grab-handle arcing over the back (kettle-handle shape).
const HANDLE = [
  '....KKKKKK....',
  '..KKKKKKKKKK..',
  '.KKK......KKK.',
  '.KK........KK.',
  '.KK........KK.',
  '.KK........KK.',
  '.KK........KK.',
  '.KK........KK.',
  '.KK........KK.',
];

// Pull-cord tail: triangular grip ring + cord angling up off the rear.
const TAIL = [
  'KKKK....',
  'K..K....',
  'KKKKK...',
  '....K...',
  '....K...',
  '.....K..',
  '......K.',
  '......KK',
];

// Darker muzzle patch where the blade meets the face.
const MUZZLE = [
  '.DDD',
  'DPPD',
  'DPP.',
];

const LEG = [
  'dOOd',
  'dOOd',
  'dOOd',
  'dddd',
];

// ── Compose one frame ─────────────────────────────────────────

function drawPochita(g, o = {}) {
  const dy = o.bodyDy || 0;
  const dx = o.dx || 0;
  const legUp = o.legPhase || 0;

  if (o.lying) {
    // sleeping: body sits low on the ground, no visible legs
    g.stamp(1 + dx, 8 + dy, TAIL);
    g.stamp(5 + dx, 15 + dy, BODY);
    g.stamp(8 + dx, 9 + dy, HANDLE);
    g.stamp(19 + dx, 6 + dy, BLADE);
    g.stamp(19 + dx, 19 + dy, MUZZLE);
    g.stamp(13 + dx, 17 + dy, EYES[o.eyes || 'closed']);
    return;
  }

  // back-to-front: tail, back legs, body, front legs, handle, blade, face
  g.stamp(1 + dx, 4 + dy + (o.tailDy || 0), TAIL);
  g.stamp(7 + dx, 25 + dy + (legUp === 1 ? -1 : 0), LEG);
  g.stamp(17 + dx, 25 + dy + (legUp === 1 ? -1 : 0), LEG);
  g.stamp(5 + dx, 11 + dy, BODY);
  g.stamp(12 + dx, 25 + dy + (legUp === 2 ? -1 : 0), LEG);
  g.stamp(22 + dx, 25 + dy + (legUp === 2 ? -1 : 0), LEG);
  g.stamp(8 + dx, 5 + dy, HANDLE);
  g.stamp(20 + dx + (o.sawShake || 0), 2 + dy, BLADE);
  g.stamp(20 + dx, 15 + dy, MUZZLE);
  g.stamp(14 + dx, 13 + dy, EYES[o.eyes || 'normal']);
}

function frame(opts, extra) {
  const g = new Grid();
  drawPochita(g, opts);
  if (extra) extra(g);
  return g.scaled();
}

// ── Effects ───────────────────────────────────────────────────

const bang = (g) => { g.stamp(1, 1, ['RR', 'RR', 'RR', '..', 'RR']); };
const dirt = (n) => (g) => { for (let i = 0; i < n; i++) g.stamp(26 + ((i * 2) % 5), 27 - i * 3, ['B']); };
const spark = (n) => (g) => { for (let i = 0; i < n; i++) g.stamp(28 + ((i * 2) % 4), 2 + i * 3, ['R']); };
const zzz = (n) => (g) => { for (let i = 0; i < n; i++) g.stamp(25 + i * 3, 13 - i * 5, ['ZZ', '.Z', 'ZZ']); };
const crumbs = (g) => { g.stamp(28, 20, ['B']); g.stamp(30, 24, ['B']); };
const heart = (g) => { g.stamp(1, 2, ['R.R', 'RRR', '.R.']); };
const hearts2 = (g) => { g.stamp(0, 1, ['R.R', 'RRR', '.R.']); g.stamp(6, 4, ['R.R', 'RRR', '.R.']); };
const sparkles = (n) => (g) => { for (let i = 0; i < n; i++) g.stamp(3 + ((i * 6) % 26), 1 + ((i * 4) % 6), ['.K.', 'KKK', '.K.']); };
const sweat = (g) => { g.stamp(9, 10, ['G']); };

// ── States ────────────────────────────────────────────────────

const STATES = {
  idle: {
    fps: 3, loop: true,
    frames: [frame({}), frame({ bodyDy: 1 }), frame({}), frame({ eyes: 'closed' })],
  },
  working: {
    fps: 10, loop: true,
    frames: [
      frame({ legPhase: 1 }), frame({ legPhase: 0, bodyDy: -1 }),
      frame({ legPhase: 2 }), frame({ legPhase: 0, bodyDy: -1 }),
    ],
  },
  done: {
    fps: 8, loop: true,
    frames: [
      frame({ eyes: 'happy', tailDy: -2, bodyDy: -2 }, heart), frame({ eyes: 'happy', tailDy: 1 }),
      frame({ eyes: 'happy', tailDy: -2, bodyDy: -3 }, heart), frame({ eyes: 'happy', tailDy: 1 }),
    ],
  },
  dig: {
    fps: 8, loop: true,
    frames: [
      frame({ headDy: 4, legPhase: 1 }, dirt(1)), frame({ headDy: 6, legPhase: 2 }, dirt(2)),
      frame({ headDy: 4, legPhase: 1 }, dirt(3)), frame({ headDy: 6, legPhase: 2 }, dirt(2)),
    ],
  },
  sniff: {
    fps: 6, loop: true,
    frames: [
      frame({ headDy: 5 }), frame({ headDy: 6, dx: 1 }),
      frame({ headDy: 5, dx: 2 }), frame({ headDy: 6, dx: 1 }),
    ],
  },
  rev: {
    fps: 12, loop: true,
    frames: [
      frame({ sawShake: -1 }, spark(1)), frame({ sawShake: 1 }, spark(2)),
      frame({ sawShake: -1 }, spark(3)), frame({ sawShake: 1 }, spark(2)),
    ],
  },
  tilt: {
    fps: 4, loop: true,
    frames: [
      frame({ dx: -1 }), frame({}), frame({ dx: 1 }), frame({}),
    ],
  },
  attention: {
    fps: 8, loop: true,
    frames: [
      frame({ bodyDy: -3 }, bang), frame({}),
      frame({ bodyDy: -3 }, bang), frame({}, bang),
    ],
  },
  dizzy: {
    fps: 6, loop: true,
    frames: [
      frame({ eyes: 'x', dx: -1 }, sweat), frame({ eyes: 'x' }),
      frame({ eyes: 'x', dx: 1 }, sweat), frame({ eyes: 'x' }),
    ],
  },
  eat: {
    fps: 6, loop: true,
    frames: [
      frame({ headDy: 3 }), frame({ headDy: 5, eyes: 'closed' }, crumbs),
      frame({ headDy: 3 }), frame({ headDy: 5, eyes: 'closed' }, crumbs),
    ],
  },
  sleep: {
    fps: 2, loop: true,
    frames: [
      frame({ lying: true }, zzz(1)), frame({ lying: true }, zzz(2)),
      frame({ lying: true }, zzz(3)), frame({ lying: true }, zzz(2)),
    ],
  },
  wake: {
    fps: 6, loop: false,
    frames: [
      frame({ lying: true }), frame({ lying: true, eyes: 'normal' }),
      frame({ bodyDy: -1, eyes: 'happy' }), frame({}),
    ],
  },
  // ── extra personality states (idle fidgets, no dedicated hook) ──
  curious: {
    fps: 4, loop: true,
    frames: [
      frame({ headDy: -1 }), frame({ headDy: -1, dx: 1 }, sweat),
      frame({ headDy: -2, dx: 1 }), frame({ headDy: -1 }),
    ],
  },
  excited: {
    fps: 10, loop: true,
    frames: [
      frame({ bodyDy: -3, eyes: 'happy' }, sparkles(3)), frame({ bodyDy: 0 }),
      frame({ bodyDy: -4, eyes: 'happy' }, sparkles(4)), frame({ bodyDy: 0, eyes: 'happy' }, hearts2),
    ],
  },
  shy: {
    fps: 3, loop: true,
    frames: [
      frame({ bodyDy: 2, eyes: 'closed' }), frame({ bodyDy: 3, eyes: 'closed' }, sweat),
      frame({ bodyDy: 2, eyes: 'closed' }), frame({ bodyDy: 1, eyes: 'normal' }),
    ],
  },
};

// ── Emit sheets + manifest ────────────────────────────────────

fs.mkdirSync(OUT, { recursive: true });

const manifest = {};
for (const [state, def] of Object.entries(STATES)) {
  const n = def.frames.length;
  const sheet = Buffer.alloc(n * SIZE * SIZE * 4);
  def.frames.forEach((px, f) => {
    for (let y = 0; y < SIZE; y++) {
      px.copy(sheet, (y * n * SIZE + f * SIZE) * 4, y * SIZE * 4, (y + 1) * SIZE * 4);
    }
  });
  fs.writeFileSync(path.join(OUT, `${state}.png`), encodePNG(n * SIZE, SIZE, sheet));
  manifest[state] = { file: `${state}.png`, frames: n, fps: def.fps, loop: def.loop };
}
fs.writeFileSync(path.join(OUT, 'manifest.json'), JSON.stringify(manifest, null, 2) + '\n');

// 1024x1024 icon source: idle frame 0 scaled up
const iconDir = path.join(__dirname, '..', 'src-tauri', 'icons');
fs.mkdirSync(iconDir, { recursive: true });
const base = STATES.idle.frames[0]; // already 64x64
const S = 16, W = SIZE * S;
const icon = Buffer.alloc(W * W * 4);
for (let y = 0; y < W; y++) {
  for (let x = 0; x < W; x++) {
    const src = (((y / S) | 0) * SIZE + ((x / S) | 0)) * 4;
    base.copy(icon, (y * W + x) * 4, src, src + 4);
  }
}
fs.writeFileSync(path.join(iconDir, 'icon-source.png'), encodePNG(W, W, icon));

console.log(`✓ ${Object.keys(STATES).length} sprite sheets → ui/sprites/, icon source → src-tauri/icons/`);
