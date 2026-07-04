// Pochita settings webapp — vanilla JS, no build step.
// Talks to the local server embedded in the Pochita app (same origin).

const SIZE = 64; // sprite frame size in px, must match ui/renderer.js
const SOUNDS = [
  { name: 'bark', label: 'Attention bark' },
  { name: 'yip', label: 'Done yip' },
];

let currentConfig = null;
let runningApps = [];

// ── tiny helpers ────────────────────────────────────────────────

function toast(msg, isError = false) {
  const el = document.getElementById('toast');
  el.textContent = msg;
  el.classList.toggle('error', isError);
  el.classList.remove('hidden');
  clearTimeout(toast._t);
  toast._t = setTimeout(() => el.classList.add('hidden'), 2600);
}

async function getJSON(url) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(await res.text());
  return res.json();
}

async function postJSON(url, body) {
  const res = await fetch(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!res.ok) throw new Error(await res.text());
  return res.json().catch(() => ({}));
}

function setActiveButton(groupEl, value) {
  groupEl.querySelectorAll('button').forEach((b) => b.classList.toggle('active', b.dataset.value === value));
}

// ── tabs ────────────────────────────────────────────────────────

document.querySelectorAll('#tabs button').forEach((btn) => {
  btn.addEventListener('click', () => {
    document.querySelectorAll('#tabs button').forEach((b) => b.classList.remove('active'));
    document.querySelectorAll('.tab').forEach((t) => t.classList.remove('active'));
    btn.classList.add('active');
    document.getElementById('tab-' + btn.dataset.tab).classList.add('active');
  });
});

// ── General + Visibility ─────────────────────────────────────────

async function loadConfig() {
  currentConfig = await getJSON('/api/config');
  setActiveButton(document.getElementById('size-group'), String(currentConfig.size));
  setActiveButton(document.getElementById('sound-mode-group'), currentConfig.sounds);
  setActiveButton(document.getElementById('visibility-mode-group'), currentConfig.visibility_mode);
  document.getElementById('autostart-checkbox').checked = !!currentConfig.autostart;
  document.getElementById('allowlist-section').classList.toggle('hidden', currentConfig.visibility_mode !== 'allowlist');
  renderAllowedList();
  renderAppPositions();
}

async function saveConfig(patch) {
  currentConfig = { ...currentConfig, ...patch };
  try {
    await postJSON('/api/config', patch);
    toast('Saved');
  } catch (e) {
    toast('Failed to save: ' + e.message, true);
  }
}

document.getElementById('size-group').addEventListener('click', (e) => {
  if (e.target.tagName !== 'BUTTON') return;
  setActiveButton(e.currentTarget, e.target.dataset.value);
  saveConfig({ size: Number(e.target.dataset.value) });
});

document.getElementById('sound-mode-group').addEventListener('click', (e) => {
  if (e.target.tagName !== 'BUTTON') return;
  setActiveButton(e.currentTarget, e.target.dataset.value);
  saveConfig({ sounds: e.target.dataset.value });
});

document.getElementById('autostart-checkbox').addEventListener('change', (e) => {
  saveConfig({ autostart: e.target.checked });
});

document.getElementById('visibility-mode-group').addEventListener('click', (e) => {
  if (e.target.tagName !== 'BUTTON') return;
  const mode = e.target.dataset.value;
  setActiveButton(e.currentTarget, mode);
  document.getElementById('allowlist-section').classList.toggle('hidden', mode !== 'allowlist');
  saveConfig({ visibility_mode: mode });
  if (mode === 'allowlist') loadApps();
});

function renderAllowedList() {
  const ul = document.getElementById('allowed-list');
  ul.innerHTML = '';
  (currentConfig.allowed_apps || []).forEach((id) => {
    const known = runningApps.find((a) => a.bundle_id === id);
    const li = document.createElement('li');
    li.innerHTML = `<span>${known ? known.name : id} <span class="bundle-id">${id}</span></span>`;
    const btn = document.createElement('button');
    btn.textContent = 'Remove';
    btn.onclick = () => {
      const next = currentConfig.allowed_apps.filter((x) => x !== id);
      saveConfig({ allowed_apps: next }).then(renderAllowedList).then(renderAppList);
    };
    li.appendChild(btn);
    ul.appendChild(li);
  });
}

function renderAppList() {
  const ul = document.getElementById('app-list');
  ul.innerHTML = '';
  runningApps.forEach((app) => {
    if ((currentConfig.allowed_apps || []).includes(app.bundle_id)) return;
    const li = document.createElement('li');
    li.innerHTML = `<span>${app.name} <span class="bundle-id">${app.bundle_id}</span></span>`;
    const btn = document.createElement('button');
    btn.textContent = 'Allow';
    btn.onclick = () => {
      const next = [...(currentConfig.allowed_apps || []), app.bundle_id];
      saveConfig({ allowed_apps: next }).then(renderAllowedList).then(renderAppList);
    };
    li.appendChild(btn);
    ul.appendChild(li);
  });
}

