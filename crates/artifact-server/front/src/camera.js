import * as THREE from "three";

/**
 * The scripted camera moves from zensical.org, in order and with their
 * original durations.
 *
 * Every move is a few tenths of a unit over hundreds of ticks, slow enough
 * that it reads as the object turning rather than the camera travelling.
 * OrbitControls stays live underneath: dragging works, and the next tick
 * takes the camera back.
 */

const vec = (x, y, z) => new THREE.Vector3(x, y, z);

export const SHOTS = [
  {
    ticks: 500,
    from: { eye: vec(-1.60744, 1.47329, -2.62968), look: vec(0.141248, -0.0999439, 0.850354) },
    to: { eye: vec(-1.16954, 1.24522, -2.71477), look: vec(0.147224, -0.0702744, 0.859073) },
  },
  {
    ticks: 1500,
    from: { eye: vec(0.0631833, 1.28423, -0.827955), look: vec(0.0631833, 0.00244161, -0.827957) },
    to: { eye: vec(-0.0118442, 0.846686, -1.85947), look: vec(-0.0118554, 0.00845868, -1.86433) },
  },
  {
    ticks: 1500,
    from: { eye: vec(-1.65924e-9, 2.39657, 2.40252e-6), look: vec(0, 0, 0) },
    to: { eye: vec(-7.03221e-7, 2.37576, 2.27079e-6), look: vec(0, 0, 0) },
  },
  {
    ticks: 1000,
    from: { eye: vec(-1.57788, 0.0300631, -1.48228), look: vec(0, 0, 0) },
    to: { eye: vec(-1.28756, -0.00862695, -1.01241), look: vec(0, 0, 0) },
  },
  {
    ticks: 1000,
    from: { eye: vec(0, 1.3595e-16, 2.22023), look: vec(0, 0, 0) },
    to: { eye: vec(0, 1.25431e-16, 2.04844), look: vec(0, 0, 0) },
  },
  {
    ticks: 500,
    from: { eye: vec(0.99935, 1.32445, -2.86713), look: vec(0.0188739, 0.194861, 0.105587) },
    to: { eye: vec(1.67574, 0.795462, -2.71725), look: vec(0.0188739, 0.194861, 0.105587) },
  },
  {
    ticks: 1000,
    from: { eye: vec(0.00434437, 0.171172, -1.56255), look: vec(-0.0261481, -4.17146e-22, -1.00017e-4) },
    to: { eye: vec(-4.56078e-6, 0.0521422, -1.15426), look: vec(-0.0261481, -4.17146e-22, -1.00017e-4) },
  },
  {
    ticks: 1000,
    from: { eye: vec(-0.838463, 0.602458, -0.156669), look: vec(-1.45554, -0.346908, -2.54362) },
    to: { eye: vec(-0.56783, 0.450686, -0.413958), look: vec(-1.45554, -0.346908, -2.54362) },
  },
];

export class CameraRig {
  constructor(stage, shots = SHOTS) {
    this.stage = stage;
    this.shots = shots;
    this.index = 0;
    this.tick = 0;
  }

  update() {
    const shot = this.shots[this.index];
    const progress = this.tick / shot.ticks;

    this.stage.camera.position.lerpVectors(shot.from.eye, shot.to.eye, progress);
    this.stage.controls.target.lerpVectors(shot.from.look, shot.to.look, progress);

    if (++this.tick >= shot.ticks) {
      this.tick = 0;
      this.index = (this.index + 1) % this.shots.length;
    }
  }
}
