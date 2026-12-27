// Gra wszystkie ruchy przy brzegu ekranu na udawanym zegarze i zatrzymuje je w wybranych chwilach.
// Użycie: node narzedzia/sprawdz-przejscie.mjs [folder na obrazki]
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { otworz } from './przegladarka.mjs';

const OBRAZKI = process.argv[2], P = await otworz(); let klopoty = 0; const zle = (t) => { klopoty++; console.log('  ' + t); };
// Zegar rusza się tylko na polecenie, więc każda próba daje te same obrazy
const ZEGAR = `{let T=1000,n=0;const R=new Map(),C=new Map();performance.now=()=>T;requestAnimationFrame=(f)=>(R.set(++n,f),n);cancelAnimationFrame=(i)=>R.delete(i);setTimeout=(f,ms=0)=>(C.set(++n,{f,k:T+ms}),n);clearTimeout=(i)=>C.delete(i);
  window.__dalej=async(ms,stoi)=>{const k=T+ms;while(T<k-.01){T+=1000/60;for(const[i,c]of[...C])if(c.k<=T){C.delete(i);c.f()}if(stoi)continue;const r=[...R.values()];R.clear();for(const f of r)f(T);for(let i=0;i<40;i++)await null}};window.__klatek=()=>R.size}`;
