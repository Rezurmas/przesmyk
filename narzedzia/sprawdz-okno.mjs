// Ogląda wszystkie ekrany głównego okna bez uruchamiania programu: prawdziwa strona, prawdziwa polityka treści, udawany stan.
// Użycie: node narzedzia/sprawdz-okno.mjs [folder na obrazki]
import { createServer } from 'node:http';
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const UI = new URL('../program/ui/', import.meta.url), OBRAZKI = process.argv[2];
const CSP = JSON.parse(readFileSync(new URL('../program/tauri.conf.json', import.meta.url), 'utf8')).app.security.csp;
const TYPY = { html: 'text/html; charset=utf-8', js: 'text/javascript', css: 'text/css', woff2: 'font/woff2' };
const serwer = createServer((q, r) => {
  if (q.url === '/favicon.ico') { r.writeHead(204); r.end(); return; }
  const n = q.url === '/' ? 'index.html' : q.url.slice(1);
  try { const d = readFileSync(new URL(n, UI)); r.writeHead(200, { 'content-type': TYPY[n.split('.').pop()] || 'text/plain', 'content-security-policy': CSP }); r.end(d); } catch { r.writeHead(404); r.end(); }
}).listen(0, '127.0.0.1');
await new Promise((ok) => serwer.once('listening', ok));

