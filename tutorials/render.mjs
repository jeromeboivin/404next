// Renders pictures, a test clip or a tutorial's film of the scene in headless Chrome, on the graphics chip.
//
// usage: node tutorials/render.mjs stills [--shots overhead,beauty,display,pads] [--samples 64] [--size 1920x1080]
//        node tutorials/render.mjs clip [--frames 60] [--samples 16] [--size 1920x1080]
//        node tutorials/render.mjs film --name loop-trim [--samples 16] [--size 1920x1080] [--from 0] [--to 200]
// The film (from session.py's film.json) is drawn in pieces of 10 s, in out/tutorials/<name>/pieces-<size>/. A piece that is newer than all it is
// made from is kept, so a stopped run carries on. Once they are all there: out/tutorials/<name>/picture-<size>.mp4.
// Needs out/tutorials/scene.glb (tutorials/README.md), Google Chrome and ffmpeg. Writes to out/tutorials/.
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { mkdtemp, mkdir, readdir, readFile, rename, rm, stat, writeFile } from 'node:fs/promises';
import { once } from 'node:events';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const out = path.join(root, 'out/tutorials');
const SERVED = ['/tutorials/', '/out/tutorials/scene.glb', '/film/', '/crates/four0four-next-emu/assets/'];
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.svg': 'image/svg+xml', '.json': 'application/json', '.glb': 'model/gltf-binary', '.ttf': 'font/ttf' };

const [mode, ...rest] = process.argv.slice(2);
if (!['stills', 'clip', 'film'].includes(mode)) {
  console.error('usage: node tutorials/render.mjs stills|clip|film [--name script] [--from s] [--to s] [--shots a,b] [--frames n] [--samples n] [--size WxH]');
  process.exit(2);
}
const ask = { mode, shots: 'overhead,beauty,display,pads', frames: '60', samples: mode === 'stills' ? '64' : '16', size: '1920x1080' };
for (let i = 0; i < rest.length; i += 2) ask[rest[i].replace(/^--/, '')] = rest[i + 1];

const X264 = ['-c:v', 'libx264', '-crf', '17', '-preset', 'veryfast', '-pix_fmt', 'yuv420p'];
const encode = (size, output) => {
  const p = spawn('ffmpeg', ['-v', 'error', '-y', '-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', size, '-r', '30', '-i', '-', ...output], { stdio: ['pipe', 'inherit', 'inherit'] });
  p.finished = once(p, 'exit').then(([code]) => { if (code) throw new Error(`ffmpeg: exit status ${code}`); });
  return p;
};
const body = async (request) => { const parts = []; for await (const p of request) parts.push(p); return Buffer.concat(parts); };

let finish;
const done = new Promise((resolve) => { finish = resolve; });
await mkdir(path.join(out, 'stills'), { recursive: true });
const clip = mode === 'clip' ? encode(ask.size, [...X264, path.join(out, 'clip.mp4')]) : null;

// The film's pieces: 300 frames each, by their number.
const PIECE = 300, folder = path.join(out, ask.name ?? '', `pieces-${ask.size}`);
const pieceFile = (n) => path.join(folder, `${String(n).padStart(3, '0')}.mp4`);
let frames = 0, piece = null;
if (mode === 'film') {
  const film = path.join(out, ask.name, 'film.json');
  frames = Math.ceil(JSON.parse(await readFile(film)).long * 30);
  await mkdir(folder, { recursive: true });
  const sessions = path.join(out, ask.name, 'sessions'), code = path.join(root, 'tutorials');
  const from = [film, path.join(out, 'scene.glb'), ...(await readdir(sessions)).filter((f) => f.endsWith('.json')).map((f) => path.join(sessions, f)),
    ...(await readdir(code)).filter((f) => f.endsWith('.js')).map((f) => path.join(code, f))];
  const made = Math.max(...await Promise.all(from.map(async (f) => (await stat(f)).mtimeMs)));
  const wanted = [];
  for (let n = Math.floor((ask.from ?? 0) * 30 / PIECE); n * PIECE < Math.min(frames, (ask.to ?? 1e9) * 30); n++) {
    const there = await stat(pieceFile(n)).catch(() => null);
    if (!there || there.mtimeMs < made) wanted.push(n);
  }
  Object.assign(ask, { frames, piece: PIECE, wanted: wanted.join() });
}

