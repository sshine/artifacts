# The front page

The animation on `/` is cut from [zensical-spiral][sp], the readable
reconstruction of the zensical.org hero. `index.html` and `src/front.js` are
the lean variants: no picker, no parameter strip, no readout, no fallback
paragraph — the Hud class is simply never imported, so nothing that renders
text exists on the page. Drag still orbits, the camera still runs its scripted
moves, and `#id` in the URL still selects a system.

The other files — `style.css` and `src/{stage,swarm,camera,integrate,systems}.js`
— are copied unchanged from that project. three.js comes from a CDN through
the import map, as it does there.

Everything here is embedded into the binary with `include_str!`, so the page
is one push with the server and cannot drift from what was deployed.

[sp]: https://github.com/sshine/zensical-spiral
