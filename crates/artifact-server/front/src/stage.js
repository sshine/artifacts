import * as THREE from "three";
import { EffectComposer } from "three/addons/postprocessing/EffectComposer.js";
import { RenderPass } from "three/addons/postprocessing/RenderPass.js";
import { UnrealBloomPass } from "three/addons/postprocessing/UnrealBloomPass.js";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";

/**
 * Renderer, scene and post-processing chain, with the settings the
 * zensical.org hero uses.
 *
 * Fog is the same colour as the page behind it, so a trail does not fade to
 * grey as it recedes, it fades into the background and reads as depth. The
 * bloom pass is what turns a hundred thin additive lines into something that
 * looks lit from inside.
 */

export const BACKGROUND = 0x0b0c0f;

export class Stage {
  constructor(container) {
    this.renderer = new THREE.WebGLRenderer({
      antialias: true,
      alpha: true,
      preserveDrawingBuffer: true, // the PNG export reads the canvas back
    });
    this.renderer.setPixelRatio(window.devicePixelRatio);
    this.renderer.setClearColor(BACKGROUND);
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = 0.75;

    this.scene = new THREE.Scene();
    this.scene.background = new THREE.Color(BACKGROUND);
    this.scene.fog = new THREE.Fog(BACKGROUND, 1, 6);

    this.camera = new THREE.PerspectiveCamera(90);
    this.camera.position.z = 1;
    this.camera.near = 1e-4;
    this.camera.far = 1e3;

    const target = new THREE.WebGLRenderTarget(
      window.innerWidth * 2,
      window.innerHeight * 2,
      {
        minFilter: THREE.LinearFilter,
        magFilter: THREE.LinearFilter,
        format: THREE.RGBAFormat,
        samples: 4,
      },
    );

    this.composer = new EffectComposer(this.renderer, target);
    this.composer.addPass(new RenderPass(this.scene, this.camera));
    this.composer.addPass(
      new UnrealBloomPass(
        new THREE.Vector2(
          window.innerWidth * window.devicePixelRatio,
          window.innerHeight * window.devicePixelRatio,
        ),
        1, // strength
        0.25, // radius
        0, // threshold: everything blooms
      ),
    );

    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.minDistance = 0;
    this.controls.maxDistance = 2000;
    this.controls.rotateSpeed = 1.5;

    container.appendChild(this.renderer.domElement);
  }

  resize(width, height) {
    this.camera.aspect = width / height;
    this.camera.updateProjectionMatrix();
    this.renderer.setSize(width, height);
    this.composer.setSize(width, height);
  }

  render() {
    this.controls.update();
    this.composer.render();
  }
}