// ---------- udawany stan ----------
const ZLE = '<img src=x class=zlosliwe onerror=alert(1)>', DLUGIE = 'Bartłomiej Wspaniały z Trzeciego Piętra';
const T = Date.now(), nr = (n) => ({ czas: T, los: n });
const czlowiek = (id, imie, kod, reszta) => ({ id, imie, kod, lacznosc: 'polaczono', stop: false, tryb: 'ja', folder: null, czyta: true, wpuszcza: true, strona: 'prawa', kolejka: [], droga: { wprost: true, ms: 18, mb_s: 37.2, rada: null }, limit_mbit: null, klopot: null, ...reszta });
const OLA = czlowiek(1, 'Ola', 'Srebrna Czapla 5520', { lacznosc: 'poza', droga: null, kolejka: [{ nr: nr(1), co: 'list', kierunek: 'do', nazwa: '', bajty: 900, zrobione: 0, mb_s: null, zostalo_s: null, stan: 'czeka_na_osobe', kiedy: T - 36e5 }] });
const BARTEK = czlowiek(2, 'Bartek', 'Nocna Wydra 1193');
const ODMOWA = { tekst: '„umowa-najmu-lokalu.pdf” nie dotrze do: Bartek. Druga osoba tego nie przyjęła.', osoba: 2, przycisk: 'Rozumiem', id: 'plik 5' };
const POSREDNIO = { wprost: false, ms: 263, mb_s: null, rada: 'Druga osoba ma włączony VPN. Poproś o wyłączenie go na chwilę, a pliki powinny ruszyć same.' }, WIECEJ = "document.querySelector('details').open=true";
const PLIKI = [['nagranie-sklep.mp4', 184e7, 754e6, 'leci', 37.2, 30], ['zdjecia-polki.zip', 24e7, 0, 'w_kolejce'], [ZLE, 1200, 0, 'czeka_na_zgode']].map(([nazwa, bajty, zrobione, stan, mb_s = null, zostalo_s = null], i) => ({ nr: nr(i + 5), co: 'plik', kierunek: 'do', nazwa, bajty, zrobione, mb_s, zostalo_s, stan, kiedy: T }));
const sprawa = (id, typ, tekst, reszta) => ({ id, typ, osoba: 2, imie: 'Bartek', kod: BARTEK.kod, kiedy: T - id * 9e5, tekst, pod: null, rozmowa: null, zalaczniki: [], gotowa: true, ...reszta });
const SPRAWY = [
  sprawa(1, 'pytanie', 'Jak liczysz darmową dostawę: przed rabatem czy po nim?', { rozmowa: 'a', zalaczniki: [{ nazwa: 'cennik-na-grudzien.csv', bajty: 12400, jest: true }] }),
  sprawa(2, 'plik', 'kopia-bazy.zip', { pod: '8,2 GB. To więcej niż 5 GB na dobę, więc bez Twojej zgody nie wejdzie.' }),
  sprawa(3, 'pukanie', 'Ktoś nowy puka i chce się z Tobą połączyć.', { osoba: null, imie: '', kod: '', pod: 'Otwórz tylko komuś, z kim właśnie rozmawiasz.' }),
  sprawa(4, 'wyslac', `Hasło do bazy: ${ZLE}\n`.repeat(30), { imie: ZLE, pod: ZLE }),
  ...['odpowiedz', 'dosc', 'sprawdz', 'wygasl', 'bez_pliku'].map((t, i) => sprawa(5 + i, t, 'Zostańmy przy sesji na 30 dni.')),
];
const BAZA = { numer: 10, program: '0.1.0', moj_kod: 'Miedziany Borsuk 4827', siec: true, pauza: false, nowi: true, wtyczka: 'jest', autostart: true, rozmowy: [{ id: 'a', nazwa: 'sklep-z-herbata', folder: 'sklep-z-herbata' }, { id: 'b', nazwa: 'strona-firmowa', folder: 'strona-firmowa' }], dokad: { gdzie: 'ostatnia' }, ludzie: [BARTEK, OLA], czeka: [], laczenie: null, klopot: null, limity: { na_godzine: 20, na_dobe: 200 } };
const laczenie = (etap, reszta) => ({ laczenie: { etap, kod: 'Kremowa Jaskółka 3307', imie: 'Kremowa Jaskółka', wspolny: 'wspolny-1', slowa: ['latarnia', 'śliwka', 'filiżanka'], moje: false, jej: false, powod: null, tryb: 'ja', folder: null, ...reszta } });
const klik = (a, i = 0) => `document.querySelectorAll('.tresc:not(.schodzi) [data-a="${a}"]')[${i}].click()`;
const pisz = (id, t) => `{const i=document.getElementById('${id}');i.value=${JSON.stringify(t)};i.dispatchEvent(new Event('input',{bubbles:true}))}`;
// Ktoś trzyma pliki nad elementem albo je tam upuszcza. Zero plików to przeciągany tekst. Przeglądarka nie
// pozwala ustawić kursora na zdarzeniu ze skryptu, dlatego udawane jest też to, co się przeciąga
const nad = (zdarzenie, co, plikow = 1) => `{const d={types:[${plikow}?'Files':'text/plain'],files:Array(${plikow}).fill(0),dropEffect:'?'},z=new DragEvent('${zdarzenie}',{bubbles:true,cancelable:true});Object.defineProperty(z,'dataTransfer',{value:d});document.querySelectorAll('.tresc:not(.schodzi) ${co}')[0].dispatchEvent(z);window.__kursor=z.defaultPrevented?d.dropEffect:'plik otwiera się zamiast okna'}`;
const EKRANY = [
  ['pierwszy', { ludzie: [], wtyczka: 'pytaj' }], ['bez-claude', { ludzie: [], wtyczka: 'brak' }], ['pusty', { ludzie: [], rozmowy: [] }], ['glowny', { czeka: SPRAWY.slice(0, 2) }],
  ['kod-podpowiedzi', {}, pisz('oKod', 'nocna w')], ['kod-caly', {}, pisz('oKod', 'nocna wydra 1193')], ['bez-sieci', { siec: false }, `if(document.querySelector('.baner'))throw new Error('straszy brakiem internetu od razu');await new Promise((o)=>setTimeout(o,6200));if(!document.querySelector('.baner'))throw new Error('nie mówi o braku internetu')`], ['dlugie-imiona', { ludzie: [{ ...BARTEK, imie: DLUGIE, kod: 'Cierpliwy Nietoperz 8888', kolejka: PLIKI }, { ...OLA, imie: ZLE }], klopot: { tekst: 'Zapora Windows nie wpuszcza połączeń do Przesmyku.', przycisk: 'Napraw', id: 'x' } }],
  ['czeka', { czeka: SPRAWY }, klik('czeka')], ['pytanie', { czeka: SPRAWY }, klik('czeka'), klik('sprawa', 0)], ['odpis', { czeka: SPRAWY.slice(0, 1) }, klik('czeka'), klik('sprawa', 0), klik('odpisz')], ['pytanie-bez-rozmowy', { czeka: SPRAWY.slice(0, 1), rozmowy: [] }, klik('czeka'), klik('sprawa', 0)],
  ['plik', { czeka: SPRAWY }, klik('czeka'), klik('sprawa', 1)], ['pukanie', { czeka: SPRAWY }, klik('czeka'), klik('sprawa', 2)], ['zlosliwa', { czeka: SPRAWY }, klik('czeka'), klik('sprawa', 3)],
  ['szukam', laczenie('szukam')], ['puka', laczenie('puka')], ['parowanie', laczenie('parowanie')], ['parowanie-moje', laczenie('parowanie', { moje: true })], ...['rozne', 'niema', 'cisza', 'limit', 'zerwane'].map((p) => ['stop-' + p, laczenie('stop', { powod: p })]),
  ['imie', laczenie('imie')], ['imie-to-samo', laczenie('imie'), pisz('oImie', 'bartek')], ['tryb', laczenie('tryb')], ['tryb-sam', laczenie('tryb', { tryb: 'sam', folder: 'sklep-z-herbata' })],
  ['osoba', { ludzie: [{ ...BARTEK, tryb: 'sam', folder: 'sklep-z-herbata' }] }, klik('osoba')], ['osoba-pliki', { ludzie: [{ ...BARTEK, imie: DLUGIE, kolejka: PLIKI }] }, klik('osoba'), WIECEJ], ['osoba-posrednio', { ludzie: [{ ...BARTEK, droga: POSREDNIO }] }, klik('osoba'), WIECEJ], ['osoba-bez-drogi', { ludzie: [{ ...BARTEK, droga: POSREDNIO, kolejka: [{ ...PLIKI[1], stan: 'czeka_na_droge' }] }] }, klik('osoba'), WIECEJ, `const n=document.querySelector('.tresc').innerText.split(${JSON.stringify(POSREDNIO.rada)}).length-1;if(n!==1)throw new Error('rada widoczna '+n+' razy')`], ['osoba-odmowa', { ludzie: [{ ...BARTEK, kolejka: PLIKI.slice(0, 1), klopot: ODMOWA }] }, klik('osoba')], ['glowny-odmowa', { ludzie: [{ ...BARTEK, klopot: ODMOWA }, OLA] }], ['usun', {}, klik('osoba'), klik('usun')],
  ['upuszczanie', {}, nad('dragover', '.wiersz')], ['upuszczanie-obok', {}, nad('dragover', '.moj')], ['osoba-upuszczanie', {}, klik('osoba'), nad('dragover', '.zgody')],
  ['menu', { pauza: true }, "document.querySelector('[data-a=menu]').click()"], ['ustawienia', {}, "document.querySelector('[data-a=menu]').click()", "document.querySelector('.menu [data-a=ustawienia]').click()", klik('historia')],
];
// ---------- przeglądarka ----------
const EDGE = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe'].find(existsSync);
const profil = mkdtempSync(join(tmpdir(), 'przesmyk-okno-'));
const edge = spawn(EDGE, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profil}`, '--no-first-run', '--disable-extensions', '--force-device-scale-factor=1', 'about:blank'], { stdio: 'ignore' });
const spij = (ms) => new Promise((ok) => setTimeout(ok, ms));
let port; for (let i = 0; !port && i < 200; i++) { await spij(50); try { port = readFileSync(join(profil, 'DevToolsActivePort'), 'utf8').split('\n')[0]; } catch {} }
async function karta() {
  const c = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json(), w = new WebSocket(c.webSocketDebuggerUrl); await new Promise((ok) => (w.onopen = ok));
  let n = 0; const cz = new Map(), bledy = [];
  w.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id) { cz.get(m.id)(m.result || m); cz.delete(m.id); } else if (m.method === 'Runtime.exceptionThrown') bledy.push(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text); else if (m.method === 'Log.entryAdded' && m.params.entry.level === 'error') bledy.push(m.params.entry.text); };
  const k = (method, params = {}) => new Promise((ok) => { cz.set(++n, ok); w.send(JSON.stringify({ id: n, method, params })); });
  await k('Runtime.enable'); await k('Log.enable'); await k('Page.enable'); await k('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
  const js = async (a) => { const r = await k('Runtime.evaluate', { expression: `(async()=>{${a}})()`, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description); return r.result.value; };
  return { k, js, bledy };
}
const UDAWANY = (s) => `window.__s=${JSON.stringify(s)};window.__pol=[];window.__zd={};window.chrome={webview:{postMessageWithAdditionalObjects:(m,p)=>window.__pol.push([m,p.length])}};window.__TAURI__={core:{invoke:async(n,a)=>n==='stan'?window.__s:n==='podpowiedz'?(a.wpis.endsWith('1193')?{pelny:'Nocna Wydra 1193',zaproszenie:false,propozycje:[],brakuje_cyfr:0}:{pelny:null,zaproszenie:false,propozycje:['Nocna Wiewiórka ','Nocna Wikunia ','Nocna Wilczyca ','Nocna Wilga ','Nocna Wydra '],brakuje_cyfr:0}):(window.__pol.push(a.polecenie||{co:n,...a}),{info:null,blad:null,osoba:null})},event:{listen:async(n,f)=>{window.__zd[n]=f}}};`;
const SPRAWDZ = `const zle=[],t=document.querySelector('.tresc:not(.schodzi)'),W=innerWidth,H=innerHeight;
  if(document.querySelector('.zlosliwe'))zle.push('cudzy tekst wszedł jako kod strony');
  if(document.documentElement.scrollWidth>W||t.scrollWidth>t.clientWidth)zle.push('wystaje w bok');
  for(const e of document.querySelectorAll('.okno button,.okno input,.okno select')){const r=e.getBoundingClientRect();if(!r.width)continue;if(r.left<-1||r.right>W+1)zle.push('poza oknem: '+(e.textContent||e.id));if(e.tagName==='BUTTON'&&e.scrollWidth>e.clientWidth+1&&!e.matches('.wiersz,.czekaRzad'))zle.push('ucięty napis: '+e.textContent)}
  for(const e of t.querySelectorAll('.baner,button'))if(e.scrollHeight>e.clientHeight+2)zle.push('tekst wystaje ze swojego pola: '+e.textContent.slice(0,60));
  const d=t.querySelector('.decyzja,.odpis');if(d&&d.getBoundingClientRect().bottom>H+1)zle.push('przyciski decyzji pod dolną krawędzią');
  for(const e of t.querySelectorAll('h2'))if(!e.textContent.trim())zle.push('pusty nagłówek');
  for(const e of t.querySelectorAll('[data-znak]'))if(!e.firstChild)zle.push('brak wycinanki');
  if(/undefined|null|NaN|\\[object/.test(t.innerText))zle.push('dziura w napisie: '+t.innerText.match(/.{0,30}(undefined|null|NaN|\\[object).{0,20}/)[0]);
  return {zle,tekst:t.innerText}`;
let klopoty = 0; const zdjecia = [];
async function obejrzyj([nazwa, zmiana, ...kroki]) {
  const c = await karta(); await c.k('Page.addScriptToEvaluateOnNewDocument', { source: UDAWANY({ ...BAZA, ...zmiana }) });
  for (const wys of [660, 520]) {
    await c.k('Emulation.setDeviceMetricsOverride', { width: 384, height: wys, deviceScaleFactor: 1, mobile: false });
    await c.k('Page.navigate', { url: `http://127.0.0.1:${serwer.address().port}/` });
    try {
      for (let i = 0; i < 100 && !(await c.js("return !!document.querySelector('.tresc')").catch(() => false)); i++) await spij(20);
      for (const krok of kroki) { await c.js(krok); await spij(30); }
      await c.js('await document.fonts.ready');
      const { zle } = await c.js(SPRAWDZ); for (const z of [...zle, ...c.bledy.splice(0)]) { klopoty++; console.log(`  ${nazwa} ${wys}: ${z}`); }
      if (OBRAZKI) { const o = await c.k('Page.captureScreenshot', { format: 'png' }); zdjecia.push([nazwa, wys, o.data]); }
    } catch (e) { klopoty++; console.log(`  ${nazwa} ${wys}: ${e.message}`); }
  }
  c.k('Page.close'); // każda karta to osobny proces, a czterdzieści zajmuje kilka gigabajtów
}
const kolej = EKRANY.slice(); await Promise.all(Array.from({ length: 6 }, async () => { while (kolej.length) await obejrzyj(kolej.shift()); }));