const TAURI = `window.__w=[];window.__z={};window.__TAURI__={core:{invoke:async(n,a)=>{__w.push([n,a])}},event:{listen:async(n,f)=>{__z[n]=f}}};`;
const OLA = 'Srebrna Czapla 5520', JA = 'Miedziany Borsuk 4827', ZLE = '<img src=x class=zlosliwe onerror=alert(1)>';
const tak = (sprawa) => ({ co: 'tak', sprawa }), nie = (sprawa) => ({ co: 'nie', sprawa }), g = (napis, polecenie) => ({ napis, polecenie });
const karta = (o) => ({ kod: OLA, strona: 'prawa', od: 'Ola', pod: "pytanie od Claude'a", tekst: 'Jak liczysz darmową dostawę: przed rabatem czy po nim?', stan: '', przyciski: [], rozmowy: [], rozmowa: null, jeszcze: 0, ...o });
const PYTANIE = karta({ przyciski: [g("Oddaj Claude'owi", tak(7)), g('Odpisz', { co: 'pokaz', sprawa: 7, odpisz: true }), g('Odrzuć', nie(7))], rozmowy: [{ id: 'a', nazwa: 'sklep-z-herbata' }, { id: 'b', nazwa: 'strona' }], rozmowa: 'a', jeszcze: 2 });
const DLUGA = karta({ od: 'Bartłomiej Wspaniały z Trzeciego Piętra', tekst: `${ZLE} `.repeat(14), stan: '8,2 GB. To więcej niż 5 GB na dobę, więc bez Twojej zgody nie wejdzie.', przyciski: [g('Odbierz', tak(8)), g('Odrzuć', nie(8))], jeszcze: 12 });
const AUTO = karta({ stan: 'Czyta folder sklep-z-herbata', przyciski: [g('Zatrzymaj', { co: 'zatrzymaj', nr: { czas: 1, los: 2 } })] });
const list = (kierunek, tempo, o) => ({ co: 'list', kierunek, tempo, strona: 'prawa', kod: OLA, pieczec: kierunek === 'od' ? OLA : JA, karta: karta(), za_ms: 610, ...o });
const plik = (czesc, o) => ({ co: 'plik', nr: 'a1', kierunek: 'od', strona: 'prawa', kod: OLA, nazwa: 'nagranie-ze-sklepu-z-herbatą-ostateczne.mp4', bajty: 1.84e9, czesc, napis: 'jeszcze 28 s', ...o });
// Nazwa, zdarzenia [chwila, ruch], chwile zdjęć, reszta. Do chwili `blokada` ekran jest zablokowany, więc zegar idzie, a przeglądarka nie rysuje
const SCENY = [
  ['przylot', [[0, list('od', 'pelne', { karta: PYTANIE })]], [430, 560, 640, 760, 860, 960, 1500]],
  ['przylot z lewej', [[0, list('od', 'zwykle', { strona: 'lewa', karta: { ...DLUGA, strona: 'lewa' } })]], [560, 700, 1500]],
  ['odlot', [[0, list('do', 'pelne')]], [120, 260, 420, 560, 700], { sama: true }], ['odlot w lewo', [[0, list('do', 'zwykle', { strona: 'lewa' })]], [420, 560]],
  ['mrugnięcie', [[0, list('od', 'mrugniecie')]], [120], { sama: true }], ['uchylone', [[0, { co: 'uchyl', strona: 'prawa', kod: OLA }]], [600]], ['utknął', [[0, { co: 'utknal', strona: 'prawa', kod: OLA, pieczec: JA }]], [500, 1500], { sama: true }],
  ['pukanie', [[0, { co: 'puka', strona: 'prawa', kod: OLA, karta: karta({ od: OLA, pod: 'ktoś nowy puka', tekst: 'Otwórz tylko komuś, z kim właśnie rozmawiasz.', przyciski: [g('Otwórz', tak(-1)), g('Nie teraz', nie(-1))] }) }]], [80, 2200]],
  ['plik', [[0, plik(.1)], [600, plik(.62)], [1500, plik(1)]], [1200, 2300], { sama: true }], ['plik w lewo', [[0, plik(.1, { kierunek: 'do', strona: 'lewa' })], [600, plik(.5, { kierunek: 'do', strona: 'lewa' })]], [1300]],
  ['zatrzymaj', [[0, list('od', 'pelne', { karta: AUTO })], [2000, { co: 'schowaj' }], [2000, list('do', 'zwykle')]], [1500, 2150, 2400], { sama: true }],
  ['odpisane', [[0, list('od', 'pelne', { karta: PYTANIE })], [2000, { co: 'schowaj' }], [2000, list('do', 'zwykle')]], [2150, 2400], { sama: true }],
  ['odpowiedź pod blokadą', [[0, list('od', 'zwykle', { karta: AUTO })], [1500, { co: 'schowaj' }], [1500, list('do', 'zwykle')]], [6000, 6700], { sama: true, blokada: 6000 }],
  ['zaległe listy', [[0, { co: 'uchyl', strona: 'prawa', kod: OLA }], ...Array.from({ length: 9 }, () => [400, list('od', 'zwykle')])], [600], { sama: true }],
  ['bez ruchu', [[0, list('od', 'pelne', { karta: PYTANIE })]], [90, 600], { spokojnie: true }], ['bez karty graficznej', [[0, list('od', 'pelne', { karta: DLUGA })]], [600], { plasko: true }],
];
const zdjecia = [];
async function scena([nazwa, zdarzenia, chwile, o = {}]) {
  const c = await P.karta({ przed: ZEGAR + TAURI + (o.plasko ? '{const g=HTMLCanvasElement.prototype.getContext;HTMLCanvasElement.prototype.getContext=function(t,...a){return t==="webgl2"?null:g.call(this,t,...a)}}' : ''), w: 560, h: 720, spokojnie: o.spokojnie }); await c.idz(P.adres + 'przejscie.html'); await c.js("document.documentElement.style.background='linear-gradient(120deg,#2b3140,#5d6a80)'");
  let t = 0; const kroki = [...zdarzenia.map(([k, r]) => [k, r]), ...chwile.map((k) => [k])].sort((a, b) => a[0] - b[0]);
  for (const [k, r] of kroki) {
    await c.js(`await __dalej(${k - t},${k <= o.blokada})`); t = k; if (r) { await c.js(`__z.ruch({payload:${JSON.stringify(r)}});for(let i=0;i<40;i++)await null`); continue; }
    const w = await c.js(`const k=document.getElementById('karta').getBoundingClientRect(),z=[];if(document.querySelector('.zlosliwe'))z.push('cudzy tekst wszedł jako kod strony');for(const e of document.querySelectorAll('#karta b,#karta p,#karta footer,#karta button')){const r=e.getBoundingClientRect();if(r.right>k.right-10||r.bottom>k.bottom-6||r.left<k.left+10)z.push('wystaje z karty: '+e.textContent.slice(0,30))}return z`);
    for (const x of w) zle(`${nazwa} ${k}: ${x}`); if (OBRAZKI) zdjecia.push([`${nazwa} ${k}`, await c.zdjecie()]);
  }
  // Wszystko się kiedyś kończy: karta z przyciskami na polecenie, reszta sama. Potem okno leży za ekranem i nie rysuje.
  if (!o.sama) await c.js("await __dalej(300);__z.ruch({payload:{co:'schowaj'}});__z.ruch({payload:{co:'domknij'}})"); await c.js('await __dalej(14000)');
  const [koniec, klatek, kartka] = await c.js("const o=__w.filter((x)=>x[0]==='pasek').at(-1);const k=__w.filter((x)=>x[0]==='kartka').at(-1);return [o&&o[1].strona,__klatek(),k?k[1].poloz||!!k[1].karta:false]");
  if (koniec !== null) zle(`${nazwa}: okno zostało na ekranie`); if (klatek) zle(`${nazwa}: rysuje w spoczynku`); if (kartka) zle(`${nazwa}: klikalna karta została na ekranie`);
  for (const b of c.bledy) zle(`${nazwa}: ${b}`); c.zamknij();
}
const kolej = SCENY.slice(); await Promise.all(Array.from({ length: 5 }, async () => { while (kolej.length) { const s = kolej.shift(); try { await scena(s); } catch (e) { zle(`${s[0]}: ${e.message}`); } } }));

