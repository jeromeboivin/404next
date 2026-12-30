// The unit's lettering and display, painted from the emulator's own drawing of the panel.
import * as THREE from 'three';

export const PANEL = { x: 6, y: 200, w: 936, h: 1378 };   // the top panel in the drawing, as in model/unit.py
const ASSETS = '/crates/four0four-next-emu/assets/';
const SCALE = 4;                                          // pixels per unit of the drawing

const PALE = '#cfd4dc';
const RUBBER = '#e3ebf0';                                  // milky, and a little cold beside the plate's ink
const FLAT = { body: '#0b0b0d', plate: '#0b0b0d', cap: RUBBER, capdark: RUBBER, round: RUBBER, pad: '#25262a', padrim: RUBBER, chrome: '#d9dbdf' };

async function base64(url) {
  const bytes = new Uint8Array(await (await fetch(url)).arrayBuffer());
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

/** Draws an SVG document's part `box` on a canvas. */
async function raster(doc, box, scale, fonts) {
  const svg = doc.documentElement;
  svg.setAttribute('viewBox', `${box.x} ${box.y} ${box.w} ${box.h}`);
  svg.setAttribute('width', box.w * scale);
  svg.setAttribute('height', box.h * scale);
  svg.setAttribute('preserveAspectRatio', 'none');
  const style = doc.createElementNS('http://www.w3.org/2000/svg', 'style');
  style.textContent = fonts;
  svg.prepend(style);
  const url = URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(doc)], { type: 'image/svg+xml' }));
  const image = new Image();
  image.src = url;
  await image.decode();
  const canvas = new OffscreenCanvas(box.w * scale, box.h * scale);
  canvas.getContext('2d').drawImage(image, 0, 0);
  URL.revokeObjectURL(url);
  return canvas;
}

function texture(canvas, renderer) {
  const t = new THREE.CanvasTexture(canvas);
  t.colorSpace = THREE.SRGBColorSpace;
  t.flipY = false;                                        // as glTF counts its texture rows
  t.anisotropy = renderer.capabilities.getMaxAnisotropy();
  return t;
}

/** The drawing with flat colours: light and shade are the renderer's work, not the paint's. */
function flat(text, colours) {
  for (const [id, colour] of Object.entries(colours)) text = text.replaceAll(`url(#${id})`, colour);
  const doc = new DOMParser().parseFromString(text, 'image/svg+xml');
  doc.querySelectorAll('[opacity="0.10"], g[id^="knob-"], #back, #front, #led-peak, #illumination, #display').forEach((e) => e.remove());
  // The real panel writes these two at the top of their pads.
  for (const t of doc.querySelectorAll('text')) {
    if (t.textContent === 'HOLD') t.setAttribute('y', 1153);
    if (t.textContent === 'SUB PAD') t.setAttribute('y', 1411);
  }
  return doc;
}

const isButton = (e) => e.closest('g[id^="btn-"]');

/** Sets the names of the effects round their arc, and the arc itself, as on the real panel (effects.json). */
function roundEffects(doc, effects) {
  const { names, line, middle } = effects;
  for (const t of doc.querySelectorAll('text')) {
    if (+t.getAttribute('x') !== 792 || +t.getAttribute('font-size') !== 10.5) continue;
    const [cx, cy, r] = names.circle;
    t.setAttribute('x', cx + Math.sqrt(r ** 2 - (+t.getAttribute('y') - 3.5 - cy) ** 2));
  }
  for (const e of doc.querySelectorAll('line[x1="776"][x2="788"], rect[x="184"][y="502"]')) e.remove();
  const [cx, cy, r] = line.circle;
  const at = (dy, side, radius = r) => `${middle + side * (cx - middle + Math.sqrt(radius ** 2 - dy ** 2))} ${cy + dy}`;
  const [left, right] = doc.querySelectorAll('path[d^="M 204 506"], path[d^="M 752 506"]');
  for (const [path, side] of [[left, -1], [right, 1]]) path.setAttribute('d', `M ${at(-line.half, side)} A ${r} ${r} 0 0 ${side > 0 ? 1 : 0} ${at(line.half, side)}`);
  const block = right.cloneNode();                        // the thick part, beside MFX
  const [a, b] = line.block;
  block.setAttribute('d', `M ${at(a, 1, r - 3)} A ${r - 3} ${r - 3} 0 0 1 ${at(b, 1, r - 3)}`);
  block.setAttribute('stroke-width', 9);
  right.after(block);
}

