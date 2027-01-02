// The table's wood: planks of dark walnut, drawn once on the graphics chip.
import * as THREE from 'three';
import { FullScreenQuad } from 'three/addons/postprocessing/Pass.js';

const AREA = [1100, 620];                                 // mm the picture covers; beyond, it is mirrored
const TABLE = [2200, 1240];                               // mm of the table (model/desk.py)
const PIXELS = [4096, 2308];

const GLSL = `
  varying vec2 v; uniform bool relief; uniform vec2 area;
  float hash(vec2 p) { uvec2 q = uvec2(ivec2(floor(p)) + 100000) * uvec2(1597334673u, 3812015801u); uint n = (q.x ^ q.y) * 1597334673u; n ^= n >> 15; n *= 2246822519u; return float(n ^ (n >> 13)) / 4294967295.; }
  float noise(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
    return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y); }
  float fbm(vec2 p) { float s = 0., a = .5; for (int i = 0; i < 6; i++) { s += a * noise(p); p = p * 2.03 + 17.1; a *= .5; } return s; }
  void main() {
    vec2 p = v * area;                                    // mm
    float row = floor(p.y / 124.), y = mod(p.y, 124.);
    float id = hash(vec2(row, 7.));
    vec2 q = p + vec2(id * 3000., id * 700.);
    float bend = fbm(q * vec2(.0035, .012)) * 60. + fbm(q * vec2(.012, .05)) * 9.;
    float rings = fbm(vec2((q.y + bend) * .16, q.x * .0012));
    float grain = fbm(q * vec2(.009, .8));
    float pores = smoothstep(.55, .95, noise(q * vec2(.07, 1.9) + fbm(q * .02) * 3.)) * smoothstep(.3, .65, rings) * .6;
    float gap = smoothstep(.9, .2, min(y, 124. - y));
    vec3 c = mix(vec3(.06, .027, .014), vec3(.20, .096, .046), smoothstep(.25, .75, rings));
    c *= mix(.86, 1.12, grain) * mix(.78, 1.16, id);
    c *= 1. - .5 * pores;
    c *= 1. - .85 * gap;
    float height = .6 + .25 * grain - .4 * pores - gap;
    gl_FragColor = relief ? vec4(clamp(height, 0., 1.), clamp(.44 + .22 * grain + .3 * pores + .3 * gap, 0., 1.), 0., 1.)
                          : vec4(pow(c, vec3(1. / 2.2)), 1.);
  }`;

export function woodTextures(renderer) {
  const make = (relief) => {
    const target = new THREE.WebGLRenderTarget(...PIXELS, { depthBuffer: false, generateMipmaps: true, minFilter: THREE.LinearMipmapLinearFilter,
      wrapS: THREE.MirroredRepeatWrapping, wrapT: THREE.MirroredRepeatWrapping, anisotropy: 8 });
    const quad = new FullScreenQuad(new THREE.ShaderMaterial({ uniforms: { relief: { value: relief }, area: { value: AREA } }, fragmentShader: GLSL,
      vertexShader: 'varying vec2 v; void main() { v = uv; gl_Position = vec4(position.xy, 0., 1.); }' }));
    renderer.setRenderTarget(target);
    quad.render(renderer);
    renderer.setRenderTarget(null);
    quad.dispose();
    const t = target.texture;
    t.repeat.set(TABLE[0] / AREA[0], TABLE[1] / AREA[1]);
    t.offset.set(0.5, 0.5);
    return t;
  };
  return { colour: make(false), relief: make(true) };
}
