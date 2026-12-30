// The buttons' rubber. On the real unit all of them are one sheet of milky rubber with a small red or amber lamp under each, and pads 1 to
// 12 have a dark film printed on top. Milky rubber takes light in at one place and gives it back a little further on, so:
// - each pass of a picture reads the lamp's shade a little to the side, bends the surface, and looks a different way into the rubber. The
//   mean is light that has spread, with no shine and soft faces;
// - a lit button glows from inside, sides included, most where it is nearest to its lamp. What is printed on it stops the glow;
// - what leaks out reaches the plate and the buttons around it (`Spill`).
import * as THREE from 'three';

const MM = 0.01;
const DEPTH = 3.4;                                        // how far light travels in the rubber, in mm
const PAD = { deep: [1.0, 0.022, 0.003], hot: [1.0, 0.075, 0.007], level: 1.4 };
const CAP = { deep: [1.0, 0.075, 0.003], hot: [1.0, 0.22, 0.010], level: 1.4 };

/** What every button shares: where this pass reads the shade, how it bends the surface, and the leaked light. */
export const shared = { shift: { value: new THREE.Vector3() }, bend: { value: new THREE.Vector3() }, reach: { value: 0 }, spill: { value: null } };

/** Sets a pass, from three numbers between 0 and 1. */
export function scatter(a, b, c) {
  const z = 2 * a - 1, w = 2 * Math.PI * b, r = Math.sqrt(1 - z * z), k = Math.cbrt(c);
  const v = new THREE.Vector3(r * Math.cos(w), z, r * Math.sin(w));
  shared.shift.value.copy(v).multiplyScalar(k * DEPTH * MM);
  shared.bend.value.copy(v).multiplyScalar(1.5 * k);
  shared.reach.value = -Math.log(1 - 0.97 * ((a * 7 + b * 3 + c) % 1)) * 2.2;
}

/** The rubber of one button. `half` = half its width and depth, `top` = its height, in mm. */
export function rubber({ pad, map, half, top }) {
  const { deep, hot, level } = pad ? PAD : CAP;
  const own = { light: { value: 0 }, halfSize: { value: new THREE.Vector3(half[0], half[1], top) }, isPad: { value: pad ? 1 : 0 },
    deep: { value: new THREE.Color(...deep) }, hot: { value: new THREE.Color(...hot) }, level: { value: level } };
  const m = new THREE.MeshPhysicalMaterial({ map, roughness: 0.95, specularIntensity: 0.22 });
  m.onBeforeCompile = (s) => {
    Object.assign(s.uniforms, shared, own);
    s.vertexShader = s.vertexShader
      .replace('#include <common>', '#include <common>\nvarying vec3 vPlace, vLook, vOut; uniform vec3 shift;')
      .replace('#include <begin_vertex>', '#include <begin_vertex>\nvPlace = position; vOut = objectNormal; vLook = position - (inverse(modelMatrix) * vec4(cameraPosition, 1.)).xyz;')
      .replace('#include <shadowmap_vertex>', 'worldPosition.xyz += shift + normalize(mat3(modelMatrix) * objectNormal) * .006;\n#include <shadowmap_vertex>');
    s.fragmentShader = s.fragmentShader
      .replace('#include <common>', `#include <common>
        varying vec3 vPlace, vLook, vOut; uniform float reach; uniform vec3 bend, halfSize, deep, hot; uniform float light, isPad, level; uniform sampler2D spill;`)
      .replace('#include <normal_fragment_maps>', '#include <normal_fragment_maps>\nnormal = normalize(normal + (viewMatrix * vec4(bend, 0.)).xyz);')
      .replace('#include <emissivemap_fragment>', `
        float open = smoothstep(.12, .7, dot(diffuseColor.rgb, vec3(.333)));      // 0 under ink or film
        vec2 q = vPlace.xz / halfSize.xy;
        float away = dot(q, q) * .5;                                             // 0 over the lamp, 1 in a corner
        float near = mix(exp(-1.5 * away), 1. - .7 * smoothstep(.5, 1., away), isPad);
        near *= 1. + .3 * (1. - clamp(vPlace.y / halfSize.z, 0., 1.));
        totalEmissiveRadiance = mix(deep, hot, clamp(near, 0., 1.)) * (light * level * (.22 + .95 * near) * mix(.006, 1., open));
        totalEmissiveRadiance += texture2D(spill, vMapUv).rgb * diffuseColor.rgb * (1.1 * (1. - light));
        // What the eye sees is a little way inside. This pass looks "reach" mm in: near the skin there is light; the middle is dark, for
        // the button is hollow underneath. So thin edges are bright and the middle is grey.
        vec3 inside = vPlace + refract(normalize(vLook), normalize(vOut), .71) * reach;
        vec3 skin = vec3(halfSize.xy - abs(inside.xz), halfSize.z - inside.y);
        float under = max(min(min(skin.x, skin.y), skin.z), 0.);
        float hollow = smoothstep(1.4, 2.4, min(skin.x, skin.y)) * smoothstep(1.6, 2.8, skin.z);
        vec3 body = mix(vec3(.33, .38, .40), vec3(1.27, 1.42, 1.58), exp(-under / 1.35)) * (1. - .6 * hollow);
        // Light goes right through the thinnest parts.
        vec2 side = halfSize.xy - abs(vPlace.xz);
        float rim = exp(-(max(min(side.x, side.y), 0.) + max(halfSize.z - vPlace.y, 0.)) / 1.1);
        totalEmissiveRadiance += diffuseColor.rgb * vec3(1., .88, .74) * ((.24 * rim + .03) * open * (1. - light));
        diffuseColor.rgb *= mix(vec3(1.), body, open);
        // The lamp under it outshines what the rubber mirrors of the desk's light.
        diffuseColor.rgb *= mix(vec3(1.), mix(deep, hot, .5) * .5, light * open);`);
  };
  return { material: m, light: own.light };
}

