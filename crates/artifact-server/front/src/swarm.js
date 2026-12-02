import * as THREE from "three";

import { createIntegrator } from "./integrate.js";
import { defaultValues } from "./systems.js";

/**
 * A hundred independent orbits of one system, each keeping a trail of its
 * recent points, drawn as additive lines.
 *
 * Orbits are integrated in their own coordinates and projected into render
 * space on the way to the geometry. That is what lets one set of camera moves
 * serve systems whose natural extent differs by two orders of magnitude, and
 * what gives the four-dimensional ones somewhere to put the fourth axis.
 *
 * Each trail is a ring buffer. zensical.org instead shifts every point back
 * one slot per tick, which is a few hundred megabytes of copying per second
 * of animation and makes a long warm-up impractical; walking the ring in
 * order costs nothing here because the projection walks the whole trail
 * anyway.
 */

export const TRAIL_COUNT = 100;

/** 256 points per trail at the hero's resolution factor of four. */
export const TRAIL_LENGTH = 256 * 4;

/** Long enough for a trail to fill and for neighbouring orbits to separate. */
export const WARMUP = 2400;

const COLOR_A = 0xffc120;
const COLOR_B = 0xff8a8c;

/** Half-extent the x, y, z axes are fitted to. */
const FIT_RADIUS = { 3: 1.8, 4: 1.5 };

/**
 * Half-extent the fourth axis is fitted to, separately from the other three.
 *
 * In these systems w routinely ranges five times wider than x, y and z, so
 * scaling all four together flattens the part worth looking at to a speck.
 * The first three keep their proportions to one another; w is normalised on
 * its own, because the projection treats it as depth rather than as length.
 */
const W_RADIUS = 1.2;

/** Eye distance along w for the 4D perspective divide. */
const VIEW_DISTANCE = 4.5;

/** Radians per tick of x-w rotation; one turn takes about ninety seconds. */
const ROTATION = 0.0012;

/** Past this an orbit has left for infinity and its trail is reseeded. */
const ESCAPE = 1e4;

export class Swarm {
  constructor(system) {
    this.system = system;
    this.values = defaultValues(system);
    this.step = createIntegrator(system.dimension);
    this.angle = 0;

    this.object = new THREE.Group();
    this.trails = [];

    for (let i = 0; i < TRAIL_COUNT; i++) {
      const trail = {
        history: new Float64Array(TRAIL_LENGTH * system.dimension),
        head: new Float64Array(system.dimension),
        position: new Float32Array(TRAIL_LENGTH * 3),
        cursor: 0,
      };
      this.reseed(trail);

      trail.attribute = new THREE.BufferAttribute(trail.position, 3);
      const geometry = new THREE.BufferGeometry();
      geometry.setAttribute("position", trail.attribute);

      const material = new THREE.LineBasicMaterial({
        color: new THREE.Color(COLOR_A).lerp(new THREE.Color(COLOR_B), Math.random()),
        blending: THREE.AdditiveBlending,
        transparent: true,
        opacity: 0.5 + (Math.random() - 0.5) * 0.4,
        fog: true,
      });

      const line = new THREE.Line(geometry, material);
      // The head moves every tick, so a bounding sphere is never current.
      line.frustumCulled = false;

      this.object.add(line);
      this.trails.push(trail);
    }

    for (let i = 0; i < WARMUP; i++) this.advance();

    this.fit = system.fit ?? measureFit(this.trails, system.dimension);
    this.project();
  }

  /** Draw a fresh starting point and collapse the whole trail onto it. */
  reseed(trail) {
    const { center, spread } = this.system.seed;
    const d = this.system.dimension;

    for (let i = 0; i < d; i++) {
      trail.history[i] = center[i] + (Math.random() - 0.5) * spread;
    }
    for (let i = d; i < trail.history.length; i += d) {
      trail.history.copyWithin(i, 0, d);
    }
    trail.cursor = 0;
  }