/** The plate: everything but the controls. */
function plate(text, effects) {
  const doc = flat(text, FLAT);
  roundEffects(doc, effects);
  // Each button stands in a hole a little wider than itself.
  for (const button of doc.querySelectorAll('g[id^="btn-"]')) {
    const shape = button.querySelector('rect, circle');
    const n = (k) => +shape.getAttribute(k);
    const hole = doc.createElementNS('http://www.w3.org/2000/svg', shape.tagName === 'circle' ? 'circle' : 'path');
    if (shape.tagName === 'circle') Object.entries({ cx: n('cx'), cy: n('cy'), r: n('r') + 4 }).forEach(([k, v]) => hole.setAttribute(k, v));
    else {
      const [x, w, up, down] = effects.buttons[button.id.slice(4)] ?? [n('x'), n('width'), 0, 0];
      const [l, r, t, b] = [x - 1, x + w + 1, n('y') - 1, n('y') + n('height') + 1];
      hole.setAttribute('d', `M ${l + up} ${t} H ${r + up} L ${r + down} ${b} H ${l + down} Z`);
      for (const [k, v] of [['stroke', '#000'], ['stroke-width', 7], ['stroke-linejoin', 'round']]) hole.setAttribute(k, v);
    }
    hole.setAttribute('fill', '#000');
    button.replaceWith(hole);
  }
  for (const e of doc.querySelectorAll('rect, circle')) {
    const [x, y, r] = ['x', 'cy', 'r'].map((k) => +e.getAttribute(k));
    // The case and its slots, the screws and the display's ring are modelled.
    if ((e.tagName === 'rect' && (x < 40 || x > 920)) || (e.tagName === 'circle' && (r >= 100 || y === 272 || y === 1495))) e.remove();
  }
  const back = doc.createElementNS('http://www.w3.org/2000/svg', 'rect');
  for (const [k, v] of Object.entries({ x: PANEL.x, y: PANEL.y, width: PANEL.w, height: PANEL.h, fill: FLAT.plate })) back.setAttribute(k, v);
  doc.querySelector('#top').prepend(back);
  return doc;
}

/** The buttons: what is printed on them, on the rubber's colour, wherever one may reach. */
function caps(text, effects) {
  const doc = flat(text, FLAT);
  for (const e of doc.querySelectorAll('#top rect, #top circle, #top path')) {
    const button = isButton(e);
    const window = e.getAttribute('x') === '725';         // the frame drawn on EXT SOURCE
    if (!(button && /^btn-\d+$/.test(button.id)) && !window) e.remove();
  }
  const add = (attributes, before) => {
    const e = doc.createElementNS('http://www.w3.org/2000/svg', 'rect');
    for (const [k, v] of Object.entries(attributes)) e.setAttribute(k, v);
    before.before(e);
  };
  const first = doc.querySelector('#top').firstElementChild;
  add({ x: PANEL.x, y: PANEL.y, width: PANEL.w, height: PANEL.h, fill: FLAT.cap }, first);
  for (const pad of doc.querySelectorAll('g[id^="btn-"]')) {
    const [rim, window] = pad.querySelectorAll('rect');
    if (!window) continue;
    // The film leaves a narrow frame of bare rubber, which goes on down the pad's sides.
    const [x, y, w, h] = ['x', 'y', 'width', 'height'].map((k) => +rim.getAttribute(k));
    for (const [k, v] of Object.entries({ x: x - 6, y: y - 6, width: w + 12, height: h + 12, rx: 0 })) rim.setAttribute(k, v);
    for (const [k, v] of Object.entries({ x: x + 10, y: y + 10, width: w - 20, height: h - 20, rx: 4, stroke: 'none' })) window.setAttribute(k, v);
  }
  for (const t of doc.querySelectorAll('text')) {
    const y = +t.getAttribute('y');
    if (y > 506 && y < 796 && effects.labels[t.textContent]) {
      t.setAttribute('x', effects.labels[t.textContent]);
      t.setAttribute('font-style', 'italic');
    }
    if (/^\d+$/.test(t.textContent) && +t.getAttribute('font-size') === 24) {
      t.setAttribute('fill', RUBBER);          // clear in the film: the rubber shows through
      t.setAttribute('x', +t.getAttribute('x') - 4);
      t.setAttribute('y', +t.getAttribute('y') + 3);
    }
    if (t.textContent === 'SHIFT') add({ x: 786, y: 1047, width: 34, height: 26, rx: 3, fill: '#17181b' }, t);
  }
  return doc;
}

