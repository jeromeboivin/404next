// What the browser runs for render.mjs: draws the pictures asked for, and sends them back.
import { Film } from './film.js';
import { Desk } from './scene.js';
import { BARS, EXPOSURE, VIEWS } from './shots.js';

const ask = Object.fromEntries(new URLSearchParams(location.search));
const [width, height] = (ask.size ?? '1920x1080').split('x').map(Number);
const samples = +(ask.samples ?? 32);
const say = (what) => fetch('/say', { method: 'POST', body: what });

const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
const ease = (t) => t * t * (3 - 2 * t);

async function main() {
  const desk = new Desk(document.querySelector('#view'), width, height);
  await desk.load('/out/tutorials/scene.glb');
  desk.set(BARS);
  const pixels = new Uint8Array(width * height * 4);
  if (ask.mode === 'film') {
    await film(desk, pixels);
  } else if (ask.mode === 'stills') {
    for (const name of ask.shots.split(',')) {
      const started = performance.now();
      desk.look(VIEWS[name]);
      desk.render(samples, EXPOSURE);
      desk.pixels(pixels);
      await fetch(`/still?name=${name}&size=${width}x${height}`, { method: 'POST', body: pixels });
      await say(`${name}: ${((performance.now() - started) / 1000).toFixed(1)} s, ${samples} passes`);
    }
  } else {
    // A clip like a tutorial's: from overhead down to the display, the lights and digits changing.
    const frames = +ask.frames;
    const times = [];
    const { overhead: a, display: b } = VIEWS;
    for (let f = 0; f < frames; f++) {
      const started = performance.now();
      const t = ease(f / (frames - 1));
      desk.set({ ...BARS, lights: { ...BARS.lights, rec: f % 16 < 8 ? 1 : 0 }, held: { 5: f % 30 < 6 ? 1 : 0 },
        knobs: { ...BARS.knobs, 'ctrl-3': 0.5 - 0.3 * t }, display: { segments: [0, 0, f % 30 < 15 ? 0x7f : 0x66] } });
      desk.look({ from: mix(a.from, b.from, t), to: mix(a.to, b.to, t), fov: a.fov + (b.fov - a.fov) * t, lens: 2, up: mix(a.up, [0, 0.6, 0.8], t) });
      desk.render(samples, EXPOSURE);
      desk.pixels(pixels);
      await fetch('/frame', { method: 'POST', body: pixels });
      times.push(performance.now() - started);
    }
    times.shift();                                        // the first one also uploads everything
    times.sort((x, y) => x - y);
    const mean = times.reduce((s, x) => s + x, 0) / times.length;
    await say(`${frames} frames of ${width}x${height}, ${samples} passes: ${(mean / 1000).toFixed(3)} s a frame (slowest ${(times.at(-1) / 1000).toFixed(3)} s)`);
  }
}

/** The pieces of a tutorial's film that are wanted. A picture just like one of the last few isn't drawn again. */
async function film(desk, fresh) {
  const get = (name) => fetch(`/film/${name}`).then((r) => r.json());
  const plan = await get('film.json'), names = [...new Set(plan.clips.map((c) => c.session))];
  const sessions = Object.fromEntries(await Promise.all(names.map(async (n) => [n, await get(`sessions/${n}.json`)])));
  const f = new Film(plan, sessions), frames = +ask.frames, piece = +ask.piece, kept = new Map();
  let drawn = 0, sent = 0;
  const started = performance.now();
  for (const n of ask.wanted ? ask.wanted.split(',').map(Number) : []) {
    await fetch(`/piece?n=${n}`, { method: 'POST' });
    for (let i = n * piece; i < Math.min(frames, (n + 1) * piece); i++) {
      const now = f.at(i / 30), key = JSON.stringify(now, (_, v) => (typeof v === 'number' ? Math.round(v * 1e4) / 1e4 : v));
      let pixels = kept.get(key);
      if (pixels) kept.delete(key);
      else {
        pixels = kept.size >= 8 ? kept.get(kept.keys().next().value) : new Uint8Array(fresh.length);
        if (kept.size >= 8) kept.delete(kept.keys().next().value);
        desk.set(now.state);
        desk.show(now.dots, now.caption, now.fade);
        desk.look(now.camera);
        desk.render(samples, EXPOSURE);
        desk.pixels(pixels);
        drawn++;
      }
      kept.set(key, pixels);
      await fetch('/frame', { method: 'POST', body: pixels });
      sent++;
    }
    await fetch('/pieced', { method: 'POST' });
    await say(`piece ${n}: ${sent} frames, ${drawn} of them drawn, ${((performance.now() - started) / 1000).toFixed(0)} s`);
  }
}

main().then(() => fetch('/done', { method: 'POST', body: '' }), (e) => fetch('/done', { method: 'POST', body: String(e.stack ?? e) }));