// Zmiana sprawy nie może przenieść zaczętej odpowiedzi do innej osoby.
{
  const druga = sprawa(10, 'pytanie', 'Kiedy wysyłka?', { osoba: OLA.id, imie: 'Ola', kod: OLA.kod });
  const c = await karta();
  await c.k('Page.addScriptToEvaluateOnNewDocument', { source: UDAWANY({ ...BAZA, czeka: [SPRAWY[0], druga] }) });
  await c.k('Page.navigate', { url: `http://127.0.0.1:${serwer.address().port}/` });
  for (let i = 0; i < 100 && !(await c.js("return !!document.querySelector('.tresc')").catch(() => false)); i++) await spij(20);
  await c.js('__zd.pokaz({payload:{sprawa:1,odpisz:true}})');
  await c.js(pisz('oOdp', 'Tylko do pierwszej sprawy'));
  await c.js('__zd.pokaz({payload:{sprawa:10,odpisz:false}})');
  if (await c.js("return !!document.querySelector('.tresc:not(.schodzi) #oOdp')")) { klopoty++; console.log('  odpowiedź przeszła do drugiej sprawy'); }
  if (!await c.js("return document.querySelector('.tresc:not(.schodzi)').textContent.includes('Kiedy wysyłka?')")) { klopoty++; console.log('  nie widać drugiej sprawy'); }
  await c.js('__zd.pokaz({payload:{sprawa:1,odpisz:false}})');
  if (await c.js("return document.querySelector('.tresc:not(.schodzi) #oOdp')?.value") !== 'Tylko do pierwszej sprawy') { klopoty++; console.log('  zaczęta odpowiedź przepadła'); }
  // „Wróć” i Escape tylko zwijają pole. Pusty szkic nie wraca do dawnego tekstu.
  const zwin = async (jak) => { await c.js(jak); if (await c.js("return !!document.getElementById('oOdp')")) { klopoty++; console.log('  pole odpowiedzi się nie zwija'); } await c.js("document.querySelector('.tresc:not(.schodzi) [data-a=odpisz]').click()"); return c.js("const p = document.getElementById('oOdp'); return p.value + '|' + (document.activeElement === p) + '|' + p.selectionStart"); };
  const ESC = "document.getElementById('oOdp').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))";
  for (const [jak, opis] of [[ESC, 'Escape'], ["document.querySelector('[data-a=nieodpisuj]').click()", '„Wróć”']]) { const jest = await zwin(jak); if (jest !== 'Tylko do pierwszej sprawy|true|25') { klopoty++; console.log(`  ${opis} gubi zaczętą odpowiedź albo miejsce pisania: ${jest}`); } }
  await c.js('__zd.pokaz({payload:{sprawa:10,odpisz:false}})'); await c.js('__zd.pokaz({payload:{sprawa:1,odpisz:true}})');
  if (await c.js("return document.activeElement.id") !== 'oOdp') { klopoty++; console.log('  „Odpisz” na karcie nie wraca do pisania'); }
  await c.js(pisz('oOdp', '')); if (await zwin(ESC) !== '|true|0') { klopoty++; console.log('  skasowany tekst wrócił'); }
}

