// Sprawdza stronę przed wystawieniem. Otwiera ją w przeglądarce tak, jak zobaczy ją gość, przewija całą i naciska każdy przycisk.
//
//   node narzedzia/sprawdz-strone.mjs                 sprawdza folder strona
//   node narzedzia/sprawdz-strone.mjs inny/folder     sprawdza inną kopię strony
//
// Potrzebny jest Node 22 albo nowszy oraz Edge lub Chrome. Żadnych paczek nie trzeba instalować.
// Inną przeglądarkę wskazuje zmienna PRZEGLADARKA ze ścieżką do programu.
// Wynik: kod 0, gdy wszystko jest w porządku, 1, gdy coś trzeba poprawić, 2, gdy nie dało się sprawdzić.
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { createReadStream, existsSync } from 'node:fs';
import { mkdtemp, readdir, readFile, rm, stat } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const FOLDER = path.resolve(process.argv[2] || path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'strona'));
const PRZEDROSTEK = '/przesmyk/'; // pod takim adresem strona stoi na GitHubie
const KOD = 'https://github.com/Rezurmas/przesmyk';
const POMOCNICZE = ['404.html', 'robots.txt', '.nojekyll', 'CNAME', 'fonty/OFL.txt']; // żaden inny plik o nich nie wspomina, a mają tu leżeć
const NAJDLUZEJ = 8 * 60_000;

const sen = (ms) => new Promise((ok) => setTimeout(ok, ms));
const problemy = new Map(); // jeden problem to jeden wpis, nawet gdy widać go na kilku ekranach
function problem(tekst, gdzie = 'pliki', klucz = tekst) {
  if (!problemy.has(klucz)) problemy.set(klucz, { tekst, gdzie: new Set() });
  problemy.get(klucz).gdzie.add(gdzie);
}

// Program ma swoje kopie dwóch plików strony. Różnią się tylko czterema wierszami shadera, bo pod oknem programu leży prawdziwy pulpit.
async function kopie() {
  const ui = path.join(FOLDER, '..', 'program', 'ui'); if (!existsSync(ui)) return;
  for (const [plik, ma] of [['ikona.js', 0], ['ruch.js', 4]]) {
    const [a, b] = await Promise.all([FOLDER, ui].map(async (f) => (await readFile(path.join(f, plik), 'utf8')).split(/\r?\n/)));
    const inne = a.filter((w, i) => w !== b[i]).length; if (inne !== ma || a.length !== b.length) problem(`Plik ${plik} rozjechał się z program/ui/${plik}: różnych wierszy ${inne}, a powinno być ${ma}`);
  }
}

// ---------- pliki i odwołania między nimi ----------
async function spis() {
  const wpisy = await readdir(FOLDER, { recursive: true, withFileTypes: true });
  return wpisy.filter((w) => w.isFile()).map((w) => path.relative(FOLDER, path.join(w.parentPath, w.name)).split(path.sep).join('/')).sort();
}

