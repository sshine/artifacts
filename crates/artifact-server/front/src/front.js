import { Stage } from "./stage.js";
import { Swarm } from "./swarm.js";
import { CameraRig } from "./camera.js";
import { findSystem, DEFAULT_SYSTEM } from "./systems.js";

// The front page of the bin: the animation and nothing else. No picker, no
// parameter strip, no readout — the HUD stays in the project this was cut
// from, because a landing page that explains itself is a landing page that
// interrupts.

if (document.createElement("canvas").getContext("webgl")) {
  main();
}

function main() {
  const stage = new Stage(document.getElementById("stage"));
  const rig = new CameraRig(stage);

  let swarm = null;

  function load(id) {
    const system = findSystem(id);
    if (swarm?.system === system) return;

    document.body.classList.add("is-loading");

    // Two ticks, because one callback still runs before the browser paints
    // and the warm-up holds the main thread for a moment.
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        if (swarm) {
          stage.scene.remove(swarm.object);
          swarm.dispose();
        }
        swarm = new Swarm(system);
        stage.scene.add(swarm.object);
        document.body.classList.remove("is-loading");
      }),
    );
  }

  function tick() {
    requestAnimationFrame(tick);
    if (!swarm) return;

    swarm.update();
    rig.update();
    stage.render();
  }

  window.addEventListener("resize", () =>
    stage.resize(window.innerWidth, window.innerHeight),
  );
  window.addEventListener("hashchange", () =>
    load(location.hash.slice(1) || DEFAULT_SYSTEM),
  );

  stage.resize(window.innerWidth, window.innerHeight);
  load(location.hash.slice(1) || DEFAULT_SYSTEM);
  tick();
}
