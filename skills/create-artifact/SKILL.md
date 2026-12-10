---
name: publish-artifact
description: Publish a self-contained HTML artifact to artifact.shine.town with the artifact CLI. Use this skill whenever the user asks to publish, release, upload, or share an artifact, a generated web page, an interactive demo, a terminal or TUI demo, a recorded asciicast, a game, an animation, a visualization, or similar standalone output to "the artifact bin", "artifact", or artifact.shine.town — and whenever an agent is asked to make something whose natural deliverable is a web page that can be linked to, even if the user does not name a place to put it.
---

# Publishing an artifact

An artifact is a self-contained web page: everything it needs travels in one
push, and the URL it gets back is the deliverable. Artifacts are published with
the `artifact` CLI to artifact.shine.town, and `artifact login` has to have happened once
before the first push.

## Build

- Write the artifact as HTML, CSS, JavaScript, and animated SVGs. An artifact is
  usually one `index.html` plus the CSS, JS, SVG, PNG or MP3 files it refers
  to, but a single self-contained HTML file is equally good.
- Prefer vector graphics and embedded assets: the artifact should look the
  same to whoever opens the URL, with no CDN and no font fetched from
  elsewhere.
- If the artifact wants a particular font, embed it or draw the letters as SVG;
  a font that loads from the network is a font that did not load.

## Terminal and TUI demos

A terminal demo is a recorded session replayed in the page, not a video: the
cast stays small, the text stays selectable, and playback needs no network.
Reach for this path when the deliverable is a recording of a TUI, a CLI
workflow, or a tmux session.

- Record the session in tmux with asciinema. A cast (an asciicast) is JSON
  lines: a header with `width` and `height`, then `[time, "o", "text"]`
  events. Cap idle gaps with `idle_time_limit` (about 0.5–2 s), and leave a
  first frame worth showing.
- Copy `template/terminal-demo/` from beside this SKILL.md. It carries
  `index.html`, a placeholder `demo.cast`, and `vendor/asciinema-player.*`
  (JS, CSS and the Apache-2.0 license), so the player is bundled, never a CDN.
- Rename the cast, update every reference to it in `index.html` (the
  `AsciinemaPlayer.create` source, the download link, and the `noscript`
  fallback), and replace the title, lede, chips and notes. Choose `poster`
  deliberately: a time whose frame explains the demo, never a time before the
  first draw, or the poster is an empty terminal.
- Keep `fit: "width"` and the narrow-screen `min-width` on `#player`: a wide
  terminal scrolls inside its card on a phone instead of shrinking to noise.
- Validate by serving the directory over HTTP — the player fetches the cast, so
  `file://` is not enough — and opening it in headless Chromium at desktop and
  phone widths. Confirm the cast loads, the controls render, the poster is the
  frame you chose, and no request leaves the page's own origin.
- Publish the directory as usual. If the template is absent from your
  installation, build the same files by hand rather than loading a player from
  a network URL.

## Validate, if and only if a headless Chromium is available

Only when the toolchain has a headless Chromium, drive it against the artifact
before publishing, and look at what it captures:

- that fonts are properly loaded, and the chosen font choice was carried through;
- that spacing looks nice and the text is readable;
- that any SVGs do not collide with the text.

How to capture:

- If the artifact animates, capture a handful of frames evenly distributed
  across the animation, and look at all of them: the first frame alone says
  nothing about what the animation does to layout over time.
- If the artifact is still, one screenshot suffices — unless it is very tall,
  in which case capture several stacked screenshots. It is not known how well
  large language models handle very large screenshots, whether they do something
  intelligent or simply burn through tokens, so several viewport-sized captures
  are the safer bet.

If no headless Chromium is available, skip validation and say so when
publishing: the honest report is part of the deliverable.

## Publish

```
artifact push <path> [--name my-artifact] [--force]
```

- `<path>` is a single HTML file or the artifact's directory.
- `--name` defaults to a slug of the directory or file name; pass it when the
  default would be unclear.
- `--force` overrides the files of an artifact that already exists under the
  name. An override keeps the artifact's visibility: re-pushing something that
  was made private does not make it public again.

Print the URL the push answers with — it is the artifact's address, and quoting
it is the point of publishing.

## Manage

- `artifact list` — the artifacts this identity has pushed.
- `artifact private <name>` / `artifact public <name>` — who may fetch it.
- `artifact retract <name>` — take an artifact back: gone for everyone, kept so that
  pushing under the same name again revives it rather than colliding.