// Obie osoby wpisują kody w tej samej chwili. Pukanie nie może zabrać klawiatury temu, kto jeszcze pisze.
{
  const c = await karta(), puka = sprawa(12, 'pukanie', '', { imie: '' }), bez = { ...BAZA, numer: 20, czeka: [] };
  await c.k('Page.addScriptToEvaluateOnNewDocument', { source: UDAWANY(bez) });
  await c.k('Page.navigate', { url: `http://127.0.0.1:${serwer.address().port}/` });
  for (let i = 0; i < 100 && !(await c.js("return !!document.querySelector('#oKod')").catch(() => false)); i++) await spij(20);
  const stan = (s) => c.js(`__zd.stan({payload:${JSON.stringify(s)}})`), pole = "const p = document.activeElement; return p.id + '|' + p.value + '|' + p.selectionStart";
  await c.js(`document.getElementById('oKod').focus();${pisz('oKod', 'noc')};document.getElementById('oKod').setSelectionRange(1, 1)`);
  for (const [s, opis] of [[{ ...bez, numer: 21, czeka: [puka] }, 'pukanie'], [{ ...bez, numer: 22, czeka: [puka], wtyczka: 'brak' }, 'baner'], [{ ...bez, numer: 23 }, 'zniknięcie sprawy']]) { await stan(s); const jest = await c.js(pole); if (jest !== 'oKod|noc|1') { klopoty++; console.log(`  ${opis} zabiera klawiaturę z pola kodu: ${jest}`); } }
  const zatrzymany = (key, d = {}) => c.js(`return !document.activeElement.dispatchEvent(new KeyboardEvent('keydown', ${JSON.stringify({ key, bubbles: true, cancelable: true, ...d })}))`);
  for (const [key, d] of [['F5'], ['F3'], ['F7'], ['r', { ctrlKey: true }], ['R', { ctrlKey: true, shiftKey: true }], ['f', { ctrlKey: true }], ['p', { ctrlKey: true }]]) if (!await zatrzymany(key, d)) { klopoty++; console.log(`  klawisz przeglądarki ${key} działa w oknie`); }
  for (const [key, d] of [['f'], ['v', { ctrlKey: true }], ['a', { ctrlKey: true }], ['z', { ctrlKey: true }], ['ś', { ctrlKey: true, altKey: true }], ['F4', { altKey: true }], ['Tab']]) if (await zatrzymany(key, d)) { klopoty++; console.log(`  klawisz ${key} nie działa w oknie`); }
  // Gdy znika zaznaczony przycisk, klawiatura zostaje w oknie, bo inaczej nie działa Escape
  await stan({ ...bez, numer: 24, czeka: [puka] }); await c.js("document.querySelector('[data-a=czeka]').focus()"); await stan({ ...bez, numer: 25 });
  if (await c.js("return document.activeElement.nodeName") !== 'H2') { klopoty++; console.log('  po zniknięciu przycisku klawiatura jest nigdzie'); }
}