export async function panelTextures(renderer) {
  const [text, effects] = await Promise.all([fetch(ASSETS + 'panel.svg').then((r) => r.text()), fetch('/tutorials/effects.json').then((r) => r.json())]);
  const [regular, bold] = await Promise.all(['Regular', 'Bold'].map((w) => base64(`${ASSETS}fonts/RobotoCondensed-${w}.ttf`)));
  const fonts = [['normal', regular], ['bold', bold]]
    .map(([w, d]) => `@font-face{font-family:"Roboto Condensed";font-weight:${w};src:url(data:font/ttf;base64,${d})}`).join('');
  const [p, c] = [plate(text, effects), caps(text, effects)];
  return {
    plate: texture(await raster(p, PANEL, SCALE, fonts), renderer),
    caps: texture(await raster(c, PANEL, SCALE, fonts), renderer),
    fonts,
  };
}

// ---- the display ----------------------------------------------------------------------------------------------------

const ROUND = { x: 478, y: 650, r: 148 };                 // the display's glass in the drawing
const DIGITS = [390, 452, 514].map((x) => ({ x, y: 612, w: 46, h: 78 }));

/** The seven segments, bit 0 = a to bit 6 = g, then the dot, as polygons in a digit's box of 46 x 78. */
const SEGMENTS = (() => {
  const w = 46, h = 78, t = 8.5, g = 1.1, m = h / 2;
  const across = (y) => [[t / 2 + g, y], [t + g, y - t / 2], [w - t - g, y - t / 2], [w - t / 2 - g, y], [w - t - g, y + t / 2], [t + g, y + t / 2]];
  const down = (x, a, b) => [[x, a + g], [x + t / 2, a + t / 2 + g], [x + t / 2, b - t / 2 - g], [x, b - g], [x - t / 2, b - t / 2 - g], [x - t / 2, a + t / 2 + g]];
  const [l, r, top, low] = [t / 2, w - t / 2, t / 2, h - t / 2];
  return [across(top), down(r, top, m), down(r, m, low), across(low), down(l, m, low), down(l, top, m), across(m)];
})();

/** Paints the display: `segments` are three bytes, `blue` and `red` the levels of the light round it, 0 to 1. */
export function displayTexture(renderer) {
  const size = 1024, s = size / (2 * ROUND.r);
  const canvas = new OffscreenCanvas(size, size);
  const c = canvas.getContext('2d');
  const t = texture(canvas, renderer);
  const paint = ({ segments, blue = 1, red = 0 }) => {
    c.setTransform(s, 0, 0, s, (ROUND.r - ROUND.x) * s, (ROUND.r - ROUND.y) * s);
    c.globalCompositeOperation = 'source-over';
    c.fillStyle = '#04050b';
    c.fillRect(300, 480, 360, 360);
    c.globalCompositeOperation = 'lighter';
    const light = (x, y, r, [R, G, B], k) => {
      const f = c.createRadialGradient(x, y, 0, x, y, r);
      for (const [at, a] of [[0, 1], [0.35, 0.55], [0.7, 0.2], [1, 0]]) f.addColorStop(at, `rgba(${R},${G},${B},${a * k})`);
      c.fillStyle = f;
      c.fillRect(300, 480, 360, 360);
    };
    for (const [level, wide, hot] of [[blue, [34, 58, 235], [150, 180, 255]], [red, [220, 40, 16], [255, 150, 110]]]) {
      if (!level) continue;
      light(ROUND.x, ROUND.y, 190, wide, 0.55 * level);
      for (const y of [ROUND.y - 141, ROUND.y + 141]) {   // one lamp above, one below
        light(ROUND.x, y, 125, wide, 0.75 * level);
        light(ROUND.x, y, 34, hot, 0.9 * level);
      }
    }
    c.globalCompositeOperation = 'source-over';
    c.fillStyle = '#0a0304';
    c.beginPath();
    c.roundRect(368, 598, 220, 106, 5);
    c.fill();
    DIGITS.forEach((d, i) => {
      c.save();
      c.transform(1, 0, -0.1, 1, d.x + 4, d.y);           // the digits lean
      const draw = (on, path) => {
        c.fillStyle = on ? '#ff2a18' : '#250907';
        c.shadowColor = on ? 'rgba(255,40,20,0.9)' : 'transparent';
        c.shadowBlur = on ? 10 * s : 0;
        c.beginPath();
        path();
        c.fill();
        if (on) {
          c.shadowBlur = 0;
          c.fillStyle = 'rgba(255,150,120,0.45)';
          c.fill();
        }
      };
      SEGMENTS.forEach((points, bit) => draw(segments[i] >> bit & 1, () => points.forEach(([x, y], k) => (k ? c.lineTo(x, y) : c.moveTo(x, y)))));
      draw(segments[i] >> 7 & 1, () => c.arc(54, 74, 4.2, 0, 7));
      c.restore();
    });
    c.fillStyle = '#dfe4f4';
    c.font = 'bold 18px "Roboto Condensed"';
    c.textAlign = 'center';
    c.fillText('BPM / VALUE', ROUND.x, 739);
    t.needsUpdate = true;
  };
  return { texture: t, paint };
}