function adresy(plik, tresc) {
  const wynik = [];
  const zCss = (t) => { for (const m of t.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/url\(\s*(?:"([^"]*)"|'([^']*)'|([^)\s]*))\s*\)|@import\s+["']([^"']+)["']/g)) wynik.push({ adres: m[1] ?? m[2] ?? m[3] ?? m[4], rodzaj: 'zasób' }); };
  if (plik.endsWith('.css')) { zCss(tresc); return wynik; }
  const html = tresc.replace(/<!--[\s\S]*?-->/g, '');
  for (const m of html.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/gi)) zCss(m[1]);
  const bezWnetrz = html.replace(/<(script|style)\b([^>]*)>[\s\S]*?<\/\1>/gi, '<$1$2>');
  for (const [, znacznik, reszta] of bezWnetrz.matchAll(/<([a-z][\w-]*)((?:"[^"]*"|'[^']*'|[^'">])*)>/gi)) {
    const a = Object.fromEntries([...reszta.matchAll(/([\w:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g)].map((m) => [m[1].toLowerCase(), m[2] ?? m[3]]));
    if (a.property === 'og:image') wynik.push({ adres: a.content || '', rodzaj: 'podgląd' });
    if (a.style) zCss(a.style);
    if (a.srcset) a.srcset.split(',').forEach((s) => wynik.push({ adres: s.trim().split(/\s+/)[0], rodzaj: 'zasób' }));
    for (const n of ['src', 'href', 'poster']) if (a[n]) wynik.push({ adres: a[n], rodzaj: znacznik.toLowerCase() === 'a' ? 'odnośnik' : 'zasób' });
  }
  return wynik;
}

// Zwraca pliki, do których coś się odwołuje, a po drodze zgłasza brakujące i te adresy, które nie zadziałają na innym serwerze
async function odwolania(lista) {
  const uzyte = new Set(['index.html']);
  for (const plik of lista.filter((p) => /\.(html|css)$/.test(p))) {
    for (const { adres, rodzaj } of adresy(plik, await readFile(path.join(FOLDER, plik), 'utf8'))) {
      if (!adres || /^(#|data:|blob:|mailto:|tel:)/i.test(adres)) continue;
      const u = new URL(adres, `http://strona${PRZEDROSTEK}${plik}`);
      if (rodzaj === 'podgląd') { // jedyny adres, który musi być pełny
        const cel = lista.find((p) => u.pathname.endsWith('/' + p));
        if (!adres.startsWith('https://')) problem(`Obrazek podglądu musi mieć pełny adres z https: ${adres}`);
        if (cel) uzyte.add(cel); else problem(`Brakuje obrazka podglądu, który wskazuje ${plik}: ${adres}`);
      } else if (u.host !== 'strona') {
        if (rodzaj !== 'odnośnik') problem(`Pełny adres w ${plik}, a ma być względny: ${adres}`);
      } else if (!u.pathname.startsWith(PRZEDROSTEK)) {
        problem(`Adres od ukośnika w ${plik}: ${adres}. Zadziała tylko wtedy, gdy strona stoi w głównym folderze serwera.`);
      } else {
        const cel = decodeURIComponent(u.pathname.slice(PRZEDROSTEK.length)).replace(/(^|\/)$/, '$1index.html');
        if (lista.includes(cel)) uzyte.add(cel); else problem(`Brakuje pliku ${cel}, którego używa ${plik}`);
      }
    }
  }
  return uzyte;
}

// ---------- mały serwer: ten sam przedrostek i strona błędu co na GitHubie ----------
const TYPY = {
  html: 'text/html; charset=utf-8', css: 'text/css; charset=utf-8', js: 'text/javascript; charset=utf-8', txt: 'text/plain; charset=utf-8',
  svg: 'image/svg+xml', webp: 'image/webp', png: 'image/png', jpg: 'image/jpeg', ico: 'image/x-icon', webm: 'video/webm', mp4: 'video/mp4', woff2: 'font/woff2',
};
async function uruchomSerwer(lista) {
  const znane = new Set(lista), wydane = new Set(); // nazwy muszą się zgadzać co do wielkości liter, bo tak jest na większości serwerów
  const serwer = http.createServer(async (pyt, odp) => {
    try {
      const sciezka = decodeURIComponent(new URL(pyt.url, 'http://strona').pathname);
      if (sciezka + '/' === PRZEDROSTEK) { odp.writeHead(301, { location: PRZEDROSTEK }).end(); return; }
      let nazwa = sciezka.startsWith(PRZEDROSTEK) ? sciezka.slice(PRZEDROSTEK.length).replace(/(^|\/)$/, '$1index.html') : '', kod = 200;
      if (!znane.has(nazwa)) { kod = 404; nazwa = '404.html'; }
      if (!znane.has(nazwa)) { odp.writeHead(404, { 'content-type': TYPY.txt }).end('Nie ma takiego pliku'); return; }
      if (kod === 200) wydane.add(nazwa);
      const plik = path.join(FOLDER, nazwa), { size } = await stat(plik), zakres = kod === 200 && /^bytes=(\d*)-(\d*)$/.exec(pyt.headers.range || '');
      const naglowki = { 'content-type': TYPY[path.extname(nazwa).slice(1)] || 'application/octet-stream', 'accept-ranges': 'bytes', 'cache-control': 'no-store' };
      let od = 0, ostatni = size - 1;
      if (zakres && (zakres[1] || zakres[2])) { // film przewija się tylko wtedy, gdy serwer umie oddać kawałek pliku
        if (zakres[1]) { od = +zakres[1]; if (zakres[2]) ostatni = Math.min(ostatni, +zakres[2]); } else od = Math.max(0, size - zakres[2]);
        if (od > ostatni) { odp.writeHead(416, { 'content-range': `bytes */${size}` }).end(); return; }
        kod = 206; naglowki['content-range'] = `bytes ${od}-${ostatni}/${size}`;
      }
      odp.writeHead(kod, { ...naglowki, 'content-length': ostatni - od + 1 });
      if (pyt.method === 'HEAD' || !size) odp.end(); else createReadStream(plik, { start: od, end: ostatni }).on('error', () => odp.destroy()).pipe(odp);
    } catch (e) { odp.writeHead(500).end(String(e)); }
  });
  await new Promise((ok, zle) => serwer.once('error', zle).listen(0, '127.0.0.1', ok));
  return { adres: `http://127.0.0.1:${serwer.address().port}${PRZEDROSTEK}`, wydane, zamknij: () => new Promise((ok) => { serwer.close(ok); serwer.closeAllConnections(); }) };
}

// ---------- przeglądarka bez okna ----------
function znajdzPrzegladarke() {
  const e = process.env, zWindows = [e['ProgramFiles(x86)'], e.ProgramFiles, e.LOCALAPPDATA].filter(Boolean).flatMap((f) => [path.join(f, 'Microsoft/Edge/Application/msedge.exe'), path.join(f, 'Google/Chrome/Application/chrome.exe')]);
  const inne = ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge', '/usr/bin/google-chrome', '/usr/bin/microsoft-edge', '/usr/bin/chromium', '/usr/bin/chromium-browser'];
  if (e.PRZEGLADARKA && !existsSync(e.PRZEGLADARKA)) throw new Error(`Nie ma programu, na który wskazuje zmienna PRZEGLADARKA: ${e.PRZEGLADARKA}`);
  return [e.PRZEGLADARKA, ...zWindows, ...inne].find((p) => p && existsSync(p));
}

async function uruchomPrzegladarke(program) {
  const profil = await mkdtemp(path.join(os.tmpdir(), 'przesmyk-'));
  const proces = spawn(program, [
    '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profil}`, '--no-first-run', '--no-default-browser-check', '--mute-audio',
    '--disable-extensions', '--disable-sync', '--disable-background-networking', '--disable-component-update',
    '--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1', 'about:blank', // nic nie wyjdzie poza ten komputer, a próbę i tak widać
  ], { stdio: 'ignore', windowsHide: true });
  const skonczyl = new Promise((ok) => { proces.once('exit', ok); proces.once('error', ok); });
  const sprzataj = async () => {
    if (proces.exitCode === null) { await Promise.race([skonczyl, sen(6000)]); if (proces.exitCode === null) { proces.kill(); await Promise.race([skonczyl, sen(3000)]); } }
    await rm(profil, { recursive: true, force: true, maxRetries: 12, retryDelay: 250 }).catch(() => {});
  };
  try {
    let adres;
    for (let i = 0; i < 200 && !adres; i++) { await sen(100); const [port, reszta] = (await readFile(path.join(profil, 'DevToolsActivePort'), 'utf8').catch(() => '')).split('\n'); if (reszta) adres = `ws://127.0.0.1:${port}${reszta.trim()}`; }
    if (!adres) throw new Error('Przeglądarka nie wystartowała.');
    const ws = new WebSocket(adres), czekaja = new Map(), sluchacze = new Map(); let nr = 0;
    await new Promise((ok, zle) => { ws.onopen = ok; ws.onerror = () => zle(new Error('Nie mogę połączyć się z przeglądarką.')); });
    ws.onmessage = ({ data }) => {
      const m = JSON.parse(data); if (!m.id) { sluchacze.get(m.sessionId)?.(m.method, m.params); return; }
      const c = czekaja.get(m.id); czekaja.delete(m.id); clearTimeout(c?.czas); if (m.error) c?.zle(new Error(m.error.message)); else c?.ok(m.result);
    };
    ws.onclose = () => { for (const c of czekaja.values()) { clearTimeout(c.czas); c.zle(new Error('Przeglądarka się zamknęła.')); } czekaja.clear(); };
    const wyslij = (method, params = {}, sessionId) => new Promise((ok, zle) => {
      const id = ++nr, czas = setTimeout(() => { czekaja.delete(id); zle(new Error(`Przeglądarka nie odpowiada (${method}).`)); }, 40_000);
      czekaja.set(id, { ok, zle, czas }); ws.send(JSON.stringify({ id, method, params, sessionId }));
    });
    return { wyslij, sluchaj: (sesja, f) => sluchacze.set(sesja, f), nazwa: (await wyslij('Browser.getVersion')).product, zamknij: async () => { await Promise.race([wyslij('Browser.close').catch(() => {}), sen(3000)]); await sprzataj(); ws.close(); } };
  } catch (e) { proces.kill(); await sprzataj(); throw e; }
}

// ---------- to działa wewnątrz strony ----------
function pomocnik(bezgl) {
  const s = window.__spr = { widziane: new Set(), nacisniete: new Set(), skopiowane: [], gra: '', scen: 0, teraz: null, jaki: '', trafiony: null };
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (t) => { s.skopiowane.push(t); } } }); // prawdziwy schowek zostaje nietknięty
  if (bezgl) { const stare = HTMLCanvasElement.prototype.getContext; HTMLCanvasElement.prototype.getContext = function (typ, ...r) { return /webgl/.test(typ) ? null : stare.call(this, typ, ...r); }; }
  const PRZYCISKI = 'button, summary, [role=button], input:is([type=button], [type=submit]), label:has(input:is([type=radio], [type=checkbox])), nav a[href^="#"], .znakF';
  addEventListener('click', (e) => { s.trafiony = e.target.closest?.(PRZYCISKI); }, true);
  const napis = (e) => (e.getAttribute('aria-label') || e.innerText || e.value || e.tagName).replace(/\s+/g, ' ').trim().slice(0, 60);
  s.widac = (e) => !!e && !e.disabled && !e.closest('[inert]') && e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && e.getBoundingClientRect().width > 1;
  // Nazwa przycisku. W oknie aplikacji te same przyciski wracają na różnych ekranach, więc liczy się też ekran
  function nazwa(e) {
    if (e.closest('.karta')) return `kartka w pokazie: ${napis(e)}`;
    if (!e.closest('#okno')) return `${e.closest('section, footer')?.id || 'góra'}: ${napis(e)}`;
    const ekran = e.closest('.tresc')?.className.match(/w-(\w+)/)?.[1] || 'pasek', pole = e.querySelector('input'), a = e.dataset.a || pole?.dataset.a, nr = e.dataset.i;
    return `okno, ${ekran}: ${a === 'podp' ? a : nr ? `${a} ${nr}` : a && e.childElementCount ? a : a ? `${a}, ${napis(e)}` : pole ? `${pole.name} ${pole.value}` : napis(e)}`;
  }
  const widoczne = (zakres) => [...document.querySelectorAll(PRZYCISKI)].filter((e) => e.matches(`:is(${zakres}), :is(${zakres}) *`) && s.widac(e)).map((e) => [e, nazwa(e)]);
  s.spisz = (zakres) => widoczne(zakres).map(([, n]) => { s.widziane.add(n); return n; });
  s.wez = (zakres, pomin) => { // następny przycisk, którego jeszcze nikt nie nacisnął
    s.spisz('body'); [s.teraz, s.jaki] = widoczne(zakres).find(([e, n]) => !s.nacisniete.has(n) && !(pomin && e.closest(pomin))) || [null, '']; return s.jaki;
  };
  s.wskaz = (zakres, ktory) => { [s.teraz, s.jaki] = widoczne(zakres).find(([, n]) => !ktory || n === ktory) || [null, '']; return s.jaki; };
  s.reszta = () => { s.spisz('body'); return [...s.widziane].filter((n) => !s.nacisniete.has(n)); };
  s.miejsce = async () => { // przewija do przycisku, czeka, aż ten stanie, i mówi, gdzie nacisnąć
    const e = s.teraz, jak = document.getElementById('jak'); s.trafiony = null; if (!e?.isConnected) return { zniknal: true };
    if (e.closest('#stol')) scrollTo({ top: 0, behavior: 'instant' }); // każde przewinięcie rusza tunel i chowa górę strony
    else if (jak?.contains(e)) { if (jak.getBoundingClientRect().top > -20) jak.scrollIntoView({ behavior: 'instant' }); e.scrollIntoView({ block: 'nearest', behavior: 'instant' }); } // a ta część jest widoczna dopiero na końcu tunelu
    else e.scrollIntoView({ block: 'center', behavior: 'instant' });
    let r, bylo = ''; for (let i = 0; i < 90; i++) { await new Promise(requestAnimationFrame); r = e.getBoundingClientRect(); const jest = [r.x, r.y, r.width, r.height].map(Math.round).join(); if (i > 1 && jest === bylo) break; bylo = jest; }
    if (!s.widac(e)) return { zniknal: true };
    for (const [u, v] of [[.5, .5], [.25, .5], [.75, .5], [.5, .3], [.5, .7]]) { const x = r.x + r.width * u, y = r.y + r.height * v; if (e.contains(document.elementFromPoint(x, y))) return { x, y }; }
    const z = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2); return { zaslania: z ? `${z.tagName.toLowerCase()}${z.id && '#' + z.id}${typeof z.className === 'string' && z.className && '.' + z.className.split(' ')[0]}` : 'brzeg ekranu' };
  };
  s.doszlo = () => { if (s.trafiony !== s.teraz) return s.widac(s.teraz) ? 'nie' : 'zniknal'; s.nacisniete.add(s.jaki); s.widziane.add(s.jaki); return 'tak'; };
}