// Naraz idą trzy pliki. Gdy jeden dojdzie, pasek następnego jedzie dalej ze swojego miejsca, a nie cofa się z jego końca.
{
  const c = await karta(), leci = (i, czesc) => ({ nr: nr(i), co: 'plik', kierunek: 'od', nazwa: `plik ${i}.zip`, bajty: 1000, zrobione: czesc * 1000, mb_s: 2, zostalo_s: 5, stan: 'leci', kiedy: T }), z = (numer, kolejka) => ({ ...BAZA, numer, ludzie: [{ ...BARTEK, kolejka }] });
  await c.k('Page.addScriptToEvaluateOnNewDocument', { source: UDAWANY(z(30, [leci(1, .9), leci(2, .3)])) });
  await c.k('Page.navigate', { url: `http://127.0.0.1:${serwer.address().port}/` });
  for (let i = 0; i < 100 && !(await c.js("return !!document.querySelector('[data-a=osoba]')").catch(() => false)); i++) await spij(20);
  await c.js(klik('osoba')); await spij(700); await c.js(`__zd.stan({payload:${JSON.stringify(z(31, [leci(2, .31)]))}})`);
  const pasek = await c.js("return parseFloat(getComputedStyle(document.querySelector('.tresc:not(.schodzi) .kolejka i'), '::after').scale)");
  if (!(pasek < .35)) { klopoty++; console.log(`  pasek następnego pliku rusza od ${pasek}`); }
}