function renderAppPositions() {
  const ul = document.getElementById('app-positions-list');
  ul.innerHTML = '';
  (currentConfig.app_positions || []).forEach((p) => {
    const li = document.createElement('li');
    li.innerHTML = `<span>${p.name} <span class="bundle-id">${p.bundle_id}</span> — (${p.x}, ${p.y})</span>`;
    const btn = document.createElement('button');
    btn.textContent = 'Forget';
    btn.onclick = async () => {
      try {
        await fetch(`/api/app-positions/${encodeURIComponent(p.bundle_id)}/reset`, { method: 'POST' });
        currentConfig.app_positions = currentConfig.app_positions.filter((x) => x.bundle_id !== p.bundle_id);
        renderAppPositions();
        toast('Forgot position');
      } catch (e) {
        toast('Failed to forget: ' + e.message, true);
      }
    };
    li.appendChild(btn);
    ul.appendChild(li);
  });
}

async function loadApps() {
  try {
    runningApps = await getJSON('/api/apps');
    renderAppList();
    renderAllowedList();
  } catch (e) {
    toast('Could not list running apps: ' + e.message, true);
  }
}

document.getElementById('add-bundle-id').addEventListener('click', () => {
  const input = document.getElementById('manual-bundle-id');
  const id = input.value.trim();
  if (!id) return;
  const next = [...new Set([...(currentConfig.allowed_apps || []), id])];
  saveConfig({ allowed_apps: next }).then(renderAllowedList).then(renderAppList);
  input.value = '';
});

// ── animated preview (shared by sprites + pending-upload preview) ──

function animatePreview(canvas, img, frames, fps, loop) {
  const ctx = canvas.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  let start = performance.now();
  let stopped = false;
  canvas._stop && canvas._stop(); // cancel any previous loop on this canvas
  canvas._stop = () => { stopped = true; };

  function draw(now) {
    if (stopped) return;
    const elapsed = (now - start) / 1000;
    let f = Math.floor(elapsed * fps);
    f = loop ? f % frames : Math.min(f, frames - 1);
    ctx.clearRect(0, 0, SIZE, SIZE);
    ctx.drawImage(img, f * SIZE, 0, SIZE, SIZE, 0, 0, SIZE, SIZE);
    requestAnimationFrame(draw);
  }
  requestAnimationFrame(draw);
}

function loadImage(src) {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = reject;
    img.src = src;
  });
}

// ── Sprites tab ───────────────────────────────────────────────────