  advance() {
    const d = this.system.dimension;

    for (const trail of this.trails) {
      const { history, head } = trail;
      const from = trail.cursor * d;

      for (let i = 0; i < d; i++) head[i] = history[from + i];
      this.step(this.system, head, this.values);

      let escaped = false;
      for (let i = 0; i < d; i++) {
        if (!Number.isFinite(head[i]) || Math.abs(head[i]) > ESCAPE) escaped = true;
      }
      if (escaped) {
        this.reseed(trail);
        continue;
      }

      // Walking forward from the cursor gives newest point to oldest, so the
      // new head goes one slot behind it.
      trail.cursor = (trail.cursor + TRAIL_LENGTH - 1) % TRAIL_LENGTH;
      const to = trail.cursor * d;
      for (let i = 0; i < d; i++) history[to + i] = head[i];
    }

    if (d === 4) this.angle += ROTATION;
  }

  /** Map every stored point into render space and hand it to the geometry. */
  project() {
    const d = this.system.dimension;
    const { center, scale, scaleW } = this.fit;
    const cos = Math.cos(this.angle);
    const sin = Math.sin(this.angle);

    for (const trail of this.trails) {
      const { history, position, cursor } = trail;

      for (let n = 0; n < TRAIL_LENGTH; n++) {
        const i = ((cursor + n) % TRAIL_LENGTH) * d;
        const j = n * 3;

        const x = (history[i] - center[0]) * scale;
        const y = (history[i + 1] - center[1]) * scale;
        const z = (history[i + 2] - center[2]) * scale;

        if (d === 3) {
          position[j] = x;
          position[j + 1] = y;
          position[j + 2] = z;
          continue;
        }

        // Turn the orbit in the x-w plane so the fourth axis sweeps through
        // the other three, then divide by depth along w. What reaches the
        // scene is a 3D shadow, and three.js applies its own perspective to
        // that in turn.
        const w = (history[i + 3] - center[3]) * scaleW;
        const xr = x * cos + w * sin;
        const wr = w * cos - x * sin;
        const k = VIEW_DISTANCE / (VIEW_DISTANCE - wr);

        position[j] = xr * k;
        position[j + 1] = y * k;
        position[j + 2] = z * k;
      }

      trail.attribute.needsUpdate = true;
    }
  }

  update() {
    this.advance();
    this.project();
  }

  dispose() {
    for (const line of this.object.children) {
      line.geometry.dispose();
      line.material.dispose();
    }
  }
}

/**
 * Measure where a system lives and how big it is, from the warmed-up swarm.
 *
 * Reading the ensemble rather than one sample orbit matters: several of these
 * systems have an invariant line through a fixed point, and a lone orbit
 * started near it never reaches the attractor at all, which would hand back a
 * box of width zero and a scale of infinity.
 *
 * The box covers the central 99% of the points rather than their extremes.
 * Some of these systems take rare excursions hundreds of times the width of
 * the part worth looking at, and fitting those in shrinks everything else to
 * a dot; excursions run off-screen instead.
 */
function measureFit(trails, d) {
  const count = trails.length * (trails[0].history.length / d);
  const axes = Array.from({ length: d }, () => new Float64Array(count));

  let n = 0;
  for (const trail of trails) {
    for (let i = 0; i < trail.history.length; i += d, n++) {
      for (let j = 0; j < d; j++) axes[j][n] = trail.history[i + j];
    }
  }

  const center = [];
  const half = [];

  for (const axis of axes) {
    axis.sort();
    const lo = quantile(axis, 0.005);
    const hi = quantile(axis, 0.995);
    center.push((lo + hi) / 2);
    half.push(Math.max((hi - lo) / 2, 1e-6));
  }

  return {
    center,
    scale: FIT_RADIUS[d] / Math.max(half[0], half[1], half[2]),
    scaleW: d === 4 ? W_RADIUS / half[3] : 1,
  };
}

function quantile(sorted, q) {
  return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * q))];
}