// Kartka pliku jedzie równo. Postęp przychodzi mniej więcej co 300 ms, więc ruch, który zdąży się skończyć przed następnym, wygląda jak zacinanie.
{
  // Zdarzenia [chwila, ruch], a w odpowiedzi `co` z każdej klatki. Zwykle szerokość wysuniętej kartki, `null` gdy jej nie widać.
  const NAPIS = "(e=>+e.style.opacity?e.textContent:'')(document.getElementById('etykieta'))", napisy = (w) => w.filter((x, i, a) => x !== a[i - 1]).filter(Boolean).map((x) => x.split(',')[0]).join(' | ');
  const jazda = async (zdarzenia, ile, co = 'Ruch.st.plik[0]?.wid??null') => {
    const c = await P.karta({ przed: ZEGAR + TAURI, w: 560, h: 720 }); await c.idz(P.adres + 'przejscie.html');
    const w = await c.js(`const z=${JSON.stringify(zdarzenia)},w=[];for(let t=0;t<${ile};t+=1000/60){while(z.length&&z[0][0]<=t)__z.ruch({payload:z.shift()[1]});await __dalej(1000/60);w.push(${co})}return w`);
    for (const b of c.bledy) zle('jazda: ' + b); c.zamknij(); return w;
  };
  const co300 = (od, ile, krzywo) => Array.from({ length: ile }, (_, i) => { const t = i * 300 + (krzywo ? [0, 70, -60, 40, -30, 90][i % 6] : 0); return [Math.max(0, t), plik(od + t / 20000)]; });
  for (const [nazwa, krzywo, naj] of [['równe odstępy', false, 1.2], ['nierówne odstępy', true, 2.5]]) for (const kierunek of ['od', 'do']) {
    const w = await jazda(co300(.05, 20, krzywo).map(([t, r]) => [t, { ...r, kierunek }]), 6000), v = w.slice(120, 340).map((x, i, a) => i ? Math.abs(x - a[i - 1]) : 0).slice(1);
    if (w.slice(30).includes(null)) zle(`jazda, ${nazwa}: kartka zniknęła`); else if (!(Math.min(...v) > 0 && Math.max(...v) / Math.min(...v) < naj)) zle(`jazda, ${nazwa}: ruch szarpie, od ${Math.min(...v).toFixed(2)} do ${Math.max(...v).toFixed(2)} px na klatkę`);
  }
  // Postęp przychodzi akurat wtedy, gdy kartka miała uznać, że przesyłka stanęła
  const pozno = await jazda([[0, plik(.1)], [8300, plik(.2)]], 10000); if (pozno.slice(8600 * 60 / 1000).includes(null)) zle('jazda: kartka zniknęła tuż po nowym postępie');
  // Naraz idzie kilka paczek. Kartka zostaje przy swojej, a gdy ta dojdzie, bierze następną.
  const dwie = await jazda(Array.from({ length: 8 }, (_, i) => [[i * 300, plik(.1 + i * .02)], [i * 300 + 150, plik(.7 + i * .02, { nr: 'b2' })]]).flat(), 2400);
  if (Math.max(...dwie) > 248 * .3) zle('jazda: kartka skacze między dwiema paczkami');
  const PO_SOBIE = [[0, plik(.9)], [300, plik(1)], [450, plik(.5, { nr: 'b2' })], [750, plik(.5, { nr: 'b2' })]];
  const potem = await jazda(PO_SOBIE, 5000); if (!(Math.abs(potem.at(-1) - 124) < 1)) zle('jazda: po pierwszej paczce nie widać drugiej');
  if (Math.max(...potem.slice(2500 * 60 / 1000, 2600 * 60 / 1000)) < 290) zle('jazda: „Doszło w całości” gaśnie, bo ruszyła inna paczka');
  const kolejno = napisy(await jazda(PO_SOBIE, 5000, NAPIS)); if (kolejno !== '90% | Doszło w całości | 50%') zle(`jazda: przy drugiej paczce miga stary napis: ${kolejno}`);
  // Koniec widać zawsze: także małego pliku, który cały doszedł, gdy na kartce był jeszcze poprzedni, i wielkiego, który sprawdza się dłużej, niż czeka kartka
  for (const [opis, zdarzenia, ma] of [
    ['mały plik po poprzednim', [[0, plik(.5)], [300, plik(1)], [1500, plik(.1, { nr: 'b2' })], [1800, plik(.8, { nr: 'b2' })], [1900, plik(1, { nr: 'b2' })]], '50% | Doszło w całości | Doszło w całości'],
    ['długie sprawdzanie', [[0, plik(.5)], [300, plik(.99)], [9500, plik(1)]], '50% | 99% | Doszło w całości'],
  ]) { const n = napisy(await jazda(zdarzenia, 12000, NAPIS)); if (n !== ma) zle(`jazda, ${opis}: jest „${n}”`); }
  // Gdy z drugiego brzegu przychodzi karta, napis pliku nie zostaje obok niej
  const bok = await jazda([[0, plik(.34)], [600, list('od', 'pelne', { strona: 'lewa', karta: { ...PYTANIE, strona: 'lewa' } })]], 2600, NAPIS); if (bok.at(-1)) zle(`jazda: obok karty z drugiego brzegu został napis „${bok.at(-1)}”`);
  // Koniec tej, którą widać, nie ginie pod postępem innej, gdy oba czekają na koniec lotu listu
  for (const [k1, k2] of [[700, 800], [800, 700]]) {
    const n = napisy(await jazda([[0, plik(.9)], [600, list('do', 'zwykle')], ...[[k1, plik(1)], [k2, plik(.5, { nr: 'b2' })]].sort((a, b) => a[0] - b[0])], 4000, NAPIS)); if (n !== '90% | Doszło w całości') zle(`jazda: koniec paczki zginął w kolejce: ${n}`);
  }
  // Postęp pliku nie rozdziela karty i koperty, w którą ta karta ma się złożyć
  const zlozona = await jazda([[0, list('od', 'pelne', { karta: AUTO })], [2000, { co: 'schowaj' }], [2000, plik(.3)], [2000, list('do', 'zwykle')]], 2300, 'Ruch.st.list[0]?.alfa??1'); if (Math.min(...zlozona.slice(2010 * 60 / 1000)) < .95) zle('jazda: przez postęp pliku karta gaśnie, zamiast złożyć się w kopertę');
  // List od nas nie zabiera karty, na której człowiek jeszcze niczego nie nacisnął. Zabiera ją dopiero jej własna odpowiedź.
  for (const [k, ma] of [[AUTO, 'zatrzymaj'], [PYTANIE, 'tak']]) {
    const w = await jazda([[0, list('od', 'pelne', { karta: k })], [2000, list('do', 'zwykle')]], 4500, "__w.filter((x)=>x[0]==='kartka').at(-1)?.[1].karta?.przyciski[0]?.polecenie.co??null"); if (w.at(-1) !== ma) zle(`jazda: list do kogoś zabrał z ekranu kartę „${ma}”`);
  }
  // Plik dochodzi, gdy na wierzchu leży karta
  const pod = await jazda([[0, plik(.9)], [600, list('od', 'pelne', { karta: PYTANIE })], [2500, plik(1)]], 3200); if (pod[2400 * 60 / 1000] === null || pod.at(-1) !== null) zle('jazda: skończony plik zostaje pod kartą');
}