async function loadSpriteCards() {
  const manifest = await getJSON('/sprites/manifest.json?t=' + Date.now());
  const container = document.getElementById('sprite-cards');
  container.innerHTML = '';

  for (const [state, meta] of Object.entries(manifest)) {
    const card = document.createElement('div');
    card.className = 'card';
    card.innerHTML = `
      <h4>${state}</h4>
      <div class="preview-row">
        <div>
          <canvas width="${SIZE}" height="${SIZE}" class="current-preview"></canvas>
          <div class="preview-label">current</div>
        </div>
        <div class="pending-wrap hidden">
          <canvas width="${SIZE}" height="${SIZE}" class="pending-preview"></canvas>
          <div class="preview-label">pending upload</div>
        </div>
      </div>
      <input type="file" accept="image/png" class="file-input" />
      <div class="fields">
        <label>Frames <input type="number" class="frames" min="1" value="${meta.frames}" /></label>
        <label>FPS <input type="number" class="fps" min="1" value="${meta.fps}" /></label>
        <label>Loop <input type="checkbox" class="loop" ${meta.loop ? 'checked' : ''} /></label>
      </div>
      <div class="actions">
        <button class="save" disabled>Save</button>
        <button class="reset">Reset to default</button>
      </div>
      <div class="error"></div>
    `;
    container.appendChild(card);

    const currentCanvas = card.querySelector('.current-preview');
    const img = await loadImage(`/sprites/${meta.file}?t=${Date.now()}`);
    animatePreview(currentCanvas, img, meta.frames, meta.fps, meta.loop);

    let pendingFile = null;
    const fileInput = card.querySelector('.file-input');
    const saveBtn = card.querySelector('.save');
    const errorEl = card.querySelector('.error');
    const pendingWrap = card.querySelector('.pending-wrap');
    const pendingCanvas = card.querySelector('.pending-preview');
    const framesInput = card.querySelector('.frames');
    const fpsInput = card.querySelector('.fps');
    const loopInput = card.querySelector('.loop');

    async function refreshPendingPreview() {
      errorEl.textContent = '';
      if (!pendingFile) { pendingWrap.classList.add('hidden'); saveBtn.disabled = true; return; }
      const frames = Number(framesInput.value);
      const url = URL.createObjectURL(pendingFile);
      try {
        const pendingImg = await loadImage(url);
        if (pendingImg.naturalHeight !== SIZE || pendingImg.naturalWidth !== frames * SIZE) {
          errorEl.textContent = `Expected ${frames * SIZE}×${SIZE}px (frames×${SIZE}), got ${pendingImg.naturalWidth}×${pendingImg.naturalHeight}px.`;
          saveBtn.disabled = true;
          pendingWrap.classList.add('hidden');
          return;
        }
        pendingWrap.classList.remove('hidden');
        animatePreview(pendingCanvas, pendingImg, frames, Number(fpsInput.value), loopInput.checked);
        saveBtn.disabled = false;
      } catch {
        errorEl.textContent = 'Could not read that image.';
        saveBtn.disabled = true;
      }
    }

    fileInput.addEventListener('change', () => {
      pendingFile = fileInput.files[0] || null;
      refreshPendingPreview();
    });
    [framesInput, fpsInput, loopInput].forEach((el) => el.addEventListener('input', refreshPendingPreview));

    saveBtn.addEventListener('click', async () => {
      if (!pendingFile) return;
      const params = new URLSearchParams({
        frames: framesInput.value,
        fps: fpsInput.value,
        loop: loopInput.checked,
      });
      try {
        const res = await fetch(`/api/sprites/${state}?${params}`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/octet-stream' },
          body: pendingFile,
        });
        if (!res.ok) throw new Error(await res.text());
        toast(`${state} sprite saved`);
        pendingFile = null;
        fileInput.value = '';
        pendingWrap.classList.add('hidden');
        saveBtn.disabled = true;
        const fresh = await loadImage(`/sprites/${state}.png?t=${Date.now()}`);
        animatePreview(currentCanvas, fresh, Number(framesInput.value), Number(fpsInput.value), loopInput.checked);
      } catch (e) {
        errorEl.textContent = 'Save failed: ' + e.message;
      }
    });

    card.querySelector('.reset').addEventListener('click', async () => {
      try {
        await fetch(`/api/sprites/${state}/reset`, { method: 'POST' });
        toast(`${state} reset to default`);
        loadSpriteCards();
      } catch (e) {
        toast('Reset failed: ' + e.message, true);
      }
    });
  }
}

// ── Sounds tab ────────────────────────────────────────────────────

function loadSoundCards() {
  const container = document.getElementById('sound-cards');
  container.innerHTML = '';
  SOUNDS.forEach(({ name, label }) => {
    const card = document.createElement('div');
    card.className = 'card';
    card.innerHTML = `
      <h4>${label}</h4>
      <audio controls src="/sounds/${name}.wav?t=${Date.now()}"></audio>
      <input type="file" accept="audio/wav" class="file-input" />
      <div class="actions">
        <button class="save" disabled>Save</button>
        <button class="reset">Reset to default</button>
      </div>
      <div class="error"></div>
    `;
    container.appendChild(card);

    let pendingFile = null;
    const fileInput = card.querySelector('.file-input');
    const saveBtn = card.querySelector('.save');
    const audioEl = card.querySelector('audio');
    const errorEl = card.querySelector('.error');

    fileInput.addEventListener('change', () => {
      pendingFile = fileInput.files[0] || null;
      saveBtn.disabled = !pendingFile;
    });

    saveBtn.addEventListener('click', async () => {
      if (!pendingFile) return;
      try {
        const res = await fetch(`/api/sounds/${name}`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/octet-stream' },
          body: pendingFile,
        });
        if (!res.ok) throw new Error(await res.text());
        toast(`${label} saved`);
        audioEl.src = `/sounds/${name}.wav?t=${Date.now()}`;
        pendingFile = null;
        fileInput.value = '';
        saveBtn.disabled = true;
      } catch (e) {
        errorEl.textContent = 'Save failed: ' + e.message;
      }
    });

    card.querySelector('.reset').addEventListener('click', async () => {
      try {
        await fetch(`/api/sounds/${name}/reset`, { method: 'POST' });
        audioEl.src = `/sounds/${name}.wav?t=${Date.now()}`;
        toast(`${label} reset to default`);
      } catch (e) {
        toast('Reset failed: ' + e.message, true);
      }
    });
  });
}

// ── boot ──────────────────────────────────────────────────────────

loadConfig().then(() => {
  if (currentConfig.visibility_mode === 'allowlist') loadApps();
});
loadSpriteCards();
loadSoundCards();
