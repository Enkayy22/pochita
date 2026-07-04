#!/usr/bin/env node
// pochita CLI — bridges Claude Code hooks to the Pochita app.
//
//   pochita emit <event>     forward a hook event to the app (silent no-op if app not running)
//   pochita install-hooks    merge Pochita hooks into ~/.claude/settings.json
//   pochita uninstall-hooks  remove Pochita hooks from ~/.claude/settings.json
//
// Events: prompt | tool | tool-done | attention | stop | compact | session-start | session-end

const fs = require('fs');
const net = require('net');
const os = require('os');
const path = require('path');

const SOCKET = path.join(os.homedir(), '.pochita', 'pochita.sock');
const SETTINGS = path.join(os.homedir(), '.claude', 'settings.json');
const SELF = fs.realpathSync(__filename);

// ── emit ──────────────────────────────────────────────────────

function drainStdin(cb) {
  if (process.stdin.isTTY) return cb('');
  let data = '';
  const done = () => cb(data);
  process.stdin.setEncoding('utf8');
  process.stdin.on('data', (c) => { data += c; });
  process.stdin.on('end', done);
  process.stdin.on('error', done);
  setTimeout(done, 300).unref();
}

function looksLikeError(toolResponse) {
  if (!toolResponse || typeof toolResponse !== 'object') return false;
  return toolResponse.success === false || toolResponse.is_error === true;
}

function emit(event) {
  // Never block or fail: Claude Code is waiting on this process.
  setTimeout(() => process.exit(0), 500).unref();

  drainStdin((stdinData) => {
    let hook = {};
    try { hook = JSON.parse(stdinData); } catch (_) {}

    const payload = JSON.stringify({
      event,
      session_id: hook.session_id || 'default',
      tool: hook.tool_name,
      error: event === 'tool-done' && looksLikeError(hook.tool_response),
    });

    const sock = net.createConnection(SOCKET);
    sock.on('error', () => process.exit(0)); // app not running
    sock.on('connect', () => {
      sock.end(payload + '\n', () => process.exit(0));
    });
  });
}

// ── install / uninstall hooks ─────────────────────────────────

const HOOK_EVENTS = {
  UserPromptSubmit: 'prompt',
  PreToolUse: 'tool',
  PostToolUse: 'tool-done',
  Notification: 'attention',
  Stop: 'stop',
  PreCompact: 'compact',
  SessionStart: 'session-start',
  SessionEnd: 'session-end',
};

function isPochitaCommand(cmd) {
  return typeof cmd === 'string' && cmd.includes('pochita') && cmd.includes(' emit ');
}

function readSettings() {
  try { return JSON.parse(fs.readFileSync(SETTINGS, 'utf8')); } catch (_) { return {}; }
}

function writeSettings(settings) {
  fs.mkdirSync(path.dirname(SETTINGS), { recursive: true });
  fs.writeFileSync(SETTINGS, JSON.stringify(settings, null, 2) + '\n');
}

function installHooks() {
  const settings = readSettings();
  if (!settings.hooks) settings.hooks = {};

  for (const [hookName, event] of Object.entries(HOOK_EVENTS)) {
    const command = `"${SELF}" emit ${event}`;
    if (!settings.hooks[hookName]) settings.hooks[hookName] = [];
    const exists = settings.hooks[hookName].some(
      (entry) => entry.hooks && entry.hooks.some((h) => isPochitaCommand(h.command))
    );
    if (!exists) {
      settings.hooks[hookName].push({ hooks: [{ type: 'command', command }] });
    }
  }

  writeSettings(settings);
  console.log('✓ Pochita hooks installed into ' + SETTINGS);
}

function uninstallHooks() {
  const settings = readSettings();
  if (!settings.hooks) return console.log('No hooks to remove.');

  for (const hookName of Object.keys(settings.hooks)) {
    settings.hooks[hookName] = settings.hooks[hookName].filter(
      (entry) => !(entry.hooks && entry.hooks.every((h) => isPochitaCommand(h.command)))
    );
    if (settings.hooks[hookName].length === 0) delete settings.hooks[hookName];
  }
  if (Object.keys(settings.hooks).length === 0) delete settings.hooks;

  writeSettings(settings);
  console.log('✓ Pochita hooks removed from ' + SETTINGS);
}

// ── main ──────────────────────────────────────────────────────

const [, , cmd, arg] = process.argv;
if (cmd === 'emit' && arg) emit(arg);
else if (cmd === 'install-hooks') installHooks();
else if (cmd === 'uninstall-hooks') uninstallHooks();
else {
  console.log('usage: pochita emit <event> | install-hooks | uninstall-hooks');
  process.exit(cmd ? 1 : 0);
}