const server = createServer(async (request, response) => {
  const url = new URL(request.url, 'http://localhost');
  try {
    if (request.method === 'POST') {
      const data = await body(request);
      if (url.pathname === '/say') console.log(data.toString());
      if (url.pathname === '/done') finish(data.toString());
      if (url.pathname === '/piece') {
        const n = url.searchParams.get('n'), part = pieceFile(n) + '.part';
        piece = encode(ask.size, [...X264, '-f', 'mp4', part]);
        piece.keep = () => rename(part, pieceFile(n));
      }
      if (url.pathname === '/frame' && !(piece ?? clip).stdin.write(data)) await once((piece ?? clip).stdin, 'drain');
      if (url.pathname === '/pieced') {
        piece.stdin.end();
        await piece.finished;
        await piece.keep();
        piece = null;
      }
      if (url.pathname === '/still') {
        const p = encode(url.searchParams.get('size'), ['-frames:v', '1', path.join(out, 'stills', path.basename(url.searchParams.get('name')) + '.png')]);
        p.stdin.end(data);
        await p.finished;
      }
      return response.end();
    }
    const file = path.posix.normalize(decodeURIComponent(url.pathname));
    if (!SERVED.some((s) => file.startsWith(s))) throw new Error('not served');
    const at = file.startsWith('/film/') ? path.join(out, ask.name, file.slice(6)) : path.join(root, file);
    response.setHeader('content-type', TYPES[path.extname(file)] ?? 'application/octet-stream');
    response.end(await readFile(at));
  } catch (e) {
    response.statusCode = 404;
    response.end(String(e));
  }
});
server.listen(0, '127.0.0.1');
await once(server, 'listening');

const profile = await mkdtemp(path.join(out, 'chrome-'));
const chrome = spawn('google-chrome', ['--headless=new', `--user-data-dir=${profile}`, '--use-angle=gl-egl', '--ignore-gpu-blocklist', '--no-first-run',
  '--disable-background-timer-throttling', '--enable-logging=stderr', '--v=-1',
  `http://127.0.0.1:${server.address().port}/tutorials/index.html?${new URLSearchParams(ask)}`], { stdio: ['ignore', 'ignore', 'pipe'] });
let log = '';
chrome.stderr.on('data', (d) => { log += d; });
chrome.on('exit', () => finish('Chrome stopped'));
const limit = setTimeout(() => finish('no answer within 4 hours'), 1.44e7);
const error = await done;
clearTimeout(limit);
chrome.removeAllListeners('exit');
chrome.kill();
await once(chrome, 'exit');
server.close();
if (clip) {
  clip.stdin.end();
  await clip.finished;
}
if (piece) piece.stdin.destroy();
if (mode === 'film' && !error) {
  const all = Array.from({ length: Math.ceil(frames / PIECE) }, (_, n) => pieceFile(n));
  if ((await Promise.all(all.map((f) => stat(f).catch(() => null)))).every(Boolean)) {
    const list = path.join(folder, 'pieces.txt'), picture = path.join(out, ask.name, `picture-${ask.size}.mp4`);
    await writeFile(list, all.map((f) => `file '${f}'\n`).join(''));
    const p = spawn('ffmpeg', ['-v', 'error', '-y', '-f', 'concat', '-safe', '0', '-i', list, '-c', 'copy', picture], { stdio: 'inherit' });
    if ((await once(p, 'exit'))[0]) throw new Error('ffmpeg could not join the pieces');
    console.log(picture);
  }
}
await rm(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
const complaints = log.split('\n').filter((l) => l.includes('CONSOLE') && !l.includes('GPU stall'));
if (complaints.length) console.error(complaints.slice(0, 12).join('\n'));
if (error) {
  console.error(error);
  process.exitCode = 1;
}
