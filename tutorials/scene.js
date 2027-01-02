// The night desk in Three.js. Each picture is the mean of many passes: in each, the lamp, the sky light and the camera's lens
// move a little, which gives soft shadows, shaded corners and blur out of focus. One world unit is 100 mm.
import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { UnrealBloomPass } from 'three/addons/postprocessing/UnrealBloomPass.js';
import { FullScreenQuad } from 'three/addons/postprocessing/Pass.js';
import { cardTextures, displayTexture, PANEL, panelTextures } from './paint.js';
import { captionTexture, dotTexture } from './overlay.js';
import { rubber, scatter, showSpill, Spill } from './rubber.js';
import { woodTextures } from './wood.js';

const MM = 0.01;
const PRESS = { pad: 1.3, cap: 0.9 };                     // how far a control goes down, in mm

/** Term i of a low-discrepancy sequence: the same places in every frame, so nothing flickers. */
function halton(i, base) {
  let f = 1, r = 0;
  for (i += 1; i > 0; i = Math.floor(i / base)) r += (f /= base) * (i % base);
  return r;
}

const disc = (u, v) => [Math.sqrt(u) * Math.cos(2 * Math.PI * v), Math.sqrt(u) * Math.sin(2 * Math.PI * v)];

export class Desk {
  constructor(canvas, width, height) {
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: false, powerPreference: 'high-performance' });
    this.renderer.setPixelRatio(1);
    this.renderer.setSize(width, height, false);
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = THREE.PCFShadowMap;
    this.size = [width, height];
    this.camera = new THREE.PerspectiveCamera(24, width / height, 0.5, 60);
    this.scene = new THREE.Scene();
    this.scene.background = new THREE.Color(0x020306);
    this.controls = {};
    this.knobs = {};
    const half = { type: THREE.HalfFloatType };
    this.pass = new THREE.WebGLRenderTarget(width, height, half);
    this.sum = new THREE.WebGLRenderTarget(width, height, { ...half, depthBuffer: false });
    this.out = new THREE.WebGLRenderTarget(width, height, { depthBuffer: false });
    this.bloom = new UnrealBloomPass(new THREE.Vector2(width / 2, height / 2), 0.32, 0.55, 1.15);
    this.add = new FullScreenQuad(new THREE.ShaderMaterial({
      uniforms: { t: { value: this.pass.texture }, k: { value: 1 } },
      vertexShader: 'varying vec2 v; void main() { v = uv; gl_Position = vec4(position.xy, 0., 1.); }',
      fragmentShader: 'varying vec2 v; uniform sampler2D t; uniform float k; void main() { gl_FragColor = vec4(min(texture2D(t, v).rgb, 40.) * k, 1.); }',
      blending: THREE.CustomBlending, blendSrc: THREE.OneFactor, blendDst: THREE.OneFactor, depthTest: false, depthWrite: false,
    }));
    this.finish = new FullScreenQuad(new THREE.ShaderMaterial({
      uniforms: { t: { value: this.sum.texture }, exposure: { value: 1 }, flip: { value: 0 }, over: { value: null }, shown: { value: 0 }, fade: { value: 1 } },
      vertexShader: 'varying vec2 v; void main() { v = uv; gl_Position = vec4(position.xy, 0., 1.); }',
      fragmentShader: `varying vec2 v; uniform sampler2D t, over; uniform float exposure, flip, shown, fade;
        vec3 film(vec3 x) { return clamp((x * (2.51 * x + .03)) / (x * (2.43 * x + .59) + .14), 0., 1.); }
        float hash(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
        void main() {
          vec2 p = vec2(v.x, mix(v.y, 1. - v.y, flip));
          vec3 c = texture2D(t, p).rgb * exposure;
          vec2 d = p - .5;
          c *= 1. - .55 * dot(d, d) * 1.6;
          c = film(c);
          c = mix(12.92 * c, 1.055 * pow(max(c, 1e-5), vec3(1. / 2.4)) - .055, step(.0031308, c));
          vec4 o = texture2D(over, p) * shown;
          c = (c * (1. - o.a) + o.rgb) * fade;
          gl_FragColor = vec4(c + (hash(gl_FragCoord.xy) - .5) / 255. * 1.5, 1.);
        }`,
      depthTest: false, depthWrite: false,
    }));
  }

  async load(url) {
    const [gltf, panel] = await Promise.all([new GLTFLoader().loadAsync(url), panelTextures(this.renderer)]);
    for (const font of panel.fonts.split('@font-face').slice(1)) {
      const [, weight, source] = font.match(/font-weight:(\w+);src:(url\([^)]*\))/);
      document.fonts.add(await new FontFace('Roboto Condensed', source, { weight }).load());
    }
    this.display = displayTexture(this.renderer);
    const world = gltf.scene;
    world.scale.setScalar(MM);
    this.scene.add(world);
    this.#materials(world, panel);
    this.#lights(world);
    this.caption = captionTexture(this.renderer, ...this.size);
    this.finish.material.uniforms.over.value = this.caption.texture;
    const dot = new THREE.CircleGeometry(1, 48).rotateX(-Math.PI / 2), look = dotTexture(this.renderer);
    this.dots = [0, 1, 2].map(() => {
      const d = new THREE.Mesh(dot, new THREE.MeshBasicMaterial({ map: look, transparent: true, depthTest: false, depthWrite: false, toneMapped: false }));
      d.renderOrder = 10;
      d.visible = false;
      this.scene.add(d);
      return d;
    });
    this.scene.environment = this.#surroundings();
    this.scene.environmentIntensity = 0.4;
    world.updateMatrixWorld(true);
  }

  #materials(world, panel) {
    const wood = woodTextures(this.renderer), card = cardTextures(this.renderer);
    const by = {
      plate: new THREE.MeshPhysicalMaterial({ map: panel.plate, roughness: 0.42, specularIntensity: 0.6, clearcoat: 0.22, clearcoatRoughness: 0.2 }),
      display: new THREE.MeshPhysicalMaterial({ color: 0x000000, emissive: 0xffffff, emissiveMap: this.display.texture, emissiveIntensity: 1.5,
        roughness: 0.55, specularIntensity: 0.35, clearcoat: 0.12, clearcoatRoughness: 0.12 }),
      table: new THREE.MeshStandardMaterial({ map: wood.colour, roughnessMap: wood.relief, bumpMap: wood.relief, bumpScale: 1.2, roughness: 1 }),
      'sd-label': new THREE.MeshPhysicalMaterial({ map: card.label, roughness: 0.38, specularIntensity: 0.6 }),
      'sd-back': new THREE.MeshStandardMaterial({ map: card.back, roughness: 0.55 }),
    };
    this.spill = new Spill(PANEL);
    showSpill(by.plate);
    world.traverse((o) => {
      if (!o.isMesh) return;
      o.castShadow = o.receiveShadow = true;
      const name = o.material.name;
      if (by[name]) o.material = by[name];
      if (name.startsWith('bulb') || name === 'string-light') {
        o.material.emissiveIntensity = name === 'bulb' ? 14 : 5;
        o.castShadow = false;
      }
      if (name === 'wall') o.material = new THREE.MeshBasicMaterial({ color: 0x070d1a });
      if (name === 'wall' || name === 'table') o.castShadow = false;
      if (/^(plate|cap|pad|table)$/.test(name) && o.material.map) o.material.map.colorSpace = THREE.SRGBColorSpace;
      if (name === 'cap' || name === 'pad') {
        o.geometry.computeBoundingBox();
        const { min, max } = o.geometry.boundingBox, uv = o.geometry.attributes.uv, box = [1, 1, 0, 0];
        for (let i = 0; i < uv.count; i++) {
          const [u, v] = [uv.getX(i), uv.getY(i)];
          box[0] = Math.min(box[0], u), box[1] = Math.min(box[1], v), box[2] = Math.max(box[2], u), box[3] = Math.max(box[3], v);
        }
        const pad = name === 'pad';
        const { material, light } = rubber({ pad, map: panel.caps, half: [(max.x - min.x) / 2, (max.z - min.z) / 2], top: max.y });
        o.material = material;
        this.controls[o.name.replace(/^btn-/, '')] = { mesh: o, rest: o.position.clone(), travel: PRESS[name], light, pad, box };
      }
      if (/^knob-(volume|ctrl)/.test(o.name)) this.knobs[o.name.slice(5)] = o;
      if (o.name === 'lamp-light') {
        this.bulb = o;
        o.visible = false;
      }
    });
  }

  #lights(world) {
    world.updateMatrixWorld(true);
    this.lamp = new THREE.SpotLight(0xffc08a, 44, 0, 1.0, 0.7, 2);
    this.lampAt = this.bulb.getWorldPosition(new THREE.Vector3());
    this.lamp.target.position.set(-0.4, 0, -0.1);
    this.lamp.shadow.mapSize.set(2048, 2048);
    this.lamp.shadow.camera.near = 0.8;
    this.lamp.shadow.camera.far = 16;
    this.lamp.shadow.radius = 1;
    this.lamp.shadow.bias = -0.0006;
    this.lamp.shadow.normalBias = 0.018;
    this.sky = new THREE.DirectionalLight(0xffffff, 1);
    this.sky.shadow.mapSize.set(1024, 1024);
    Object.assign(this.sky.shadow.camera, { left: -4, right: 4, top: 4, bottom: -4, near: 1, far: 24 });
    this.sky.shadow.bias = -0.001;
    this.sky.shadow.normalBias = 0.035;
    for (const l of [this.lamp, this.sky]) {
      l.castShadow = true;
      this.scene.add(l, l.target);
    }
  }

  /** What shiny things mirror: a dark room, the lamp's warm pool on the left, a window at night on the right. */
  #surroundings() {
    const room = new THREE.Scene();
    room.background = new THREE.Color(0x05070c);
    const card = (colour, k, w, h, x, y, z) => {
      const m = new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshBasicMaterial({ color: new THREE.Color(colour).multiplyScalar(k), side: THREE.DoubleSide }));
      m.position.set(x, y, z);
      m.lookAt(0, 0, 0);
      room.add(m);
    };
    card(0xffa868, 9, 2.2, 2.2, -4, 4.5, -3.5);
    card(0x6f8fd0, 1.6, 3.5, 5, 8, 4, -2);
    card(0xffb070, 0.35, 12, 3, 0, 1.5, 9);
    card(0x8090b0, 0.22, 10, 10, 0, 10, 2);
    const maker = new THREE.PMREMGenerator(this.renderer);
    const map = maker.fromScene(room, 0.02).texture;
    maker.dispose();
    return map;
  }

  /** The state of the unit: `lights` name -> 0..1, `held` name -> 0..1 (how far down), `knobs` name -> 0..1, `display`. */
  set({ lights = {}, held = {}, knobs = {}, display }) {
    for (const [name, c] of Object.entries(this.controls)) {
      c.light.value = lights[name] ?? 0;
      c.mesh.position.copy(c.rest);
      c.mesh.position.y -= (held[name] ?? 0) * c.travel;
    }
    this.spill.paint(Object.values(this.controls).map(({ pad, light, box }) => ({ pad, light: light.value, box })));
    for (const [name, k] of Object.entries(this.knobs)) k.rotation.y = THREE.MathUtils.degToRad(135 - 270 * (knobs[name] ?? 0.5));
    if (display) this.display.paint(display);
  }

  /** The top of a control, or for a knob, the place on its rim that a finger turns. */
  #top(name, knob) {
    this.tops ??= {};
    const o = this.controls[name]?.mesh ?? this.knobs[name];
    const [x, y, z, r] = this.tops[name] ??= (() => {
      const b = new THREE.Box3().setFromObject(o);
      return [(b.min.x + b.max.x) / 2, b.max.y, (b.min.z + b.max.z) / 2, (b.max.x - b.min.x) / 2];
    })();
    if (knob === undefined) return new THREE.Vector3(x, y, z);
    const a = THREE.MathUtils.degToRad(-135 + 270 * knob);
    return new THREE.Vector3(x + 0.75 * r * Math.sin(a), y, z - 0.75 * r * Math.cos(a));
  }

  /** The touch dots: `{ from, to, k, alpha, press }`, `k` of the way between two controls; and the caption: `{ keys, k }`. */
  show(dots = [], caption, fade = 1) {
    this.dots.forEach((d, i) => {
      const s = dots[i];
      d.visible = Boolean(s?.alpha);
      if (!d.visible) return;
      d.position.lerpVectors(this.#top(s.from.on, s.from.knob), this.#top(s.to.on, s.to.knob), s.k);
      d.position.y += (1 + 5 * (1 - s.press)) * MM;
      d.scale.setScalar((s.to.knob === undefined ? 7.6 - 1.3 * s.press : 5.2) * MM);
      d.material.opacity = s.alpha * (0.72 + 0.28 * s.press);
    });
    if (caption) this.caption.paint(caption.keys);
    this.finish.material.uniforms.shown.value = caption?.k ?? 0;
    this.finish.material.uniforms.fade.value = fade;
  }

  /** The camera: `from` and `to` in the desk's millimetres (x right, y away, z up), `lens` = radius of its opening in mm. */
  look({ from, to, fov, lens = 0, up = [0, 0, 1] }) {
    const v = ([x, y, z]) => new THREE.Vector3(x * MM, z * MM, -y * MM);
    this.camera.fov = fov;
    this.camera.position.copy(v(from));
    this.camera.up.copy(v(up)).normalize();
    this.camera.lookAt(v(to));
    this.camera.updateProjectionMatrix();
    this.camera.updateMatrixWorld();
    this.view = { at: this.camera.position.clone(), focus: v(to).distanceTo(v(from)), lens: lens * MM,
      right: new THREE.Vector3().setFromMatrixColumn(this.camera.matrixWorld, 0), above: new THREE.Vector3().setFromMatrixColumn(this.camera.matrixWorld, 1),
      projection: this.camera.projectionMatrix.clone() };
  }

  render(samples, exposure = 1) {
    const { renderer: r, camera, view } = this;
    const auto = r.autoClear;
    r.setRenderTarget(this.sum);
    r.setClearColor(0, 1);
    r.clear();
    this.add.material.uniforms.k.value = 1 / samples;
    const side = new THREE.Vector3(), rise = new THREE.Vector3();
    const down = this.lamp.target.position.clone().sub(this.lampAt).normalize();
    side.crossVectors(down, new THREE.Vector3(0, 1, 0)).normalize();
    rise.crossVectors(side, down);
    for (let i = 0; i < samples; i++) {
      const [a, b] = disc(halton(i, 2), halton(i, 3));
      this.lamp.position.copy(this.lampAt).addScaledVector(side, a * 0.36).addScaledVector(rise, b * 0.36);
      // The room's own light: from anywhere above, blue from the window's side and warm from the lamp's.
      const h = Math.sqrt(1 - ((i + 0.5) / samples) ** 2), w = 2 * Math.PI * ((i * 0.6180339887) % 1);
      this.sky.position.set(h * Math.cos(w) * 12, Math.max((i + 0.5) / samples, 0.06) * 12, h * Math.sin(w) * 12);
      const cool = 0.5 + 0.5 * h * Math.cos(w);
      this.sky.color.setRGB(0.75 - 0.35 * cool, 0.55, 0.42 + 0.58 * cool);
      this.sky.intensity = 1.05;
      scatter(halton(i, 17), halton(i, 19), halton(i, 23));
      const [x, y] = disc(halton(i, 5), halton(i, 7)).map((q) => q * view.lens);
      camera.position.copy(view.at).addScaledVector(view.right, x).addScaledVector(view.above, y);
      camera.updateMatrixWorld();
      const p = camera.projectionMatrix.copy(view.projection).elements;
      p[8] += -p[0] * x / view.focus + (halton(i, 11) - 0.5) * 2 / this.size[0];
      p[9] += -p[5] * y / view.focus + (halton(i, 13) - 0.5) * 2 / this.size[1];
      camera.projectionMatrixInverse.copy(camera.projectionMatrix).invert();
      r.setRenderTarget(this.pass);
      r.render(this.scene, camera);
      r.setRenderTarget(this.sum);
      r.autoClear = false;
      this.add.render(r);
      r.autoClear = auto;
    }
    r.autoClear = false;
    this.bloom.render(r, null, this.sum, 0, false);
    this.finish.material.uniforms.exposure.value = exposure;
    this.finish.material.uniforms.flip.value = 1;         // rows from the top, as a video wants them
    r.setRenderTarget(this.out);
    this.finish.render(r);
    r.setRenderTarget(null);
    r.autoClear = auto;
  }

  /** The last picture's bytes, RGBA, from its top row down. */
  pixels(into) {
    this.renderer.readRenderTargetPixels(this.out, 0, 0, ...this.size, into);
    return into;
  }
}
