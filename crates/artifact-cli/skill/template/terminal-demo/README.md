# Terminal demo template

A self-contained artifact for a recorded terminal or TUI session. The page is
`index.html`, the recording is `demo.cast`, and the official asciinema player
travels in `vendor/`. Nothing is fetched from a CDN, so the push renders the
same wherever it is opened.

## Instantiate

```sh
cp -R template/terminal-demo my-demo
cd my-demo
mv demo.cast my-demo.cast
```

Then edit `index.html`:

1. Replace `Terminal demo` in `<title>` and the description meta tag.
2. Replace the title, lede, aside, meta chips and the three notes. The page is
   a scaffold; the words are placeholders, not copy to keep.
3. Change every reference to `demo.cast` — the `AsciinemaPlayer.create(...)`
   source, the download link in the stage footer, and the `noscript` fallback
   link and its label.
4. Update the filename in `.filename`, the column count in the chrome badges,
   and the footer stamp.
5. Choose `poster`. The default `"npt:2.0"` shows the banner, the first
   command and its output. Pick a time whose frame explains the demo — the
   first screen for a title card, or a moment where the app is already doing
   something. Do not use a time before the first draw: the poster will be an
   empty terminal.

The narrow-screen rule sets `#player { min-width: 640px }` so an 80-column
terminal stays legible on a phone and scrolls inside its card instead of
shrinking to texture. Raise it for a wider cast; do not remove it.

## Record

Run the program in `tmux`, record with `asciinema rec`, and finish the session
when the workflow is complete. A cast is JSON lines: a header with `version`,
`width` and `height`, then `[time, "o", "text"]` output events. Keep
`idle_time_limit` modest (about 0.5–2 seconds) so a pause does not become dead
air, and leave one deliberate first frame.

## Validate

Serve the directory; `file://` is not enough because the player fetches the
cast:

```sh
python3 -m http.server 8099 --directory my-demo
```

Open `http://127.0.0.1:8099/` in a headless Chromium at desktop and phone
widths and look at the screenshots. Check:

- the cast loads and the player controls appear;
- the poster is the frame you chose;
- the terminal is readable at both widths (the phone view scrolls sideways
  rather than crushing the columns);
- the network panel shows only requests to the page's own origin;
- `vendor/asciinema-player.min.js`, `vendor/asciinema-player.css` and
  `vendor/asciinema-player.LICENSE` are present in the directory.

A one-line check for the player generate call and for stray `http` references:

```sh
grep -n "AsciinemaPlayer.create\|https\?://" index.html
```

The only expected URL is the local development server, if any.

## Publish

```sh
artifact push my-demo --name my-demo
```

Print the URL the push answers with. The cast downloads from the same artifact;
no extra hosting step is needed.

## Player version

The bundled files are asciinema player 3.19.0 (Apache-2.0). Keep the license
beside the assets. If you replace the player, replace all three files together
and update the version named in the stage footer.