// ---- the memory cards -----------------------------------------------------------------------------------------------

/** What is written by hand on the label: strokes in a box 1 wide and 1 high, for each letter. */
const HAND = {
  B: [[[0.1, 0], [0.12, 1]], [[0.1, 0.02], [0.7, 0.12], [0.62, 0.42], [0.15, 0.48]], [[0.15, 0.48], [0.85, 0.6], [0.75, 0.95], [0.1, 1]]],
  E: [[[0.8, 0.02], [0.14, 0.05], [0.1, 0.98], [0.85, 0.94]], [[0.12, 0.5], [0.66, 0.46]]],
  A: [[[0.02, 1], [0.48, 0], [0.92, 1.02]], [[0.2, 0.66], [0.78, 0.62]]],
  T: [[[0, 0.06], [0.98, 0]], [[0.5, 0.04], [0.46, 1]]],
  S: [[[0.86, 0.12], [0.5, 0], [0.14, 0.2], [0.3, 0.45], [0.74, 0.58], [0.82, 0.85], [0.42, 1.02], [0.06, 0.86]]],
};

/** The label of the card that lies face up, and the small print on the back of the other. No real brand. */
export function cardTextures(renderer) {
  const s = 40, sans = '"Roboto Condensed"';              // pixels per mm
  const label = new OffscreenCanvas(20.4 * s, 28 * s);
  let c = label.getContext('2d');
  c.scale(s, s);
  const write = (text, x, y, size, colour, weight = 'bold', align = 'left') => {
    c.font = `${weight} ${size}px ${sans}`;
    c.fillStyle = colour;
    c.textAlign = align;
    c.fillText(text, x, y);
  };
  const area = (colour, x, y, w, h) => { c.fillStyle = colour; c.fillRect(x, y, w, h); };
  area('#14171d', 0, 0, 20.4, 28);
  area('#e8a020', 0, 0, 20.4, 5.6);
  write('LO-FI', 2.6, 4.3, 3.9, '#14171d');
  c.beginPath();                                          // which way in
  for (const [x, y] of [[15.6, 2.0], [16.7, 3.9], [14.5, 3.9]]) c.lineTo(x, y);
  c.fill();
  write('32', 2.6, 14.4, 8.6, '#f2f2ee');
  write('GB', 11.2, 14.4, 4.0, '#f2f2ee');
  write('MEMORY CARD', 2.7, 17.0, 1.75, '#b9bcc2', 'normal');
  write('90', 18.6, 9.4, 2.6, '#e8a020', 'bold', 'right');
  write('MB/s', 18.6, 11.0, 1.4, '#e8a020', 'normal', 'right');
  c.save();
  c.translate(1.5, 8.4);
  c.rotate(-Math.PI / 2);
  write('LOCK', 0, 0, 1.2, '#b9bcc2', 'normal', 'center');
  c.restore();
  area('#e9e6dc', 1.6, 19.2, 17.2, 7);
  c.strokeStyle = '#1b2a6b';
  c.lineWidth = 0.42;
  c.lineCap = c.lineJoin = 'round';
  [...'BEATS'].forEach((letter, i) => {
    for (const stroke of HAND[letter]) {
      c.beginPath();
      const at = stroke.map(([x, y]) => [3.0 + i * 3.0 + x * 2.2, 20.8 + 0.25 * Math.sin(i * 2.1) + y * 3.7]);
      const straight = letter === 'A' || letter === 'T';
      c.moveTo(...at[0]);
      for (let k = 1; k < at.length - 1; k++) {
        if (straight) c.lineTo(...at[k]);
        else c.quadraticCurveTo(...at[k], ...(k === at.length - 2 ? at[k + 1] : at[k].map((v, n) => (v + at[k + 1][n]) / 2)));
      }
      c.lineTo(...at.at(-1));
      c.stroke();
    }
  });

  const back = new OffscreenCanvas(18 * s, 20 * s);
  c = back.getContext('2d');
  c.scale(s, s);
  area('#232326', 0, 0, 18, 20);
  write('404NEXT', 1, 15.2, 2.2, '#8a8c92');
  write('32GB  3.3V', 1, 17.2, 1.3, '#77797f', 'normal');
  write('LF32-0404-26', 1, 18.8, 1.3, '#77797f', 'normal');
  return { label: texture(label, renderer), back: texture(back, renderer) };
}
