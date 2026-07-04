# Pochita 🐶🪚

A pixel-art chainsaw pup that lives on top of your terminal and reacts to what
Claude Code is doing — runs while Claude works, digs when it edits files, revs
her chainsaw on shell commands, and barks when Claude needs your attention.

She's a tiny transparent always-on-top window (Tauri, ~8MB) you pin over your
terminal's corner. Claude Code hooks feed her events through a unix socket; if
the app isn't running the hooks no-op silently and never slow Claude down.

## Requirements (macOS only)

- Node.js 18+
- Rust (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`)

## Install

```bash
git clone <this repo> && cd pop
./install.sh
```

This builds the app, copies it to `/Applications`, and merges Pochita's hooks
into `~/.claude/settings.json` (non-destructively — your existing hooks are
untouched). Hooks take effect in **new** Claude Code sessions.

## Reactions

| Claude Code activity | Pochita |
|---|---|
| You submit a prompt | runs |
| Edit / Write | digs |
| Read / Grep / Glob | sniffs around |
| Bash | revs her chainsaw |
| WebSearch / WebFetch | head tilt |
| Needs your permission/input | jumps and barks (!) |
| Tool fails | dizzy |
| Context compaction | eats the context |
| Turn finished | happy wag, then back to idle |
| Session ends | sleeps |

With several sessions open at once, one pet shows the highest-priority state
across all of them (attention > error > working > done > idle).

## Controls

- **Move her**: hold **⌥ Option** and drag (clicks pass through to your
  terminal otherwise). Position is remembered.
- **Menu bar icon**: show/hide, size 1×/2×/3×, sounds (off / attention only /
  all), launch at login, **Open Settings…**, quit.

## Settings webapp

The tray's **Open Settings…** opens `http://127.0.0.1:47820` — a local control
panel served by the app itself (nothing to install or run separately). All
changes apply live, no restart:

- **General** — size, sounds, launch at login.
- **Visibility** — by default Pochita shows over everything. Switch to "only
  show over selected apps" to pick from currently-running apps (or add a
  bundle ID by hand for apps that aren't open yet) and she'll hide whenever a
  different app is frontmost.
- **Sprites** — every state has a card: a format guide, the current animation,
  an upload button, and a live preview of your upload before you commit it.
  Wrong dimensions are rejected with a clear error. "Reset to default" restores
  the original art for that one state.
- **Sounds** — same idea for the two sound effects (attention bark, done yip).

Uploads and resets are stored in `~/.pochita/sprites/` and `~/.pochita/sounds/`
(seeded from the built-in defaults on first run) — the app fetches from there
at runtime rather than its own compiled-in assets, which is what makes edits
apply without a rebuild.

## Uninstall

```bash
node cli/pochita.js uninstall-hooks
rm -rf /Applications/Pochita.app ~/.pochita
```

## Swapping in real art

Either use the Settings webapp above (recommended — validates dimensions and
previews before saving), or edit `scripts/gen-placeholder-sprites.js` and
regenerate: a sprite is a 64px-tall horizontal strip PNG in `ui/sprites/`, one
manifest entry (`frames`, `fps`, `loop`) per state. States are drop-in
independent — art can improve one animation at a time.