// Odpowiedź bez otwartej rozmowy może tylko poczekać
{
  const c = await karta(), odp = sprawa(11, 'odpowiedz', 'Jutro o ósmej.', { osoba: OLA.id, imie: 'Ola', kod: OLA.kod, rozmowa: null });
  await c.k('Page.addScriptToEvaluateOnNewDocument', { source: UDAWANY({ ...BAZA, rozmowy: [], czeka: [odp] }) });
  await c.k('Page.navigate', { url: `http://127.0.0.1:${serwer.address().port}/` });
  for (let i = 0; i < 100 && !(await c.js("return !!document.querySelector('.tresc')").catch(() => false)); i++) await spij(20);
  await c.js('__zd.pokaz({payload:{sprawa:11,odpisz:false}})');
  if (!await c.js("const t = document.querySelector('.tresc:not(.schodzi)'); return t.querySelector('[data-a=tak]').disabled && t.textContent.includes('odpowiedź poczeka')")) { klopoty++; console.log('  przy odpowiedzi bez rozmowy stoi zła rada'); }
}

// Tak ma dotyczyć dokładnie rozmowy widocznej w oknie.
{
  const c = await karta();
  await c.k('Page.addScriptToEvaluateOnNewDocument', { source: UDAWANY({ ...BAZA, dokad: { gdzie: 'ja' }, czeka: [{ ...SPRAWY[0], rozmowa: null }] }) });
  await c.k('Page.navigate', { url: `http://127.0.0.1:${serwer.address().port}/` });
  for (let i = 0; i < 100 && !(await c.js("return !!document.querySelector('.tresc')").catch(() => false)); i++) await spij(20);
  await c.js('__zd.pokaz({payload:{sprawa:1,odpisz:false}})');
  const id = await c.js("return document.getElementById('oDo').value");
  await c.js(klik('tak'));
  if (!id || await c.js('return __pol.at(-1)?.rozmowa') !== id) { klopoty++; console.log('  zgoda nie wskazuje pokazanej rozmowy'); }
}

