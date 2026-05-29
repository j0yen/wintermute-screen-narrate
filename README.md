# wintermute-screen-narrate

Screen-capture + Claude vision CLI for the wintermute brain — image-mode fallback
when the a11y tree is empty (canvas-heavy apps, video players, Electron UIs).

## TL;DR

`wm-screen-narrate` captures the focused window (or full screen) and answers a
brain prompt against it using Claude's vision input.  The AT-SPI tree from
`wm-desktop` is preferred; this is the fallback for rasterized surfaces —
YouTube thumbnails, Steam UI, PDF viewer renders — where a11y returns nothing.

## Subcommands

| Subcommand | Description |
|---|---|
| `screenshot` | Capture screen to `/tmp/wm-screen-shots/` |
| `describe` | Screenshot + Claude: answer a natural-language prompt |
| `read_text` | Screenshot + Claude: OCR the focused window |
| `find_in_image` | Screenshot + Claude: locate an element, return JSON |

## Acceptance Criteria

1. `describe {prompt:"what app is focused?"}` on a focused Firefox returns text containing `firefox` or `browser`.
2. `read_text` on a terminal showing "HELLO WORLD" returns text containing that string.
3. `find_in_image {prompt:"is there a play button?"}` on a YouTube page returns `{found:true}` with a location.
4. Region defaults to focused window only; `region:"screen"` enables full-screen.
5. Screenshots written to `/tmp/wm-screen-shots/` and reaped after 60s by the janitor.
6. Daily budget: 101st call same day rejected with `budget_exceeded`; jsy hears a dialog message.
7. Latency on 1080p screenshot + Sonnet: p95 < 4 s in 20 sequential runs.
8. Cost telemetry: each call logs `tokens_in, tokens_out, model, latency_ms` to recall under `subject=self`.
9. Brain integration: a brain turn requesting `screen.describe` visible in recall as a single tool-call entry.
10. **[live]** Real round-trip: jsy says "what does this say?" with a recipe PDF open — dialog speaks the recipe summary, end-to-end < 8 s.

## Install

Requires Rust 1.85+.

```sh
git clone https://github.com/j0yen/wintermute-screen-narrate.git
cd wintermute-screen-narrate
cargo install --path .
```

External dependencies: `scrot` (X11) or `grim` (Wayland), `xdotool` for focused-window geometry.

```sh
sudo pacman -S scrot xdotool   # Arch
sudo apt install scrot xdotool  # Debian/Ubuntu
```

Set `ANTHROPIC_API_KEY` in your environment before running.

## License

MIT OR Apache-2.0