/** Light that lit buttons throw round them: a small picture of the panel, painted again when the lights change. */
export class Spill {
  constructor(panel) {
    this.scale = 0.5;
    this.panel = panel;
    this.canvas = new OffscreenCanvas(panel.w * this.scale, panel.h * this.scale);
    this.texture = new THREE.CanvasTexture(this.canvas);
    this.texture.colorSpace = THREE.SRGBColorSpace;
    this.texture.flipY = false;
    shared.spill.value = this.texture;
    this.last = null;
  }

  /** `buttons`: { pad, light, box: [u0, v0, u1, v1] } */
  paint(buttons) {
    const lit = buttons.filter((b) => b.light > 0);
    const key = JSON.stringify(lit);
    if (key === this.last) return;
    this.last = key;
    const c = this.canvas.getContext('2d'), { width, height } = this.canvas;
    c.globalCompositeOperation = 'source-over';
    c.filter = 'none';
    c.fillStyle = '#000';
    c.fillRect(0, 0, width, height);
    c.globalCompositeOperation = 'lighter';
    for (const { pad, light, box: [a, b, d, e] } of lit) {
      for (const [blur, k] of [[4, 0.9], [17, 0.6]]) {   // close to the button, and a faint wide one
        c.filter = `blur(${blur}px)`;
        c.fillStyle = pad ? `rgba(255,84,28,${k * light})` : `rgba(255,140,30,${k * 0.75 * light})`;
        c.fillRect(a * width, b * height, (d - a) * width, (e - b) * height);
      }
    }
    this.texture.needsUpdate = true;
  }
}

/** Lets the plate show the leaked light, on its lettering and a little on its bare paint. Where it is pure black it is cut out. */
export function showSpill(material) {
  material.onBeforeCompile = (s) => {
    s.uniforms.spill = shared.spill;
    s.fragmentShader = s.fragmentShader
      .replace('#include <common>', '#include <common>\nuniform sampler2D spill;')
      .replace('#include <emissivemap_fragment>', 'totalEmissiveRadiance += texture2D(spill, vMapUv).rgb * (diffuseColor.rgb + .05);')
      .replace('#include <lights_physical_fragment>', `#include <lights_physical_fragment>
        float solid = smoothstep(.0004, .0025, diffuseColor.g);
        material.specularF90 *= solid;
        material.specularColor *= solid;
        material.specularColorBlended *= solid;
        material.clearcoat *= solid;`);
  };
}
