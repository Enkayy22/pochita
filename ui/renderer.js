// Pochita sprite renderer — steps through sprite-sheet frames per manifest.json.
// The Rust side pushes state changes via the "pochita://state" event.
//
// Sprites/sounds are fetched from the local settings server (src-tauri/src/server.rs)
// rather than this window's own embedded assets, so edits made in the settings
// webapp (http://127.0.0.1:47820) take effect immediately — no rebuild/restart.
const SERVER = 'http://127.0.0.1:47820';

const canvas = document.getElementById('pet');
const ctx = canvas.getContext('2d');
ctx.imageSmoothingEnabled = false;

const SIZE = 64;

let manifest = {};
let sheets = {}; // state -> Image
let current = { state: 'idle', startedAt: 0 };
let soundMode = 'attention'; // "off" | "attention" | "all"

let sounds = {};

function loadSounds() {
  sounds = {
    attention: new Audio(`${SERVER}/sounds/bark.wav?t=${Date.now()}`),
    done: new Audio(`${SERVER}/sounds/yip.wav?t=${Date.now()}`),
  };
}
loadSounds();

function playSoundFor(state) {
  if (soundMode === 'off') return;
  if (state === 'attention' || (soundMode === 'all' && state === 'done')) {
    const a = sounds[state];
    a.currentTime = 0;
    a.play().catch(() => {}); // autoplay may be blocked; pet stays silent
  }
}

async function loadSprites() {
  const freshManifest = await (await fetch(`${SERVER}/sprites/manifest.json?t=${Date.now()}`)).json();
  const freshSheets = {};
  await Promise.all(
    Object.entries(freshManifest).map(([state, meta]) => new Promise((resolve) => {
      const img = new Image();
      img.onload = () => { freshSheets[state] = img; resolve(); };
      img.onerror = () => resolve(); // missing sheet: state just won't render
      img.src = `${SERVER}/sprites/${meta.file}?t=${Date.now()}`;
    }))
  );
  manifest = freshManifest;
  sheets = freshSheets;
}

function setState(state) {
  if (!manifest[state] || current.state === state) return;
  current = { state, startedAt: performance.now() };
  playSoundFor(state);
}

function draw(now) {
  const meta = manifest[current.state];
  const img = sheets[current.state];
  ctx.clearRect(0, 0, SIZE, SIZE);
  if (meta && img) {
    const elapsed = (now - current.startedAt) / 1000;
    let frame = Math.floor(elapsed * meta.fps);
    frame = meta.loop ? frame % meta.frames : Math.min(frame, meta.frames - 1);
    ctx.drawImage(img, frame * SIZE, 0, SIZE, SIZE, 0, 0, SIZE, SIZE);
  }
  requestAnimationFrame(draw);
}

loadSprites().then(() => {
  current.startedAt = performance.now();
  requestAnimationFrame(draw);

  if (window.__TAURI__) {
    window.__TAURI__.event.listen('pochita://state', (e) => setState(e.payload.state));
    window.__TAURI__.event.listen('pochita://config', (e) => { soundMode = e.payload.sounds; });
    window.__TAURI__.event.listen('pochita://sprites-reload', () => loadSprites());
    window.__TAURI__.event.listen('pochita://sounds-reload', () => loadSounds());
  }

  // Debug: press space (window focused) to cycle through all states.
  const states = () => Object.keys(manifest);
  document.addEventListener('keydown', (e) => {
    if (e.code !== 'Space') return;
    const all = states();
    const next = all[(all.indexOf(current.state) + 1) % all.length];
    setState(next);
  });
});
