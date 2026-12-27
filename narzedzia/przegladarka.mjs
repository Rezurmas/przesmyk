// Wspólne dla prób okien: strony programu pod prawdziwą polityką treści i przeglądarka bez okna.
import { createServer } from 'node:http';
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const UI = new URL('../program/ui/', import.meta.url), TYPY = { html: 'text/html; charset=utf-8', js: 'text/javascript', css: 'text/css', woff2: 'font/woff2' };
export const spij = (ms) => new Promise((ok) => setTimeout(ok, ms));

export async function otworz() {
  const csp = JSON.parse(readFileSync(new URL('../program/tauri.conf.json', import.meta.url), 'utf8')).app.security.csp;
  const serwer = createServer((q, r) => {
    if (q.url === '/favicon.ico') { r.writeHead(204); r.end(); return; }
    const n = q.url === '/' ? 'index.html' : q.url.slice(1);
    try { const d = readFileSync(new URL(n, UI)); r.writeHead(200, { 'content-type': TYPY[n.split('.').pop()] || 'text/plain', 'content-security-policy': csp }); r.end(d); } catch { r.writeHead(404); r.end(); }
  }).listen(0, '127.0.0.1');
  await new Promise((ok) => serwer.once('listening', ok));
  const exe = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe'].find(existsSync), profil = mkdtempSync(join(tmpdir(), 'przesmyk-okno-'));
  const edge = spawn(exe, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profil}`, '--no-first-run', '--disable-extensions', '--force-device-scale-factor=1', 'about:blank'], { stdio: 'ignore' });
  // Edge puszcza pliki profilu chwilę po swoim końcu
  const skonczyl = new Promise((ok) => edge.once('exit', ok)), usunProfil = () => { try { rmSync(profil, { recursive: true, force: true, maxRetries: 40, retryDelay: 50 }); } catch (e) { console.log(`Został folder ${profil}: ${e.code}`); } };
  process.once('exit', () => { edge.kill(); usunProfil(); }); // po wyjątku nikt nie zawoła już `zamknij`
  let port; for (let i = 0; !port && i < 200; i++) { await spij(50); try { port = readFileSync(join(profil, 'DevToolsActivePort'), 'utf8').split('\n')[0]; } catch {} }
  return {
    adres: `http://127.0.0.1:${serwer.address().port}/`, async zamknij() { edge.kill(); serwer.close(); await skonczyl; usunProfil(); },
    async karta({ przed = '', w = 384, h = 660, spokojnie = false, dpr = 1 } = {}) {
      const c = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json(), ws = new WebSocket(c.webSocketDebuggerUrl); await new Promise((ok) => (ws.onopen = ok));
      let n = 0; const cz = new Map(), bledy = [];
      ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id) { cz.get(m.id)(m.result || m); cz.delete(m.id); } else if (m.method === 'Runtime.exceptionThrown') bledy.push(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text); else if (m.method === 'Log.entryAdded' && m.params.entry.level === 'error') bledy.push(m.params.entry.text); else if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') bledy.push(m.params.args.map((a) => a.description || a.value).join(' ')); };
      const k = (method, params = {}) => new Promise((ok) => { cz.set(++n, ok); ws.send(JSON.stringify({ id: n, method, params })); });
      const js = async (a) => { const r = await k('Runtime.evaluate', { expression: `(async()=>{${a}})()`, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description); return r.result.value; };
      await k('Runtime.enable'); await k('Log.enable'); await k('Page.enable'); await k('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: spokojnie ? 'reduce' : 'no-preference' }] });
      await k('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: dpr, mobile: false }); if (przed) await k('Page.addScriptToEvaluateOnNewDocument', { source: przed });
      // Kto otwiera wiele kart, niech zamyka zużyte. Każda to osobny proces, a trzydzieści zajmuje kilka gigabajtów.
      return { k, js, bledy, zamknij() { k('Page.close'); }, async idz(strona) { const gotowe = new Promise((ok) => { const s = ws.onmessage; ws.onmessage = (e) => { s(e); if (JSON.parse(e.data).method === 'Page.loadEventFired') { ws.onmessage = s; ok(); } }; }); await k('Page.navigate', { url: strona }); await gotowe; await js('await document.fonts.ready'); }, async zdjecie() { return (await k('Page.captureScreenshot', { format: 'png' })).data; } };
    },
  };
}
