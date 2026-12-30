// A tutorial's film as a function of time: from film.json and the sessions' records (session.py) to the state of the unit,
// the touch dots and the caption at one moment. The camera stays where it is. Nothing here depends on a clock, so any piece can be drawn alone.
import { VIEWS } from './shots.js';

const ease = (t) => (t <= 0 ? 0 : t >= 1 ? 1 : t * t * (3 - 2 * t));
const id = (name) => name.toLowerCase().replace(/[^a-z0-9]+/g, '-');

const NEAR = 0.5, LEAVE = 0.35;                           // s a dot takes to come, and to go
const GLIDE = 1.5;                                        // s between two presses within which it goes from one to the other
const VOLUME = 0.68;
const DIP = 0.2;                                          // s the picture takes to go dark where time is left out, and to come back

/** The last item whose time isn't after t. */
function last(items, t, time) {
  let a = 0, b = items.length;
  while (a < b) {
    const m = (a + b) >> 1;
    if (time(items[m]) <= t) a = m + 1; else b = m;
  }
  return items[a - 1];
}

/** What fingers do in a session: `[{ on, a, b }]`, a control and the machine time it is held or turned. */
function touches(states, end) {
  const down = new Map(), found = [];
  let knobs = states[0][3], moving = [null, null, null];
  for (const [t, , held, now] of states) {
    for (const name of held) if (!down.has(name)) down.set(name, t);
    for (const [name, a] of down) if (!held.includes(name)) (found.push({ on: id(name), a, b: t }), down.delete(name));
    now.forEach((v, i) => {
      if (v === knobs[i]) return;
      if (moving[i] && t - moving[i].b < 0.3) moving[i].b = t;
      else found.push(moving[i] = { on: `ctrl-${i + 1}`, knob: i, a: t - 0.01, b: t });
    });
    knobs = now;
  }
  for (const [name, a] of down) found.push({ on: id(name), a, b: end });
  found.sort((x, y) => x.a - y.a);
  // One that is held while another is used is the other hand's.
  for (const x of found) x.hand = found.some((y) => y !== x && y.a > x.a && y.b < x.b) ? 1 : 0;
  return found;
}

export class Film {
  constructor(film, sessions) {
    Object.assign(this, film);
    this.sessions = sessions;
    for (const clip of this.clips) {
      const { states, end } = sessions[clip.session];
      // The clip's own: what happened just before it isn't seen.
      clip.touches = touches(states, end).filter(({ a }) => a >= clip.from - 0.005 && a <= clip.from + clip.long);
    }
  }

  /** Where time is left out. The camera is still, so the cut wouldn't be seen: the picture goes dark for a moment. */
  #cut(t) {
    return this.clips.reduce((k, c, i) => {
      const was = this.clips[i - 1];
      if (!was || (was.session === c.session && Math.abs(was.from + was.long - c.from) < 0.05)) return k;
      return Math.min(k, ease(Math.abs(t - c.at) / DIP));
    }, 1);
  }

  /** `where(name, turned)` gives a control's place, for the dots. */
  at(t) {
    const clip = last(this.clips, t + 1e-6, (c) => c.at) ?? this.clips[0], m = clip.from + t - clip.at;
    const [, lights, , knobs, segments] = last(this.sessions[clip.session].states, m, (s) => s[0]);
    const held = {};
    for (const { on, a, b, knob } of clip.touches) if (knob === undefined) held[on] = Math.max(held[on] ?? 0, Math.min(ease((m - a + 0.03) / 0.05), 1 - ease((m - b) / 0.08)));
    const state = {
      lights: Object.fromEntries(Object.entries(lights).map(([n, v]) => [id(n), Math.min(1, Math.round(v * 4) / 4)])),
      held,
      knobs: { volume: VOLUME, 'ctrl-1': knobs[0], 'ctrl-2': knobs[1], 'ctrl-3': knobs[2] },
      display: { segments, blue: 1, red: 0 },
    };
    const caption = this.captions.map((c) => ({ keys: c.keys, k: Math.min(ease((t - c.at) / 0.25), ease((c.at + c.long - t) / 0.3)) })).find((c) => c.k > 0);
    return { state, dots: this.#dots(clip, m, knobs), caption, camera: VIEWS[this.view], fade: Math.min(ease((this.long - t) / 1.2), this.#cut(t)) };
  }

  #dots(clip, m, knobs) {
    const dots = [];
    for (const hand of [0, 1]) {
      const mine = clip.touches.filter((x) => x.hand === hand);
      const n = mine.findLastIndex((x) => x.a <= m), now = mine[n], next = mine[n + 1];
      const place = (x) => ({ on: x.on, knob: x.knob === undefined ? undefined : knobs[x.knob] });
      if (now && m <= now.b) dots.push({ from: place(now), to: place(now), k: 1, alpha: 1, press: Math.min(1, (m - now.a) / 0.06) });
      else if (now && next && next.a - now.b < GLIDE) {
        const left = next.a - now.b;
        dots.push({ from: place(now), to: place(next), k: ease((m - now.b - left * 0.15) / (left * 0.7)), alpha: 1, press: Math.max(0, 1 - (m - now.b) / 0.1) });
      } else {
        if (now && m - now.b < LEAVE) dots.push({ from: place(now), to: place(now), k: 1, alpha: 1 - ease((m - now.b) / LEAVE), press: Math.max(0, 1 - (m - now.b) / 0.1) });
        if (next && next.a - m < NEAR) dots.push({ from: place(next), to: place(next), k: 1, alpha: ease(1 - (next.a - m) / NEAR), press: 0 });
      }
    }
    return dots;
  }
}
