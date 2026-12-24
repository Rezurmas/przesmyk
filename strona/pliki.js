// Przesyłanie pliku: kartka wysuwa się spod koronki dokładnie tyle, ile już doszło. Każdy plik ma na kartce własny papierowy rysunek.
'use strict';
const Pliki = (() => {
  const C = { kob: '#2C5AA0', gran: '#14305F', jasny: '#6E97D6', krem: '#FFFBF1', krem2: '#EFE2C8', czer: '#C23B2B', czer2: '#9E2D20', zlo: '#E0A030', zlo2: '#F3C566', ziel: '#3F7F4E', ziel2: '#8FA343', brz: '#E98B36' };
  const LISTA = [
    { id: 'sklep', nazwa: 'Projekt', ile: 120e6, rys: sklep }, { id: 'film', nazwa: 'Nagranie', ile: 1.8e9, rys: nagranie },
    { id: 'foto', nazwa: 'Zdjęcia', mnogie: true, ile: 6e9, rys: zdjecia }, { id: 'gra', nazwa: 'Gra', ile: 48e9, rys: gra },
  ], TEMPO = [10, 20, 50, 100, 300, 600, 1000];

  // ---------- wycinanie z papieru: każdy kształt ma pod sobą cień ----------
  const k = (d, f, cien = 1, t = '') => `${cien ? `<path d="${d}" fill="#2A1400" opacity=".2" transform="translate(${2.2 * cien} ${3 * cien})${t && ' ' + t}"/>` : ''}<path d="${d}" fill="${f}"${t && ` transform="${t}"`}/>`;
  const pr = (x, y, w, h) => `M${x} ${y}h${w}v${h}h${-w}z`, wiel = (...p) => 'M' + p.map((q) => q.join(' ')).join('L') + 'z', kolo = (x, y, r) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0z`;
  const kwiat = (x, y, r, a, b, n = 6) => k(Array.from({ length: n }, (_, i) => kolo(x + Math.cos(i / n * 6.283) * r * .62, y + Math.sin(i / n * 6.283) * r * .62, r * .42)).join('') + kolo(x, y, r * .5), a) + k(kolo(x, y, r * .36), b, 0);
  const luk = (x, y, w, h) => `M${x} ${y + h}V${y + w / 2}a${w / 2} ${w / 2} 0 0 1 ${w} 0V${y + h}z`, swierk = (x, y, h, f) => k(wiel([x, y - h], [x + h * .2, y - h * .62], [x + h * .11, y - h * .62], [x + h * .29, y - h * .3], [x + h * .16, y - h * .3], [x + h * .36, y], [x - h * .36, y], [x - h * .16, y - h * .3], [x - h * .29, y - h * .3], [x - h * .11, y - h * .62], [x - h * .2, y - h * .62]), f);

  function sklep() { // ulica z witrynami
    const dom = (x, w, h, sc, da, ma, szczyt, tow) => {
      const g = 214, y = g - h; let s = ''; s += szczyt === 'troj' ? k(wiel([x - 7, y], [x + w / 2, y - 44], [x + w + 7, y]), da) : szczyt === 'schod' ? k(wiel([x - 3, y], [x - 3, y - 13], [x + w * .2, y - 13], [x + w * .2, y - 27], [x + w * .38, y - 27], [x + w * .38, y - 40], [x + w * .62, y - 40], [x + w * .62, y - 27], [x + w * .8, y - 27], [x + w * .8, y - 13], [x + w + 3, y - 13], [x + w + 3, y]), da) : k(pr(x - 6, y - 12, w + 12, 13), da);
      s += k(pr(x, y, w, h), sc); const n = Math.round((w - 16) / 31), kr = (w - 14) / n; for (let r = 0; r < Math.floor((h - 108) / 38 + .3); r++) for (let i = 0; i < n; i++) s += k(luk(x + 7 + kr * i + kr / 2 - 8, y + 13 + r * 38, 16, 24), r + i & 1 ? C.zlo2 : C.gran, 0);
      const my = g - 88, z = Math.round((w + 8) / 17), sz = (w + 8) / z; s += k(pr(x + 9, my + 10, w - 46, 58), C.gran, 0) + k(pr(x + w - 31, my + 8, 23, 80), ma, .6) + k(kolo(x + w - 26, my + 52, 2.6), C.zlo2, 0) + tow(x + 9, my + 68, w - 46) + k(pr(x + 5, my + 68, w - 38, 7), C.krem, .7);
      let d = ''; for (let i = 0; i < z; i++) d += `M${x - 4 + i * sz} ${my - 6}h${sz}v20a${sz / 2} ${sz / 2} 0 0 1 ${-sz} 0z`; s += k(d, C.krem, 1.4); for (let i = 0; i < z; i += 2) s += `<path d="M${x - 4 + i * sz} ${my - 6}h${sz}v20a${sz / 2} ${sz / 2} 0 0 1 ${-sz} 0z" fill="${ma}"/>`; return s;
    };
    const chleb = (x, y, w) => Array.from({ length: Math.floor(w / 25) }, (_, i) => k(`M${x + 6 + i * 25} ${y}q-3 -17 9 -18q13 0 10 18z`, i & 1 ? C.brz : C.zlo, .5)).join(''), butelki = (x, y, w) => Array.from({ length: Math.floor(w / 17) }, (_, i) => k(`M${x + 6 + i * 17} ${y}v-19l3 -6v-9h5v9l3 6v19z`, [C.ziel2, C.czer, C.jasny][i % 3], .5)).join('');
    const kwiaty = (x, y, w) => Array.from({ length: Math.floor(w / 27) }, (_, i) => k(pr(x + 14 + i * 27, y - 24, 2.5, 16), C.ziel2, 0) + kwiat(x + 15 + i * 27, y - 29, 11, [C.czer, C.krem, C.zlo][i % 3], C.zlo2) + k(wiel([x + 6 + i * 27, y - 12], [x + 25 + i * 27, y - 12], [x + 22 + i * 27, y], [x + 9 + i * 27, y]), C.brz, .4)).join(''), ksiazki = (x, y, w) => Array.from({ length: Math.floor(w / 9) }, (_, i) => k(pr(x + 5 + i * 9, y - 26 - i * 7 % 11, 7.5, 26 + i * 7 % 11), [C.czer, C.zlo, C.jasny, C.krem2, C.ziel][i % 5], 0)).join('');
    let s = `<rect width="1300" height="240" fill="#F7E3B4"/>` + k(kolo(640, 60, 30), C.zlo, 0) + k(pr(0, 212, 1300, 30), '#C9A468');
    [[26, 146, 138, C.czer, C.gran, C.czer, 'troj', chleb], [180, 118, 168, C.krem, C.czer2, C.kob, 'schod', ksiazki], [312, 164, 126, C.jasny, C.gran, C.zlo, 'plask', kwiaty], [490, 112, 152, C.zlo, C.czer, C.ziel, 'troj', butelki], [668, 150, 134, C.krem2, C.kob, C.czer, 'schod', chleb], [834, 128, 162, C.ziel, C.czer2, C.zlo, 'plask', ksiazki], [978, 156, 128, C.czer, C.gran, C.kob, 'troj', kwiaty], [1150, 120, 158, C.jasny, C.czer, C.czer, 'schod', butelki]].forEach((d) => { s += dom(...d); });
    for (const x of [172, 482, 826]) s += k(pr(x - 2, 128, 4, 86), C.gran) + k(kolo(x, 122, 8), C.zlo2, .6); return s;
  }
  function nagranie() { // taśma: ptak leci klatka po klatce
    let s = `<rect width="1300" height="240" fill="${C.gran}"/>`; for (let i = 0; i < 44; i++) s += `<rect x="${10 + i * 30}" y="13" width="15" height="19" rx="3" fill="#F7E3B4"/><rect x="${10 + i * 30}" y="208" width="15" height="19" rx="3" fill="#F7E3B4"/>`;
    for (let i = 0; i < 6; i++) {
      const x = 14 + i * 214, W = 200, y = 45, H = 150, a = [-1, -.2, .8, 1, .1, -.8][i], bx = x + 44 + i * 21, by = y + 74 - i * 9 + a * 5, id = `pl-k${i}`;
      s += `<clipPath id="${id}"><rect x="${x}" y="${y}" width="${W}" height="${H}" rx="5"/></clipPath><g clip-path="url(#${id})"><rect x="${x}" y="${y}" width="${W}" height="${H}" fill="#F6C871"/>` + k(kolo(x + 158 - i * 13, y + 42, 23), C.krem, 0) + k(`M${x - 40 - i * 16} ${y + H}q70 -78 150 -34t190 -14v60z`, C.brz, 1) + swierk(x + 168 - i * 30, y + H - 6, 58, C.ziel) + swierk(x + 205 - i * 30, y + H, 44, C.ziel) + k(`M${x - 10} ${y + H + 4}v-22q50 -13 110 -2t110 -6v32z`, C.ziel2, 1);
      s += k(`M${bx - 34} ${by + 6}q10 -13 30 -13q9 -12 19 -4l11 4l-11 4q-3 15 -26 15q-12 1 -23 -6l-17 9l5 -10z`, C.czer) + k(`M${bx - 9} ${by}q-4 ${-20 * a} -24 ${-34 * a - 2}q21 -2 33 ${28 * a + 3}z`, C.krem, .7) + k(kolo(bx + 9, by - 4, 1.9), C.gran, 0) + '</g>';
    } return s;
  }
  function zdjecia() { // odbitki rozłożone na stole
    let s = `<rect width="1300" height="240" fill="#E7B56A"/>`; const foto = (x, y, kat, tlo, w) => { s += `<g transform="translate(${x} ${y}) rotate(${kat})">` + k(pr(-82, -86, 164, 172), C.krem, 1.6) + `<svg x="-72" y="-76" width="144" height="126" viewBox="0 0 144 126"><rect width="144" height="126" fill="${tlo}"/>${w}</svg></g>`; };
    foto(108, 122, -4, '#9DBCE8', k(kolo(112, 28, 14), C.zlo, 0) + k(wiel([-8, 110], [42, 26], [72, 72], [92, 46], [152, 116], [152, 130], [-8, 130]), C.kob) + k(wiel([42, 26], [58, 51], [47, 47], [40, 55], [27, 51]), C.krem, 0) + swierk(24, 122, 42, C.ziel) + swierk(50, 128, 34, C.ziel) + swierk(118, 126, 46, C.ziel));
    foto(296, 116, 3.5, '#F6C871', k(kolo(72, 62, 26), C.czer, 0) + k('M-4 68q18 -9 36 0t36 0t36 0t36 0t36 0v70h-190z', C.jasny) + k('M-4 90q18 -9 36 0t36 0t36 0t36 0t36 0v50h-190z', C.kob) + k(wiel([84, 78], [84, 26], [117, 74]), C.krem) + k(wiel([80, 76], [80, 34], [56, 72]), C.krem2) + k('M52 80h68q-7 15 -20 15h-30q-13 0 -18 -15z', C.czer));
    foto(486, 126, -2.5, C.gran, k(kolo(108, 30, 13), C.krem, 0) + k(kolo(101, 26, 12), C.gran, 0) + [[22, 20], [50, 38], [74, 16], [128, 62]].map(([a, b]) => k(kolo(a, b, 1.8), C.krem, 0)).join('') + swierk(22, 108, 66, C.ziel) + swierk(124, 110, 56, C.ziel) + k('M-4 104q70 -13 156 0v30h-160z', C.ziel) + k(wiel([34, 108], [72, 50], [110, 108]), C.zlo) + k(wiel([60, 108], [72, 64], [84, 108]), C.czer2, 0));
    foto(676, 118, 4, '#BFD5F2', k('M-4 96q70 -20 156 -6v40h-160z', C.ziel2) + k(pr(69, 60, 6, 58), C.ziel, 0) + k('M72 100q-30 -4 -34 -24q26 -2 34 20z', C.ziel) + k('M72 92q28 -4 32 -24q-24 0 -32 18z', C.ziel) + kwiat(72, 44, 40, C.zlo, C.czer2, 13));
    foto(868, 124, -3, '#F9D68D', k(pr(10, 52, 34, 80), C.czer) + k(wiel([5, 54], [27, 26], [49, 54]), C.gran) + k(pr(50, 34, 30, 96), C.krem) + k(wiel([46, 36], [65, -4], [84, 36]), C.czer2) + k(kolo(65, 54, 7), C.zlo, 0) + k(pr(86, 62, 42, 70), C.jasny) + k(wiel([82, 64], [107, 40], [132, 64]), C.czer) + [[18, 66], [31, 66], [18, 88], [31, 88], [60, 76], [94, 76], [112, 76], [94, 98], [112, 98]].map(([a, b]) => k(luk(a, b, 8, 13), C.zlo2, 0)).join(''));
    foto(1060, 118, 2.5, '#A9C7A0', k('M-4 100q60 -16 156 0v34h-160z', C.ziel) + k('M40 110q-6 -46 26 -52l-2 -22l14 11h12l13 -11l-1 26q28 26 10 50z', C.brz) + k(kolo(78, 52, 3), C.gran, 0) + k(kolo(94, 52, 3), C.gran, 0) + k(wiel([82, 60], [90, 60], [86, 65]), C.czer2, 0) + k('M40 108q-24 -2 -20 -26q3 -8 9 -2q-3 14 13 16z', C.brz));
    foto(1248, 124, -4, '#F6C871', k(kolo(60, 50, 24), C.krem, 0) + swierk(30, 120, 60, C.ziel) + swierk(64, 124, 76, C.ziel)); return s;
  }
  function gra() { // plansza oglądana z boku
    let s = `<rect width="1300" height="240" fill="#A9C6F0"/>` + k('M0 200q120 -96 260 -40t280 -20t300 10t300 -20t240 10v110h-1400z', '#7FA6DE', 1) + k('M0 222q90 -60 210 -26t230 -14t260 8t280 -18t340 14v70h-1400z', C.ziel2, 1.4);
    for (const [x, y, w] of [[90, 46, 70], [400, 34, 84], [760, 52, 66], [1080, 36, 80]]) s += k(`M${x} ${y + 18}q-13 -2 -10 -13t16 -8q3 -14 ${w * .26} -13t${w * .26} 11q15 -5 19 6t-9 17z`, C.krem);
    const klocki = (x, y, n, f) => Array.from({ length: n }, (_, i) => k(pr(x + i * 25, y, 24, 22), f) + k(pr(x + 5 + i * 25, y + 5, 14, 3), '#fff', 0).replace('/>', ' opacity=".35"/>')).join('');
    s += klocki(196, 138, 4, C.brz) + klocki(330, 96, 3, C.czer) + klocki(470, 138, 2, C.brz) + klocki(690, 112, 5, C.czer); for (const [x, y] of [[208, 118], [233, 118], [258, 118], [342, 76], [367, 76], [392, 76], [702, 92], [727, 92], [752, 92], [777, 92]]) s += k(kolo(x, y, 8.5), C.zlo) + k(pr(x - 1.4, y - 4.5, 2.8, 9), C.zlo2, 0);
    s += k('M0 214h560l18 30h-600zM612 214h700v40h-720z', C.ziel) + k('M0 226h1300v30h-1300z', C.brz, 0) + k(pr(566, 214, 40, 40), '#8CB3EC', 0);
    s += `<g transform="translate(118 171)">` + k('M-20 34l-3 9h16l4 -9zM8 34l-1 9h15l-2 -9z', C.czer2) + k('M-23 8q0 -24 22 -24t24 24v28h-46z', C.kob) + k('M-23 6q-14 14 -21 34l25 -6z', C.czer) + k('M-14 -10a16 16 0 1 1 31 0l-1 9h-29z', C.krem2) + k('M-20 -11q0 -24 22 -24t22 24z', C.gran) + k(wiel([2, -36], [19, -50], [13, -32]), C.czer) + k(kolo(8, -5, 2.3), C.gran, 0) + k('M24 12l31 -19l4 6l-31 21z', C.krem) + '</g>';
    s += `<g transform="translate(934 0)">` + k('M0 214v-104h-9v-20h13v9h10v-9h13v9h10v-9h13v20h-6v34h70v-66h-9v-22h14v10h11v-10h14v10h11v-10h14v22h-8v66h54v-34h-7v-20h13v9h10v-9h13v9h10v-9h13v20h-8v104z', C.krem) + k(luk(66, 158, 44, 56), C.gran, 0) + [[17, 124], [104, 100], [126, 100], [212, 124]].map(([x, y]) => k(luk(x, y, 11, 20), C.gran, 0)).join('') + k(wiel([112, 66], [112, 28], [150, 40], [115, 52], [115, 66]), C.czer) + k(wiel([24, 92], [24, 62], [54, 71], [27, 80], [27, 92]), C.zlo) + '</g>';
    s += `<g transform="translate(824 150)">` + k('M-40 62q-8 -40 22 -46q-2 -30 26 -30q20 0 24 16l22 4l-20 12q-6 16 -14 18q14 10 10 26z', C.ziel) + k(wiel([-34, 26], [-52, 14], [-30, 12], [-40, -4], [-18, 6], [-20, -12], [-4, -4]), C.czer, .7) + k(kolo(14, -2, 3), C.krem, 0) + k(kolo(15, -2, 1.5), C.gran, 0) + k('M-40 62q-26 0 -30 -20l-12 4l8 -18l14 14q4 8 20 8z', C.ziel) + '</g>'; return s + kwiat(420, 206, 12, C.czer, C.zlo2) + kwiat(650, 206, 12, C.krem, C.zlo) + kwiat(1250, 206, 13, C.czer, C.zlo2);
  }

  // ---------- liczby po polsku ----------
  const odm = (n, a, b, c) => `${n} ${n === 1 ? a : n % 10 > 1 && n % 10 < 5 && (n % 100 < 12 || n % 100 > 14) ? b : c}`, liczba = (x, d) => x.toLocaleString('pl-PL', { maximumFractionDigits: d, minimumFractionDigits: 0 });
  const rozmiar = (b) => (b >= 1e9 ? `${liczba(b / 1e9, b >= 1e10 ? 0 : 1)} GB` : `${liczba(b / 1e6, 0)} MB`), sekundy = (f, v) => f.ile * 8 / (v * 1e6 * .94);
  function czas(s) {
    if (s < 1.5) return 'sekundę'; if (s < 60) { const n = Math.round(s); return n === 60 ? 'minutę' : odm(n, 'sekundę', 'sekundy', 'sekund'); }
    if (s < 3570) { let m = Math.floor(s / 60), r = Math.round(s - m * 60); if (r === 60) { m++; r = 0; } if (m >= 10) { m = Math.round(s / 60); r = 0; } return odm(m, 'minutę', 'minuty', 'minut') + (r ? ' ' + odm(r, 'sekundę', 'sekundy', 'sekund') : ''); }
    let g = Math.floor(s / 3600), m = Math.round((s - g * 3600) / 60); if (m === 60) { g++; m = 0; } if (g >= 10) { g = Math.round(s / 3600); m = 0; } return odm(g, 'godzinę', 'godziny', 'godzin') + (m ? ' ' + odm(m, 'minutę', 'minuty', 'minut') : '');
  }
  const krotko = (s) => { // to samo na wielki napis: 41 s, 2 min 33 s, 1 godz. 8 min
    if (s < 59.5) return `${Math.max(1, Math.round(s))} s`; if (s < 3570) { let m = Math.floor(s / 60), r = Math.round(s - m * 60); if (r === 60) { m++; r = 0; } if (m >= 10) { m = Math.round(s / 60); r = 0; } return `${m} min` + (r ? ` ${r} s` : ''); }
    let g = Math.floor(s / 3600), m = Math.round((s - g * 3600) / 60); if (m === 60) { g++; m = 0; } if (g >= 10) { g = Math.round(s / 3600); m = 0; } return `${g} godz.` + (m ? ` ${m} min` : '');
  };
  const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x)), osiad = (x) => 1 - (1 - x) ** 3, plynnie = (x) => x * x * (3 - 2 * x);
  const zMalej = (f) => f.nazwa.charAt(0).toLowerCase() + f.nazwa.slice(1);

  function zaloz(el, { spokojnie = false } = {}) {
    el.classList.add('pl'); el.innerHTML = `
      <div class="pl-stol"><div class="pl-tor"><p class="pl-czas"><span>około</span> <b></b></p><div class="pl-kartka"><svg class="pl-rys" viewBox="0 0 1300 240" preserveAspectRatio="xMinYMid slice" aria-hidden="true"></svg><p class="pl-metka"><b></b><span></span><i class="pl-pieczec" aria-hidden="true"></i></p></div></div><div class="pl-koronka" aria-hidden="true"></div></div>
      <p class="pl-stan"><b class="pl-proc"></b> <span class="pl-opis" role="status"></span></p>
      <div class="pl-ster">
        <div class="bilety pl-co" role="radiogroup" aria-label="Co wysyła Kacper">${LISTA.map((f, i) => `<label><input type="radio" name="pl-plik" value="${i}"${i === 1 ? ' checked' : ''}><span>${f.nazwa}<small>${rozmiar(f.ile)}</small></span></label>`).join('')}</div>
        <div class="pl-pred"><label for="pl-suwak">Kacper wysyła <output for="pl-suwak"></output></label><input type="range" id="pl-suwak" min="0" max="${TEMPO.length - 1}" step="1" value="3"></div>
        <div class="pl-akcja"><button type="button" class="glowny pl-start">Niech leci</button><button type="button" class="bilet pl-siec" hidden>Wyłącz internet</button></div>
      </div>`;
    const q = (s) => el.querySelector(s), kartka = q('.pl-kartka'), tor = q('.pl-tor'), proc = q('.pl-proc'), opis = q('.pl-opis'), siec = q('.pl-siec'), start = q('.pl-start'), suw = q('#pl-suwak'), piecz = q('.pl-pieczec'), koronka = q('.pl-koronka'), wielki = q('.pl-czas'), opaska = Guziki.pasek(q('.pl-co')); Guziki.koronka(start);
    let f = LISTA[1], v = 100, d = 0, stan = 'gotowe', raf = 0, ost = 0, T = 6, kon = 0, wym = null, X = 0, uwaga = '', wstep = '', czasDo = 0; // d: ile doszło, od 0 do 1; wym: kartka chowa się pod koronkę
    const ustaw = (t) => { if (opis.textContent !== t) opis.textContent = t; }, napis = (t) => { start.firstChild.textContent = t; };
    function poloz() { // zza koronki wystaje róg, a potem tyle, ile doszło; na końcu kartka odrywa się i kładzie na stole
      const L = tor.clientWidth, S = kartka.offsetWidth, rog = koronka.offsetWidth + 30, k2 = osiad(clamp(kon)), D = S + (L - S) * .45;
      X = wym ? (wym.faza ? L + 12 - (rog + 12) * osiad(wym.t) : wym.z + (L + 12 - wym.z) * plynnie(wym.t)) : (L - rog - (D - rog) * d) * (1 - k2); kartka.style.transform = `translate(${X.toFixed(1)}px, 0) rotate(${(-.55 * k2).toFixed(3)}deg)`;
      const pk = clamp((kon - .55) / .3); piecz.style.opacity = pk; piecz.style.transform = `rotate(-9deg) scale(${(1.12 - .12 * osiad(pk)).toFixed(3)})`; wielki.style.opacity = clamp((X - czasDo - 6) / clamp(L - rog - czasDo - 6, 10, 70)).toFixed(3); // czas gaśnie, zanim kartka zacznie ucinać cyfry
      proc.textContent = stan === 'gotowe' || wym ? '' : `${Math.floor(d * 100 + 1e-6)}%`;
    }
    function dopasuj() { // długi czas maleje, żeby nie wejść pod róg kartki
      wielki.style.fontSize = ''; const miejsce = tor.clientWidth - koronka.offsetWidth - 46, w = getComputedStyle(wielki), cale = w.display === 'grid' ? Math.max(...[...wielki.children].map((e) => e.scrollWidth)) : wielki.offsetWidth;
      if (cale > miejsce) wielki.style.fontSize = `${(parseFloat(w.fontSize) * miejsce / cale).toFixed(1)}px`; czasDo = Math.min(cale, miejsce); poloz();
    }
    function licz() {
      const s = sekundy(f, v), r = s / (T = clamp(s, 2.4, 7)); wielki.querySelector('b').textContent = krotko(s).replace(/ /g, '\u00a0'); dopasuj(); wielki.setAttribute('aria-label', 'Około ' + czas(s)); q('.pl-pred output').textContent = v === 1000 ? '1 Gb/s' : `${v} Mb/s`; suw.setAttribute('aria-valuetext', `${v} megabitów na sekundę`);
      const u = suw.value / suw.max; suw.style.setProperty('--ile', `calc(23px + ${u.toFixed(4)} * (100% - 46px))`); suw.style.setProperty('--obrot', `${Math.round(u * 540)}deg`);
      const nowa = r < .85 ? 'Pokaz jest wolniejszy niż naprawdę, żeby było co zobaczyć.' : r < 1.3 ? 'Pokaz w prawdziwym tempie.' : `Pokaz przyspieszony ${odm(r < 20 ? Math.round(r) : Math.round(r / 10) * 10, 'raz', 'razy', 'razy')}.`, inna = nowa !== uwaga; uwaga = nowa; if (stan === 'gotowe') ustaw(uwaga); else if (stan === 'leci' && inna) ustaw(`${wstep} ${uwaga}`);
    }
    function przyciski() { start.hidden = stan === 'leci' || stan === 'stoi'; napis(stan === 'jest' ? 'Jeszcze raz' : 'Niech leci'); siec.hidden = !start.hidden; siec.textContent = stan === 'stoi' ? 'Włącz internet' : 'Wyłącz internet'; el.dataset.stan = stan; }
    function koniec() { const mial = document.activeElement === siec; stan = 'jest'; przyciski(); ustaw('Plik doszedł cały i sprawdzony.'); if (mial) start.focus({ preventScroll: true }); }
    function krok(t) {
      raf = 0; const dt = ost ? Math.min(.05, (t - ost) / 1000) : 0; ost = t; let dalej = false;
      if (wym) { wym.t += dt / wym.ile; dalej = true; if (wym.t >= 1) { if (wym.faza || wym.sama) { const po = wym.po; wym = null; po?.(); } else { wym.po?.(); wym = { t: 0, faza: 1, ile: .19 }; } } }
      else if (stan === 'leci') { d = Math.min(1, d + dt / T); dalej = true; if (d >= 1) { kon = .001; koniec(); } }
      if (kon && kon < 1 && !wym) { kon = Math.min(1, kon + dt * 2.1); dalej = true; }
      poloz(); if (dalej) raf = requestAnimationFrame(krok); else ost = 0;
    }
    const rusz = () => { if (!raf) { ost = 0; raf = requestAnimationFrame(krok); } }, chowaj = () => ({ t: 0, faza: 0, z: X, ile: X < tor.clientWidth / 2 ? .3 : .125 });
    function wyslij() {
      const mial = document.activeElement === start, znowu = stan === 'jest'; if (wym) { wym.po?.(); wym = null; }
      if (znowu && !spokojnie) wym = { ...chowaj(), po: () => { kon = d = 0; } }; else { d = 0; kon = 0; }
      if (spokojnie) { d = 1; kon = 1; koniec(); poloz(); return; }
      stan = 'leci'; przyciski(); if (mial) siec.focus({ preventScroll: true }); wstep = `${f.mnogie ? 'Lecą' : 'Leci'} ${zMalej(f)}.`; ustaw(`${wstep} ${uwaga}`); rusz();
    }
    function przelacz() { if (stan === 'leci') { stan = 'stoi'; ustaw(`Internet padł. Doszło ${rozmiar(f.ile * d)} i to już u Ciebie zostaje.`); } else if (stan === 'stoi') { stan = 'leci'; wstep = `Leci dalej od ${Math.floor(d * 100)}%, nie od zera.`; ustaw(wstep); } przyciski(); rusz(); }
    const rysunek = () => { q('.pl-rys').innerHTML = f.rys(); q('.pl-metka b').textContent = f.nazwa; q('.pl-metka span').textContent = rozmiar(f.ile); kon = d = 0; };
    function wybierz(i, odRazu) { // róg starej kartki chowa się pod koronkę, wychodzi róg następnej
      const nowy = f !== LISTA[i]; f = LISTA[i]; opaska(i); stan = 'gotowe'; przyciski(); licz(); if (odRazu || spokojnie || !X) { wym = null; rysunek(); poloz(); return; }
      if (nowy && wielki.style.opacity > .5) wielki.animate({ opacity: [.25, 1] }, { duration: 180, easing: 'ease-out' }); wym = { ...chowaj(), po: rysunek }; rusz();
    }
    el.addEventListener('change', (e) => { if (e.target.name === 'pl-plik') wybierz(+e.target.value); }); suw.addEventListener('input', () => { v = TEMPO[+suw.value]; licz(); }); start.addEventListener('click', wyslij); siec.addEventListener('click', przelacz); new ResizeObserver(dopasuj).observe(tor); document.fonts?.ready.then(dopasuj); wybierz(1, true);
    return { start: wyslij, przerwij: () => wybierz(LISTA.indexOf(f)), klatka(u, konc = 0, plik) { cancelAnimationFrame(raf); raf = 0; if (plik != null) wybierz(plik, true); wym = null; stan = konc ? 'jest' : 'leci'; d = u; kon = konc; poloz(); } };
  }
  return { zaloz, czas };
})();