// Osobny Claude z wybranym folderem nie wymaga otwartej rozmowy.
{
  const c = await karta();
  await c.k('Page.addScriptToEvaluateOnNewDocument', { source: UDAWANY({ ...BAZA, rozmowy: [], ludzie: [{ ...BARTEK, tryb: 'sam', folder: 'sklep' }], czeka: [{ ...SPRAWY[0], rozmowa: null }] }) });
  await c.k('Page.navigate', { url: `http://127.0.0.1:${serwer.address().port}/` });
  for (let i = 0; i < 100 && !(await c.js("return !!document.querySelector('.tresc')").catch(() => false)); i++) await spij(20);
  await c.js('__zd.pokaz({payload:{sprawa:1,odpisz:false}})');
  if (!await c.js("const t = document.querySelector('.tresc:not(.schodzi)'); return !t.querySelector('[data-a=tak]').disabled && t.textContent.includes('sklep') && !t.querySelector('#oDo')")) {
    klopoty++; console.log('  brakuje zgody dla wybranego folderu');
  }
}

// Stan starszy niż pokazany jest pomijany, a nowszy nie rusza kursora w polu, w którym ktoś właśnie pisze
{ const c = await karta(); await c.k('Page.addScriptToEvaluateOnNewDocument', { source: UDAWANY(BAZA) }); await c.k('Page.navigate', { url: `http://127.0.0.1:${serwer.address().port}/` }); await spij(400);
  const r = await c.js(`const kod=()=>document.querySelector('.kod').textContent,i=document.getElementById('oKod');i.focus();i.value='nocna w';i.dispatchEvent(new Event('input',{bubbles:true}));i.setSelectionRange(2,2);
    __zd.stan({payload:{...__s,numer:9,moj_kod:'Stary Kod 0000'}});const a=kod();__zd.stan({payload:{...__s,numer:11,moj_kod:'Nowy Kod 1111',ludzie:[]}});await new Promise((o)=>setTimeout(o,50));
    const e=document.activeElement;return [a.includes('Borsuk'),kod().includes('Nowy'),e.id==='oKod'&&e.value==='nocna w'&&e.selectionStart===2]`);
  ['pokazał starszy stan', 'nie pokazał nowszego stanu', 'nowy stan ruszył pole, w którym ktoś pisze'].forEach((t, i) => { if (!r[i]) { klopoty++; console.log('  ' + t); } }); }