// ---------- karta przeglądarki z jednym ekranem ----------
async function otworzKarte(prz, baza, { nazwa, w, h, telefon = false, spokojnie = false, bezgl = false, wolno404 = false }) {
  const { targetId } = await prz.wyslij('Target.createTarget', { url: 'about:blank' }), { sessionId } = await prz.wyslij('Target.attachToTarget', { targetId, flatten: true });
  const c = (m, p) => prz.wyslij(m, p, sessionId), adresZap = new Map(); let zapytan = 0, wczytana = false;
  const krotko = (u) => (u.startsWith(baza) ? u.slice(baza.length) || 'index.html' : u), zle = (t, klucz) => problem(t, nazwa, klucz);
  prz.sluchaj(sessionId, (m, p) => {
    if (m === 'Page.loadEventFired') wczytana = true;
    if (m === 'Network.requestWillBeSent') {
      const u = p.request.url; adresZap.set(p.requestId, u); if (/^(data|blob|about):/.test(u)) return; zapytan++;
      if (new URL(u).origin !== new URL(baza).origin) zle(`Zapytanie do innego serwera: ${u}`, 'sieć ' + u); else if (!u.startsWith(baza) && !wolno404) zle(`Zapytanie poza folder strony: ${new URL(u).pathname}`, 'sieć ' + u);
    }
    if (m === 'Network.webSocketCreated') zle(`Połączenie z innym serwerem: ${p.url}`);
    if (m === 'Network.responseReceived' && p.response.status >= 400 && !(wolno404 && p.response.status === 404)) zle(`Serwer odpowiedział ${p.response.status}: ${krotko(p.response.url)}`, 'sieć ' + p.response.url);
    if (m === 'Network.loadingFailed' && !p.canceled && p.errorText !== 'net::ERR_ABORTED') { const u = adresZap.get(p.requestId) || ''; zle(`Nie wczytało się: ${krotko(u)} (${p.errorText})`, 'sieć ' + u); }
    if (m === 'Runtime.exceptionThrown') { const e = p.exceptionDetails; zle(`Błąd w skrypcie: ${(e.exception?.description || e.text).split('\n')[0]}${e.url ? ` (${krotko(e.url)}, wiersz ${e.lineNumber + 1})` : ''}`); }
    if (m === 'Runtime.consoleAPICalled' && (p.type === 'error' || p.type === 'assert')) zle(`Błąd w konsoli: ${p.args.map((a) => a.value ?? a.description ?? a.type).join(' ').split('\n')[0]}`);
    if (m === 'Log.entryAdded' && p.entry.level === 'error' && p.entry.source !== 'network') zle(`Błąd w konsoli: ${p.entry.text}`); // sieć liczymy wyżej
    if (m === 'Inspector.targetCrashed') zle('Strona wywróciła kartę przeglądarki');
  });
  for (const d of ['Page', 'Runtime', 'Network', 'Log', 'Inspector']) await c(d + '.enable');
  await c('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: telefon ? 2 : 1, mobile: telefon }); if (telefon) await c('Emulation.setTouchEmulationEnabled', { enabled: true });
  if (spokojnie) await c('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
  await c('Page.addScriptToEvaluateOnNewDocument', { source: `(${pomocnik})(${bezgl})` });
  const js = async (kod) => { const r = await c('Runtime.evaluate', { expression: kod, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(`${r.exceptionDetails.exception?.description || r.exceptionDetails.text}, przy: ${kod.slice(0, 90)}`); return r.result.value; };
  const k = {
    nazwa, w, h, telefon, zle, js, get zapytan() { return zapytan; },
    async czekajAz(warunek, ms) { for (const koniec = Date.now() + ms; Date.now() < koniec; await sen(60)) if (await js(`!!(${warunek})`)) return true; return false; },
    async idz(adres) { wczytana = false; await c('Page.navigate', { url: adres }); for (let i = 0; i < 300 && !wczytana; i++) await sen(100); if (!wczytana) zle('Strona nie wczytała się w pół minuty'); },
    // Prawdziwe naciśnięcie: na telefonie palcem, na komputerze myszą. Zwraca nazwę przycisku albo nic, gdy przycisk zdążył zniknąć
    async nacisnij() {
      const jaki = await js('__spr.jaki'), m = await js('__spr.miejsce()'); if (m.zniknal) return '';
      if (m.zaslania) { await js('__spr.nacisniete.add(__spr.jaki), 0'); zle(`Nie da się nacisnąć „${jaki}”, zasłania go ${m.zaslania}`); return jaki; }
      if (telefon) { await c('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: m.x, y: m.y }] }); await c('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); }
      else for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await c('Input.dispatchMouseEvent', { type, x: m.x, y: m.y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1 });
      await k.czekajAz('__spr.trafiony === __spr.teraz', 700); const doszlo = await js('__spr.doszlo()'); if (doszlo === 'nie') zle(`Naciśnięcie nie doszło do przycisku „${jaki}”`);
      return doszlo === 'zniknal' ? '' : jaki;
    },
    async nacisnijTen(sel) { if (!(await js(`__spr.wskaz(${JSON.stringify(sel)})`))) { zle(`Nie widać przycisku ${sel}`); return ''; } return k.nacisnij(); },
    async klik({ x, y }) { for (const type of ['mousePressed', 'mouseReleased']) await c('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 }); },
    pisz: (text) => c('Input.insertText', { text }),
    async klawisz(key, kod) { for (const type of ['keyDown', 'keyUp']) await c('Input.dispatchKeyEvent', { type, key, code: key, windowsVirtualKeyCode: kod }); },
    async wszerz() { const s = await js('Math.max(document.documentElement.scrollWidth, document.body.scrollWidth)'); if (s > w) zle(`Strona wystaje w bok: ma ${s} punktów szerokości, a ekran ${w}`, `wszerz ${nazwa}`); },
    zamknij: () => prz.wyslij('Target.closeTarget', { targetId }).catch(() => {}),
  };
  return k;
}

// ---------- co robi gość ----------
const FILM = "document.documentElement.classList.contains('film')";
async function naGore(k) { // góra strony znika, gdy się odjedzie, więc czekamy, aż wróci
  await k.js("scrollTo({ top: 0, behavior: 'instant' })"); if (!(await k.czekajAz("(() => { const c = document.querySelector('.czolo'); return __spr.widac(c) && getComputedStyle(c).opacity > .98; })()", 8000))) k.zle('Po powrocie na górę nie widać nagłówka strony');
}

async function film(k, dokladnie) {
  if (!(await k.czekajAz("__spr.widac(document.getElementById('pomin'))", 6000))) { k.zle('Film na początku nie ruszył'); return; }
  await sen(600); await k.nacisnijTen('#pomin'); if (!(await k.czekajAz(`!${FILM}`, 3000))) k.zle('Filmu nie da się pominąć');
  if (!dokladnie) return;
  await naGore(k); await k.nacisnijTen('#odnowa'); if (!(await k.czekajAz(FILM, 1500))) k.zle('„Film od nowa” nie włącza filmu'); else if (!(await k.czekajAz(`!${FILM}`, 15_000))) k.zle('Film nie kończy się sam');
}

async function przewin(k) {
  for (let y = 0; y < await k.js('document.documentElement.scrollHeight'); y += k.h * .4) { await k.js(`scrollTo({ top: ${y}, behavior: 'instant' })`); await sen(80); await k.wszerz(); }
  await sen(400);
}

// W trakcie pokazu naciskamy też przyciski na kartkach, które pojawiają się tylko na chwilę
async function pokaz(k) {
  for (const koniec = Date.now() + 40_000; Date.now() < koniec; await sen(70)) { if (await k.js("__spr.wez('.karta')")) await k.nacisnij(); if (!(await k.js('__spr.gra'))) return; }
  k.zle(`Pokaz „${await k.js('__spr.gra')}” nie dochodzi do końca`);
}

async function przyciski(k) {
  const saSceny = await k.js(`(() => { if (typeof Sceny === 'undefined' || !Sceny.gotowe) return false; Sceny.tempo = 3; for (const [n, f] of Object.entries(Sceny.S)) Sceny.S[n] = async () => { const nr = ++__spr.scen; __spr.gra = n; await f(); if (nr === __spr.scen) __spr.gra = ''; }; return true; })()`); // pokaz gra szybciej niż u gościa
  for (let i = 0; i < 20; i++) {
    await naGore(k); const n = await k.js("__spr.wez('#stol')"); if (!n) break; await k.nacisnij();
    if (/pokaz$/i.test(n) && !(await k.czekajAz("document.activeElement?.id === 'jak'", 8000))) k.zle(`„${n}” nie prowadzi do pokazu`);
    if (await k.js(FILM)) { await k.nacisnijTen('#pomin'); await k.czekajAz(`!${FILM}`, 3000); }
  }
  const reszta = async () => { for (let i = 0; i < 90; i++) { const n = await k.js("__spr.wez('main', '#okno, .karta')"); if (!n) return; await k.nacisnij(); if (saSceny && n.startsWith('jak:')) await pokaz(k); else await sen(120); } };
  await reszta();
  for (let i = 0; saSceny && i < 3 && (await k.js('__spr.reszta()')).some((n) => n.startsWith('kartka')); i++) { // kartka zdążyła zniknąć, więc pokaz jeszcze raz, już w zwykłym tempie
    await k.js('Sceny.tempo = 1'); for (const n of ['pytanie', 'plik', 'spi', 'pukanie']) { await k.nacisnijTen(`[data-scena=${n}]`); await pokaz(k); }
  }
  await k.js("document.getElementById('pl-suwak')?.focus()"); for (const [z, kod] of [['ArrowRight', 39], ['ArrowRight', 39], ['ArrowLeft', 37]]) await k.klawisz(z, kod);
  if (!(await k.czekajAz("__spr.widac(document.querySelector('.pl-start'))", 15_000))) k.zle('Wysyłanie pliku w pokazie nie dochodzi do końca'); await reszta(); // „Jeszcze raz” widać dopiero po dojściu pliku
}

// Najważniejsza droga w oknie: kod, pukanie, wspólny znak, imię i odpowiedzi. Część ekranów zmienia się tu sama, po chwili
async function laczenie(k) {
  await k.nacisnijTen('[data-skok=glowny]'); await sen(400); await k.nacisnijTen('#wpisz'); // gotowy kod widać tylko na kroku „Kod”
  for (const [e, przycisk] of [['parowanie', '[data-a=tosamo]'], ['imie', '[type=submit]'], ['tryb', '[type=submit]']]) {
    const tu = `#okno .w-${e}:not(.schodzi)`; if (!(await k.czekajAz(`document.querySelector('${tu}')`, 9000))) { k.zle(`Łączenie w oknie nie dochodzi do ekranu „${e}”`); return; }
    await sen(300); await k.nacisnijTen(`${tu} ${przycisk}`);
  }
  if (!(await k.czekajAz("document.querySelectorAll('#okno .w-glowny:not(.schodzi) [data-a=osoba]').length === 2", 4000))) k.zle('Łączenie w oknie nie kończy się nowym znajomym na liście');
}

// Ten sam przycisk potrafi zabrać gościa na inny ekran. Dlatego do każdego idziemy osobno, od otwarcia ekranu, tą drogą, na której pierwszy raz go widać
const EKRANY = ['glowny', 'puka', 'parowanie', 'imie', 'nowykomputer', 'tryb', 'osoba', 'pliki', 'dzien', 'sprawy', 'list', 'bezrozmowy', 'pierwszy', 'bezclaude', 'bezsieci', 'stop', 'niema', 'cisza', 'limit'];
async function okno(k) {
  if (!(await k.js("typeof Okno !== 'undefined' && typeof Okno.od === 'function'"))) { k.zle('Nie ma okna aplikacji'); return; }
  await laczenie(k); const kolejka = [], znane = new Set();
  const otworz = async (e) => { await k.js(`Okno.od('${e}')`); if (e === 'glowny') { await k.js("document.getElementById('oKod').focus()"); await k.pisz('noc'); } await sen(60); }; // podpowiedzi są dopiero po wpisaniu liter
  const spisz = async (droga) => { for (const n of await k.js("__spr.spisz('#okno')")) if (!znane.has(n)) { znane.add(n); kolejka.push([...droga, n]); } };
  for (const e of EKRANY) { await otworz(e); await spisz([e]); }
  for (let i = 0; i < kolejka.length && i < 250; i++) {
    const [e, ...droga] = kolejka[i]; await otworz(e);
    for (const n of droga) { if (!(await k.czekajAz(`__spr.wskaz('#okno', ${JSON.stringify(n)})`, 3000))) break; await k.nacisnij(); }
    await sen(80); await spisz(kolejka[i]); await k.wszerz();
  }
}

async function odnosniki(k, baza) {
  await k.js("history.replaceState(null, '', '#pytania')"); await k.nacisnijTen('#kopiuj'); await sen(200);
  const mam = await k.js('__spr.skopiowane.at(-1)'); if (mam !== baza) k.zle(`„Skopiuj link” kopiuje zły adres: ${mam || 'nic'}`);
  // Czy do odnośników do kodu da się dojść samym klawiszem Tab i czy widać, że są wybrane
  const kody = `a[href="${KOD}"]`, ile = await k.js(`[...document.querySelectorAll('${kody}')].filter((a) => a.getClientRects().length).length`); let doszedl = 0;
  await naGore(k); await k.js("document.querySelector('.znakF').focus()");
  for (let i = 0; i < 200; i++) {
    await k.klawisz('Tab', 9); const w = await k.js(`(() => { const e = document.activeElement; if (!e || e === document.body) return 'koniec'; if (!e.matches('${kody}')) return ''; const o = getComputedStyle(e); return o.outlineStyle !== 'none' && parseFloat(o.outlineWidth) >= 1 ? 'widać' : 'nie widać'; })()`);
    if (w === 'koniec') break; if (w) doszedl++; if (w === 'nie widać') k.zle('Odnośnik do kodu nie pokazuje, że jest wybrany klawiaturą');
  }
  if (!ile) k.zle('Na stronie nie ma odnośnika do kodu'); else if (doszedl < ile) k.zle(`Klawiszem Tab da się dojść do ${doszedl} z ${ile} odnośników do kodu`);
}

async function ekran(prz, baza, opcje) {
  const k = await otworzKarte(prz, baza, opcje), { spokojnie, bezgl, pelny, nazwa } = opcje;
  try {
    await k.idz(baza);
    if (!spokojnie) await film(k, pelny);
    const tunel = !spokojnie && !bezgl && await k.js("!!document.createElement('canvas').getContext('webgl2')");
    if (tunel && !(await k.czekajAz("document.documentElement.classList.contains('tunel-gotowy')", 20_000))) k.zle('Papierowy tunel się nie wczytał');
    if (!tunel && !(await k.js("(() => { const o = document.getElementById('obraz'); return o.complete && o.naturalWidth > 0 && __spr.widac(o) && __spr.widac(document.querySelector('h1')); })()"))) k.zle('Zamiast tunelu powinien być nieruchomy obrazek i nagłówek, a ich nie widać');
    await przewin(k); await przyciski(k); if (pelny) await okno(k); await odnosniki(k, baza); await k.wszerz();
    const reszta = (await k.js('__spr.reszta()')).filter((n) => pelny || !n.startsWith('okno')); if (reszta.length) k.zle(`Nienaciśnięte przyciski: ${reszta.join('; ')}`);
    return `${await k.js('__spr.nacisniete.size')} przycisków, ${k.zapytan} zapytań${spokojnie || bezgl ? '' : tunel ? ', tunel działa' : ', uwaga: ta przeglądarka nie pokazuje tunelu'}`;
  } catch (e) { problem(`Sprawdzanie przerwane: ${e.message}`, nazwa); return 'przerwane'; } finally { await k.zamknij(); }
}

async function stronaBledu(prz, baza) {
  const nazwa = 'strona błędu', k = await otworzKarte(prz, baza, { nazwa, w: 1440, h: 900, wolno404: true });
  try {
    await k.idz(baza + 'nie/ma/takiej?a=1'); const cel = JSON.stringify(baza);
    if (!(await k.czekajAz(`document.getElementById('poczatek')?.href === ${cel}`, 4000))) { k.zle('Strona błędu nie znajduje drogi na początek'); return 'zła droga'; }
    const r = await k.js("(() => { const r = document.getElementById('poczatek').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()"); await k.klik(r);
    if (!(await k.czekajAz(`location.href === ${cel} && document.getElementById('stol')`, 6000))) k.zle('Odnośnik ze strony błędu nie wraca na początek');
    return 'wraca na początek';
  } catch (e) { problem(`Sprawdzanie przerwane: ${e.message}`, nazwa); return 'przerwane'; } finally { await k.zamknij(); }
}

// ---------- całość ----------
let serwer; const otwarte = new Set();
async function sprzatnij() { const p = [...otwarte], s = serwer; otwarte.clear(); serwer = null; await Promise.all(p.map((x) => x.zamknij().catch(() => {}))); await s?.zamknij(); }
// Każdy ekran ma własną przeglądarkę: karty w tle zwalniają zegary i animacje, a osobne okna nie
async function wOsobnej(program, co) { const prz = await uruchomPrzegladarke(program); otwarte.add(prz); try { return await co(prz); } finally { if (otwarte.delete(prz)) await prz.zamknij().catch(() => {}); } }
async function sprawdz() {
  if (typeof WebSocket === 'undefined') throw new Error('Potrzebny jest Node 22 albo nowszy.');
  if (!existsSync(path.join(FOLDER, 'index.html'))) throw new Error(`W folderze ${FOLDER} nie ma pliku index.html.`);
  const program = znajdzPrzegladarke(); if (!program) throw new Error('Nie znalazłem Edge ani Chrome. Podaj ścieżkę do przeglądarki w zmiennej PRZEGLADARKA.');
  const start = Date.now(), lista = await spis(), uzyte = await odwolania(lista); await kopie();
  serwer = await uruchomSerwer(lista); const naraz = Math.max(1, Math.min(4, Math.floor(os.freemem() / 6e8))); // zwykle dwie, trzy przeglądarki, żeby nie zatkać pamięci
  console.log(`Sprawdzam stronę, ekranów naraz: ${naraz}.`);
  const EKR = [
    { nazwa: 'szeroki ekran 1440 na 900', w: 1440, h: 900, pelny: true },
    { nazwa: 'telefon 390 na 844', w: 390, h: 844, telefon: true, pelny: true },
    { nazwa: 'ograniczony ruch', w: 1440, h: 900, spokojnie: true },
    { nazwa: 'telefon bez grafiki 3D', w: 390, h: 844, telefon: true, bezgl: true },
  ];
  const baza = serwer.adres, zadania = [...EKR.map((e) => [e.nazwa, (prz) => ekran(prz, baza, e)]), ['strona błędu', (prz) => stronaBledu(prz, baza)]];
  await Promise.all(Array.from({ length: naraz }, async () => { for (let z; (z = zadania.shift());) console.log(`  ${z[0]}: ${await wOsobnej(program, z[1])}`); }));
  const zbedne = lista.filter((p) => !uzyte.has(p) && !serwer.wydane.has(p) && !POMOCNICZE.includes(p));
  for (const p of zbedne) problem(`Nikt nie używa pliku ${p}`);
  console.log(`  pliki: ${lista.length} razem, ${zbedne.length ? `${zbedne.length} zbędnych` : 'żaden nie jest zbędny'}`);
  await sprzatnij();
  const czas = Math.round((Date.now() - start) / 1000);
  if (!problemy.size) { console.log(`\nWszystko w porządku. Sprawdzanie trwało ${czas} s.`); return 0; }
  console.log(`\nStrona nie przeszła. Do poprawienia: ${problemy.size}. Sprawdzanie trwało ${czas} s.`);
  [...problemy.values()].forEach((p, i) => console.log(`  ${i + 1}. ${p.tekst} [${[...p.gdzie].join(', ')}]`)); return 1;
}

process.once('SIGINT', async () => { await sprzatnij(); process.exit(2); });
const limit = setTimeout(async () => { console.error('Sprawdzanie trwa za długo, przerywam.'); await sprzatnij(); process.exit(2); }, NAJDLUZEJ);
try { process.exitCode = await sprawdz(); } catch (e) { console.error(`Nie udało się sprawdzić strony. ${e.message}`); process.exitCode = 2; } finally { clearTimeout(limit); await sprzatnij(); }