// Klikalna karta ma leżeć na narysowanej bez żadnej różnicy, a kliknięcie tuż po wysunięciu się nie liczy
for (const dpr of [1, 1.5]) {
  const a = await P.karta({ przed: ZEGAR + TAURI, w: 560, h: 720, dpr }), b = await P.karta({ przed: ZEGAR + TAURI, w: 352, h: 208, dpr }); await a.idz(P.adres + 'przejscie.html'); await b.idz(P.adres + 'karta.html');
  if (!await a.js("return __w.some((x)=>x[0]==='kartka'&&x[1].karta===null)&&__w.some((x)=>x[0]==='pasek'&&x[1].strona===null)")) zle('świeża strona nie odsunęła okien, które mogły zostać na ekranie');
  await a.js(`__z.ruch({payload:${JSON.stringify(list('od', 'pelne', { karta: PYTANIE }))}});await __dalej(2000)`);
  const p = await a.js("return __w.filter((x)=>x[0]==='kartka').at(-1)[1]"); if (!p.poloz) zle('pasek nie położył karty'); await b.js(`__z.kartka({payload:${JSON.stringify(p)}});await __dalej(400)`);
  await b.js("document.querySelector('#karta .glowny').click()"); if (await b.js("return __w.length")) zle('kliknięcie tuż po wysunięciu karty coś zrobiło');
  await b.js("await __dalej(200);document.querySelector('#karta .glowny').click()"); const w = JSON.stringify(await b.js('return __w')); if (w !== JSON.stringify([['z_karty', { polecenie: { co: 'tak', sprawa: 7 } }]])) zle('zły przycisk główny: ' + w);
  await b.js("document.getElementById('karta').classList.remove('czeka');for(const e of [document,document.getElementById('karta')])0;await __dalej(50)");
  for (const c of [a, b]) await c.js("document.documentElement.style.background='#445'"); const [x, y] = [await a.zdjecie(), await b.zdjecie()];
  const r = await a.js(`const o=async(d)=>{const i=await createImageBitmap(await(await fetch(d)).blob());const c=new OffscreenCanvas(i.width,i.height).getContext('2d');c.drawImage(i,0,0);return c};`.replace('await(await fetch(d)).blob()', "new Blob([Uint8Array.from(atob(d),(z)=>z.charCodeAt(0))],{type:'image/png'})") + `const A=await o('${x}'),B=await o('${y}'),k=${dpr},m=Math.ceil(14*k),w=352*k-2*m,h=208*k-2*m,p=A.getImageData(120*k+m,256*k+m,w,h).data,q=B.getImageData(m,m,w,h).data;let n=0,d=0;for(let i=0;i<p.length;i+=4){const r=Math.max(Math.abs(p[i]-q[i]),Math.abs(p[i+1]-q[i+1]),Math.abs(p[i+2]-q[i+2]));if(r){n++;d=Math.max(d,r)}}return [n,d]`);
  if (r[1] > 24) { zle(`karta różni się od rysunku przy ${dpr}: ${r[0]} pikseli, najwięcej o ${r[1]}`); if (OBRAZKI) for (const [n, d] of [['rysunek', x], ['karta', y]]) writeFileSync(join(OBRAZKI, `roznica-${dpr}-${n}.png`), Buffer.from(d, 'base64')); } else console.log(`przekazanie karty przy powiększeniu ${dpr}: różnych pikseli ${r[0]}, najwięcej o ${r[1]}`);

  // Następna sprawa wchodzi pod ten sam przycisk bez chowania karty.
  const druga = { ...p.karta, przyciski: [g('Odbierz', tak(8)), g('Odrzuć', nie(8))] };
  await b.js(`__z.kartka({payload:${JSON.stringify({ karta: druga, poloz: true })}})`);
  const klik = "document.querySelector('#karta .glowny').click()";
  await b.js('await __dalej(150);' + klik);
  if (await b.js('return __w.length') !== 1) zle('drugie kliknięcie zatwierdziło następną sprawę');
  await b.js('await __dalej(400);' + klik);
  if (!await b.js('return __w.length === 2 && __w[1][1].polecenie.sprawa === 8')) zle('druga sprawa nie przyjęła kliknięcia po zwłoce');
  // Ta sama sprawa, ale odpowie inna rozmowa
  await b.js(`__z.kartka({payload:${JSON.stringify({ karta: { ...druga, rozmowa: 'inna' }, poloz: true })}})`);
  await b.js('await __dalej(150);' + klik);
  if (await b.js('return __w.length') !== 2) zle('drugie kliknięcie oddało pytanie rozmowie, której nikt nie zdążył zobaczyć');
  // Myszka stoi, a karta pod nią się zmienia. Silnik trzyma tylko tę, o której wie.
  const trzyma = async () => JSON.stringify((await b.js('return __w.splice(0)')).map((x) => x[1].polecenie)), TAK = JSON.stringify([{ co: 'trzymaj', tak: true }]);
  await b.js("__w.length=0;document.dispatchEvent(new MouseEvent('mouseenter'))"); if (await trzyma() !== TAK) zle('myszka nad kartą jej nie trzyma');
  const nastepna = (karta) => b.js(`__z.kartka({payload:${JSON.stringify({ karta, poloz: true })}})`);
  await nastepna({ ...druga, przyciski: [g('Odbierz', tak(9)), g('Odrzuć', nie(9))] }); if (await trzyma() !== TAK) zle('następna karta pod nieruchomą myszką nie jest trzymana');
  await nastepna({ ...druga, jeszcze: 5, przyciski: [g('Odbierz', tak(9)), g('Odrzuć', nie(9))] }); if (await trzyma() !== '[]') zle('ta sama karta jest trzymana drugi raz');
  await b.js("document.dispatchEvent(new MouseEvent('mouseleave'))"); await trzyma(); await nastepna(druga); if (await trzyma() !== '[]') zle('karta jest trzymana, choć myszki nad nią nie ma');
  // „Zatrzymaj” następnego pytania wchodzi na miejsce poprzedniego
  const stop = (los, stan) => ({ ...AUTO, stan, przyciski: [g('Zatrzymaj', { co: 'zatrzymaj', nr: { czas: 1, los } })] }), stoj = "document.querySelector('#karta footer button').click()";
  await nastepna(stop(1, 'Czeka na załączniki')); await b.js("document.getElementById('karta').classList.remove('czeka');await __dalej(600);document.dispatchEvent(new MouseEvent('mouseenter'))"); await trzyma();
  await nastepna(stop(1, 'Czyta folder sklep')); if (await trzyma() !== '[]') zle('to samo pytanie jest trzymane drugi raz');
  await nastepna(stop(2, 'Czyta folder sklep')); if (await trzyma() !== TAK) zle('karta następnego pytania pod nieruchomą myszką nie jest trzymana');
  await b.js('await __dalej(150);' + stoj); if (await trzyma() !== '[]') zle('kliknięcie wymierzone w poprzednie pytanie zatrzymało następne');
  await b.js('await __dalej(400);' + stoj); if (await trzyma() !== JSON.stringify([{ co: 'zatrzymaj', nr: { czas: 1, los: 2 } }])) zle('„Zatrzymaj” nie działa po zwłoce');
}
if (OBRAZKI) {
  zdjecia.sort((a, b) => SCENY.findIndex((s) => a[0].startsWith(s[0] + ' ' + a[0].split(' ').pop())) - SCENY.findIndex((s) => b[0].startsWith(s[0] + ' ' + b[0].split(' ').pop())));
  const c = await P.karta({ w: 1980, h: Math.ceil(zdjecia.length / 7) * 380 + 20 });
  await c.js(`document.body.style.cssText='margin:10px;display:grid;grid-template-columns:repeat(7,1fr);gap:6px;font:12px sans-serif';document.body.innerHTML=${JSON.stringify(zdjecia.map(([n, d]) => `<div>${n}<br><img style="width:272px" src="data:image/png;base64,${d}"></div>`).join(''))};await Promise.all([...document.images].map((i)=>i.decode()))`);
  writeFileSync(join(OBRAZKI, 'przejscie.png'), Buffer.from(await c.zdjecie(), 'base64'));
}
await P.zamknij(); console.log(klopoty ? `Do poprawy: ${klopoty}` : `Wszystko w porządku, scen: ${SCENY.length}.`); process.exit(klopoty ? 1 : 0);
