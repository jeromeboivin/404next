// What isn't on the desk: the dots that stand for fingers, and the caption that names a combination of buttons.
import * as THREE from 'three';

function texture(canvas, renderer) {
  const t = new THREE.CanvasTexture(canvas);
  t.colorSpace = THREE.NoColorSpace;
  t.anisotropy = renderer.capabilities.getMaxAnisotropy();
  return t;
}

/** A finger's touch: a pale disc, seen through, with a brighter edge. */
export function dotTexture(renderer) {
  const c = new OffscreenCanvas(256, 256), g = c.getContext('2d');
  const f = g.createRadialGradient(128, 128, 0, 128, 128, 124);
  for (const [at, a] of [[0, 0.16], [0.7, 0.12], [0.8, 0.2], [0.86, 0.85], [0.95, 0.85], [1, 0]]) f.addColorStop(at, `rgba(196,228,255,${a})`);
  g.fillStyle = f;
  g.fillRect(0, 0, 256, 256);
  return texture(c, renderer);
}

/** The caption, painted only when its keys change. Its colours are the picture's own, already multiplied by how solid they are. */
export function captionTexture(renderer, width, height) {
  const canvas = new OffscreenCanvas(width, height), g = canvas.getContext('2d'), s = height / 1080;
  const t = texture(canvas, renderer);
  t.premultiplyAlpha = true;
  t.generateMipmaps = false;
  t.minFilter = THREE.LinearFilter;
  let shown = '';
  const paint = (keys) => {
    if (shown === keys.join()) return;
    shown = keys.join();
    g.setTransform(s, 0, 0, s, 0, 0);
    g.clearRect(0, 0, width / s, height / s);
    g.font = 'bold 44px "Roboto Condensed"';
    g.textBaseline = 'middle';
    g.textAlign = 'center';
    const PAD = 30, PLUS = 64, H = 84, wide = keys.map((k) => g.measureText(k).width + 2 * PAD);
    // On the table, right of the unit seen from above: over the unit, it would hide what is pressed.
    let x = 1590 - (wide.reduce((a, b) => a + b, 0) + PLUS * (keys.length - 1)) / 2;
    const y = 690;
    keys.forEach((k, i) => {
      if (i) {
        g.fillStyle = 'rgba(255,255,255,0.9)';
        g.shadowColor = 'rgba(0,0,0,0.8)';
        g.shadowBlur = 14 * s;
        g.fillText('+', x + PLUS / 2, y);
        x += PLUS;
      }
      g.shadowColor = 'rgba(0,0,0,0.55)';
      g.shadowBlur = 24 * s;
      g.fillStyle = 'rgba(236,231,222,0.96)';
      g.beginPath();
      g.roundRect(x, y - H / 2, wide[i], H, 14);
      g.fill();
      g.shadowColor = 'transparent';
      g.fillStyle = '#1a1614';
      g.fillText(k, x + wide[i] / 2, y + 3);
      x += wide[i];
    });
    t.needsUpdate = true;
  };
  return { texture: t, paint };
}