// Upuszczone pliki idą tylko do osoby pod kursorem, a do wstrzymanej wcale. Kursor pokazuje to samo, co napis
{ const c = await karta(); await c.k('Page.addScriptToEvaluateOnNewDocument', { source: UDAWANY({ ...BAZA, ludzie: [BARTEK, OLA] }) }); await c.k('Page.navigate', { url: `http://127.0.0.1:${serwer.address().port}/` }); await spij(400);
  const r = await c.js(`const cel=()=>[...document.querySelectorAll('.cel')].map((e)=>e.dataset.id||'pliki').join(),napis=()=>document.querySelector('.info.jest')?.textContent||'',w=[];
    const poszlo=()=>JSON.stringify(__pol.splice(0)),cisza=()=>cel()===''&&napis()==='';
    ${nad('dragenter', '.wiersz')};w.push(cel()==='2'&&napis().startsWith('Upuść, a poleci')&&__kursor==='copy');${nad('dragover', '.moj')};w.push(cel()===''&&napis().includes('z listy')&&__kursor==='none');
    ${nad('drop', '.moj')};w.push(poszlo()==='[]'&&cisza()&&!__kursor.includes('otwiera'));${nad('dragover', '.wiersz')};document.body.dispatchEvent(new DragEvent('dragleave',{bubbles:true}));w.push(cisza());
    ${nad('drop', '.wiersz', 3)};w.push(poszlo()==='[["upuszczone:2",3]]'&&cisza()&&!__kursor.includes('otwiera'));
    ${nad('dragover', '.wiersz', 0)};w.push(cisza()&&__kursor==='none');${nad('drop', '.wiersz', 0)};w.push(poszlo()==='[]'&&!__kursor.includes('otwiera'));
    __zd.stan({payload:{...__s,numer:11,ludzie:[{...__s.ludzie[0],lacznosc:'wstrzymano',stop:true}]}});${nad('dragover', '.wiersz')};w.push(cel()===''&&napis().includes('wznów')&&__kursor==='none');${nad('drop', '.wiersz')};w.push(poszlo()==='[]');
    __zd.stan({payload:{...__s,numer:12}});window.chrome={};${nad('drop', '.wiersz')};w.push(document.body.textContent.includes('Nie wiadomo, gdzie te pliki leżą'));
    ${nad('dragover', '.wiersz')};const bylo=cel()==='2';await new Promise((o)=>setTimeout(o,1200));w.push(bylo&&cisza());
    return w`);
  ['nie zaznacza osoby pod plikami', 'zaznacza kogoś, choć pliki są obok', 'wysyła upuszczone obok', 'zaznaczenie zostaje po wyjściu z okna', 'nie wysyła upuszczonych na osobę', 'zaznacza osobę pod przeciąganym tekstem', 'wysyła przeciągnięty tekst', 'zaznacza wstrzymaną', 'wysyła do wstrzymanej', 'nie mówi, że się nie udało', 'zaznaczenie zostaje, gdy mysz wyjechała po cichu'].forEach((t, i) => { if (!r[i]) { klopoty++; console.log('  upuszczanie: ' + t); } }); }

if (OBRAZKI) { // dwa zbiorcze obrazki zamiast kilkudziesięciu osobnych
  zdjecia.sort((a, b) => EKRANY.findIndex((e) => e[0] === a[0]) - EKRANY.findIndex((e) => e[0] === b[0]));
  const c = await karta();
  for (const wys of [660, 520]) { const z = zdjecia.filter((x) => x[1] === wys);
    await c.k('Emulation.setDeviceMetricsOverride', { width: 8 * 250 + 20, height: Math.ceil(z.length / 8) * (wys * .62 + 32) + 20, deviceScaleFactor: 1, mobile: false });
    await c.js(`document.body.style.cssText='margin:10px;display:grid;grid-template-columns:repeat(8,1fr);gap:8px;font:12px sans-serif;background:#99a';document.body.innerHTML=${JSON.stringify(z.map(([n, , d]) => `<div>${n}<br><img style="width:238px" src="data:image/png;base64,${d}"></div>`).join(''))};await Promise.all([...document.images].map((i)=>i.decode()))`);
    writeFileSync(join(OBRAZKI, `okno-${wys}.png`), Buffer.from((await c.k('Page.captureScreenshot', { format: 'png' })).data, 'base64')); } }
edge.kill(); serwer.close();
console.log(klopoty ? `Do poprawy: ${klopoty}` : `Wszystko w porządku, ekranów: ${EKRANY.length}, każdy w dwóch wysokościach.`);
process.exit(klopoty ? 1 : 0);
