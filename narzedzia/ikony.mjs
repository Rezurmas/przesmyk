// Robi wszystkie ikony programu i obrazki instalatora z jednego rysunku `program/ui/ikona.js`. Uruchamiać tylko po zmianie rysunku.
// Każdy rozmiar jest rysowany osobno, a nie zmniejszany z dużego, więc mała ikona zostaje ostra.
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const DO = new URL('../program/icons/', import.meta.url), RYSUNEK = readFileSync(new URL('../program/ui/ikona.js', import.meta.url), 'utf8');
const EDGE = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe'].find(existsSync);
const profil = mkdtempSync(join(tmpdir(), 'przesmyk-ikony-')), spij = (ms) => new Promise((ok) => setTimeout(ok, ms));
const edge = spawn(EDGE, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profil}`, '--no-first-run', '--disable-extensions', '--force-device-scale-factor=1', 'about:blank'], { stdio: 'ignore' });
let port; for (let i = 0; !port && i < 200; i++) { await spij(50); try { port = readFileSync(join(profil, 'DevToolsActivePort'), 'utf8').split('\n')[0]; } catch {} }
const c = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json(), w = new WebSocket(c.webSocketDebuggerUrl); await new Promise((ok) => (w.onopen = ok));
let n = 0; const cz = new Map(); w.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id) { cz.get(m.id)(m.result || m); cz.delete(m.id); } };
const k = (method, params = {}) => new Promise((ok) => { cz.set(++n, ok); w.send(JSON.stringify({ id: n, method, params })); });
await k('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } });
await k('Runtime.evaluate', { expression: `${RYSUNEK};window.Ikona=Ikona` });
async function obraz(px, kropka) {
  const r = await k('Runtime.evaluate', { awaitPromise: true, returnByValue: true, expression: `(async()=>{document.body.style.margin=0;document.body.innerHTML='<div style="position:relative;width:${px}px;height:${px}px"></div>';const d=document.body.firstChild;Ikona.wstaw(d,${px});
    if(${kropka}){d.insertAdjacentHTML('beforeend','<svg style="position:absolute;inset:0" width="${px}" height="${px}" viewBox="0 0 16 16"><circle cx="12" cy="12" r="4" fill="#fff"/><circle cx="12" cy="12" r="3" fill="#D3401F"/></svg>')}await new Promise((o)=>requestAnimationFrame(()=>requestAnimationFrame(o)));return 1})()` });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description);
  await k('Emulation.setDeviceMetricsOverride', { width: Math.max(px, 64), height: Math.max(px, 64), deviceScaleFactor: 1, mobile: false });
  return Buffer.from((await k('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: px, height: px, scale: 1 } })).data, 'base64');
}
// Tauri bierze do okna pierwszy obraz z pliku, więc 32 piksele idą na początek
const ROZMIARY = [32, 16, 20, 24, 40, 48, 64, 256], obrazy = []; for (const px of ROZMIARY) obrazy.push(await obraz(px, false));
const glowa = Buffer.alloc(6 + 16 * obrazy.length); glowa.writeUInt16LE(1, 2); glowa.writeUInt16LE(obrazy.length, 4);
let gdzie = glowa.length; obrazy.forEach((o, i) => { const b = 6 + 16 * i, px = ROZMIARY[i] % 256; glowa[b] = glowa[b + 1] = px; glowa.writeUInt16LE(1, b + 4); glowa.writeUInt16LE(32, b + 6); glowa.writeUInt32LE(o.length, b + 8); glowa.writeUInt32LE(gdzie, b + 12); gdzie += o.length; });
writeFileSync(new URL('icon.ico', DO), Buffer.concat([glowa, ...obrazy]));
for (const px of [32, 40, 48, 64]) writeFileSync(new URL(`okno-${px}.png`, DO), obrazy[ROZMIARY.indexOf(px)]);
for (const px of [16, 20, 24, 32]) { writeFileSync(new URL(`zegar-${px}.png`, DO), obrazy[ROZMIARY.indexOf(px)]); writeFileSync(new URL(`zegar-${px}-czeka.png`, DO), await obraz(px, true)); }
// Obrazki instalatora dla ekranu powiększonego do 250%. Mały stoi na stronie z postępem, w samym rogu okna, więc odstęp od brzegów
// jest już w obrazku. Wysoki stoi obok pierwszej i ostatniej strony.
const INSTALATOR = new URL('../instalator/', import.meta.url), CZCIONKA = readFileSync(new URL('../program/ui/brygada-1918-latin.woff2', import.meta.url)).toString('base64');
async function instalator(plik, w, h, px, styl, podpis = '') {
  await k('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  await k('Runtime.evaluate', { awaitPromise: true, expression: `(async()=>{const f=new FontFace('Brygada',"url(data:font/woff2;base64,${CZCIONKA})",{weight:'400 700'});document.fonts.add(await f.load());
    document.body.innerHTML='<div style="box-sizing:border-box;width:${w}px;height:${h}px;display:grid;align-content:center;${styl}"><div></div>${podpis}</div>';
    Ikona.wstaw(document.body.firstChild.firstChild,${px});await new Promise((o)=>requestAnimationFrame(()=>requestAnimationFrame(o)))})()` });
  writeFileSync(new URL(plik, INSTALATOR), Buffer.from((await k('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: w, height: h, scale: 1 } })).data, 'base64'));
}
await instalator('ikona.png', 159, 159, 109, 'justify-items:end;padding-right:33px');
await instalator('bok.png', 534, 1022, 300, 'justify-items:center;gap:44px;background:#F7F5EF', '<b style="font:600 82px Brygada;color:#302D29">Przesmyk</b>');
edge.kill(); console.log('Gotowe:', ROZMIARY.join(', '), 'i dwa obrazki instalatora'); process.exit(0);
