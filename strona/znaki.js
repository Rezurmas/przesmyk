// Kody komputerów i wycinanki. Próbne listy słów: w aplikacji będzie ich znacznie więcej.
'use strict';
const Znaki = (() => {
  // przymiotnik: rodzaj męski, żeński, nijaki
  const PRZYM = 'miedziany miedziana miedziane|nocny nocna nocne|srebrny srebrna srebrne|śpiący śpiąca śpiące|polarny polarna polarne|bursztynowy bursztynowa bursztynowe|cichy cicha ciche|zuchwały zuchwała zuchwałe|leśny leśna leśne|mglisty mglista mgliste|wędrowny wędrowna wędrowne|morski morska morskie|deszczowy deszczowa deszczowe|kudłaty kudłata kudłate|grafitowy grafitowa grafitowe|jesienny jesienna jesienne|bystry bystra bystre|piaskowy piaskowa piaskowe|szmaragdowy szmaragdowa szmaragdowe|gwiezdny gwiezdna gwiezdne|zimowy zimowa zimowe|aksamitny aksamitna aksamitne|wesoły wesoła wesołe|górski górska górskie|błękitny błękitna błękitne|karmelowy karmelowa karmelowe|uważny uważna uważne|księżycowy księżycowa księżycowe|poranny poranna poranne|korzenny korzenna korzenne|figlarny figlarna figlarne|kryształowy kryształowa kryształowe'.split('|').map((x) => x.split(' '));
  const ZWIERZ = { m: 'borsuk ryś lis gawron bóbr żubr jeż puchacz żuraw łoś wilk kruk świerszcz szop zimorodek dzik jeleń chomik trzmiel susły'.replace(' susły', ' suseł').split(' '), z: 'wydra sowa kuna czapla sarna foka pszczoła ważka łasica jaskółka kukułka żaba gęś wiewiórka jaszczurka ćma mewa traszka nornica pliszka'.split(' '), n: 'źrebię kocię koźlę jagnię cielę pisklę'.split(' ') };
  const DUZA = (s) => s[0].toUpperCase() + s.slice(1);
  const bezOgonkow = (s) => s.toLowerCase().replace(/ł/g, 'l').normalize('NFD').replace(/[\u0300-\u036f]/g, '');

  function los(seed) { // powtarzalny generator z napisu
    let h = 2166136261; for (const c of String(seed)) { h ^= c.codePointAt(0); h = Math.imul(h, 16777619); }
    let a = h >>> 0; const f = () => { a = (a + 0x6D2B79F5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
    for (let i = 0; i < 5; i++) f(); return f;
  }
  const z = (r, t) => t[Math.floor(r() * t.length)];
  function kod(seed) {
    const r = los('kod' + seed), g = z(r, ['m', 'm', 'z', 'z', 'n']);
    return `${DUZA(z(r, PRZYM)[{ m: 0, z: 1, n: 2 }[g]])} ${DUZA(z(r, ZWIERZ[g]))} ${String(Math.floor(r() * 10000)).padStart(4, '0')}`;
  }
  const SLOWA = 'most latarnia śliwka zegar płaszcz jabłko schody parasol wiosło lustro kominek guzik mapa dzwon piernik balkon kotwica ołówek wiatrak konewka młyn sznurek filiżanka huśtawka'.split(' ');
  const slowa = (seed) => { const r = los('sl' + seed), o = []; while (o.length < 3) { const s = z(r, SLOWA); if (!o.includes(s)) o.push(s); } return o; };

  // Podpowiedzi do pola "Połącz z": najpierw przymiotnik, potem zwierzę w dobrym rodzaju
  function podpowiedz(t) {
    const cz = t.trimStart().split(/\s+/), a = bezOgonkow(cz[0] || ''); if (!a) return [];
    if (cz.length === 1) { const o = []; for (const p of PRZYM) for (const f of p) if (bezOgonkow(f).startsWith(a)) { o.push(DUZA(f) + ' '); } return o.slice(0, 6); }
    let g = -1, forma = ''; for (const p of PRZYM) p.forEach((f, i) => { if (bezOgonkow(f) === a) { g = i; forma = f; } }); if (g < 0) return [];
    const b = bezOgonkow(cz[1] || ''), lista = ZWIERZ['mzn'[g]];
    if (cz.length === 2) return lista.filter((n) => bezOgonkow(n).startsWith(b)).slice(0, 6).map((n) => `${DUZA(forma)} ${DUZA(n)} `);
    return [];
  }
  function pelny(t) { const m = t.trim().match(/^(\S+)\s+(\S+)\s+(\d{4})$/); if (!m) return null; const p = podpowiedz(m[1] + ' ' + m[2]).find((x) => bezOgonkow(x.trim()) === bezOgonkow(m[1] + ' ' + m[2])); return p ? p.trim() + ' ' + m[3] : null; }

  // ---------- wycinanka ----------
  const B = { czerwien: '#C23B2B', malina: '#D4577A', lisc: '#3E7B4C', kobalt: '#2C5AA0', ochra: '#E0A030', sliwka: '#6C3D74', turkus: '#22857F', czern: '#2E2622', krem: '#FBF3E2', glina: '#D97757' };
  const PALETY = [['czerwien', 'ochra', 'czern'], ['kobalt', 'malina', 'krem'], ['lisc', 'czerwien', 'ochra'], ['sliwka', 'ochra', 'krem'], ['turkus', 'czerwien', 'krem'], ['ochra', 'kobalt', 'czerwien'], ['malina', 'lisc', 'krem'], ['czern', 'czerwien', 'ochra'], ['glina', 'turkus', 'krem'], ['kobalt', 'ochra', 'czerwien'], ['lisc', 'krem', 'malina'], ['czerwien', 'turkus', 'krem']];
  function cechy(seed) {
    const r = los('znak' + seed), k = losuj(r);
    if (k.n === 4 && k.konc === 'plaski') k.konc = 'okragly'; // cztery płaskie ramiona wyglądałyby jak krzyż wojskowy
    return k;
  }
  function losuj(r) {
    return { n: z(r, [4, 5, 6, 8]), konc: z(r, ['okragly', 'ostry', 'plaski', 'rozciety']), uklad: z(r, ['kwiat', 'gwiazda', 'rozeta', 'krzyz']), srodek: z(r, ['kolo', 'romb', 'kwadrat', 'otwor']), duzy: z(r, [.24, .29, .34]), pal: z(r, PALETY).map((k) => B[k]), obrot: z(r, [0, .5]), konc2: z(r, ['okragly', 'ostry', 'rozciety']), wyciecie: z(r, ['lza', 'romb', 'kropki', 'jodelka']) };
  }
  function platek(c, w, dl, konc, r0) { // jedno ramię skierowane w górę
    c.moveTo(-w * .42, -r0 * .4);
    if (konc === 'okragly') { c.bezierCurveTo(-w * 1.25, -dl * .5, -w * 1.15, -dl, 0, -dl); c.bezierCurveTo(w * 1.15, -dl, w * 1.25, -dl * .5, w * .42, -r0 * .4); }
    else if (konc === 'ostry') { c.bezierCurveTo(-w * 1.5, -dl * .52, -w * .55, -dl * .78, 0, -dl * 1.04); c.bezierCurveTo(w * .55, -dl * .78, w * 1.5, -dl * .52, w * .42, -r0 * .4); }
    else if (konc === 'plaski') { c.bezierCurveTo(-w * .7, -dl * .45, -w * .95, -dl * .7, -w * 1.02, -dl * .95); c.quadraticCurveTo(0, -dl * 1.06, w * 1.02, -dl * .95); c.bezierCurveTo(w * .95, -dl * .7, w * .7, -dl * .45, w * .42, -r0 * .4); }
    else { c.bezierCurveTo(-w * 1.0, -dl * .45, -w * 1.5, -dl * .8, -w * .78, -dl * 1.03); c.quadraticCurveTo(-w * .18, -dl * .98, 0, -dl * .74); c.quadraticCurveTo(w * .18, -dl * .98, w * .78, -dl * 1.03); c.bezierCurveTo(w * 1.5, -dl * .8, w * 1.0, -dl * .45, w * .42, -r0 * .4); }
    c.closePath();
  }
  function warstwa(c, R, n, w, konc, r0, obr, kolor, cien) {
    c.save(); if (cien) { c.shadowColor = 'rgba(50,30,15,.38)'; c.shadowBlur = R * .05; c.shadowOffsetX = R * .012; c.shadowOffsetY = R * .035; }
    c.fillStyle = kolor; c.beginPath();
    for (let i = 0; i < n; i++) { c.save(); c.rotate((i + obr) / n * Math.PI * 2); platek(c, w * R, R, konc, r0 * R); c.restore(); }
    c.moveTo(r0 * R, 0); c.arc(0, 0, r0 * R, 0, 7); c.fill('nonzero'); c.restore();
  }
  function rysuj(c, seed, R, px) { // px: rozmiar, w jakim znak będzie oglądany; mały znak ma mniej szczegółów
    const k = cechy(seed), lod = px <= 24 ? 1 : px <= 44 ? 2 : 3, s = Math.PI / k.n;
    const szer = { kwiat: .98, gwiazda: .74, rozeta: 1.12, krzyz: .62 }[k.uklad] * Math.sin(s) * (k.n === 4 ? .74 : .92), r0 = { kwiat: .42, gwiazda: .34, rozeta: .62, krzyz: .30 }[k.uklad];
    c.save();
    // warstwa główna z wycięciami
    const T = document.createElement('canvas'); T.width = T.height = Math.ceil(R * 2.4); const t = T.getContext('2d'); t.translate(T.width / 2, T.height / 2);
    warstwa(t, R * .96, k.n, szer, k.konc, r0, 0, k.pal[0], false);
    if (lod > 1) { t.globalCompositeOperation = 'destination-out'; for (let i = 0; i < k.n; i++) { t.save(); t.rotate(i / k.n * Math.PI * 2); const y = -R * .72, a = R * szer * .36; t.beginPath();
      if (k.wyciecie === 'lza') { t.moveTo(0, y + a * 1.3); t.quadraticCurveTo(-a * 1.1, y - a * .2, 0, y - a * .9); t.quadraticCurveTo(a * 1.1, y - a * .2, 0, y + a * 1.3); }
      else if (k.wyciecie === 'romb') { t.moveTo(0, y - a); t.lineTo(a * .62, y); t.lineTo(0, y + a); t.lineTo(-a * .62, y); }
      else if (k.wyciecie === 'kropki') { t.arc(0, y - a * .35, a * .36, 0, 7); t.moveTo(a * .3, y + a * .7); t.arc(0, y + a * .7, a * .27, 0, 7); }
      else for (const q of [-.5, .25, 1]) { t.moveTo(0, y + a * q - a * .25); t.lineTo(a * .7, y + a * q - a * .62); t.lineTo(a * .7, y + a * q - a * .28); t.lineTo(0, y + a * q + a * .1); t.lineTo(-a * .7, y + a * q - a * .28); t.lineTo(-a * .7, y + a * q - a * .62); }
      t.fill(); t.restore(); } }
    if (lod > 1) { c.shadowColor = 'rgba(50,30,15,.35)'; c.shadowBlur = R * .05; c.shadowOffsetY = R * .03; }
    c.drawImage(T, -T.width / 2, -T.height / 2); c.shadowColor = 'transparent';
    if (lod > 1) warstwa(c, R * .60, k.n, szer * .92, k.konc2, .5, k.obrot, k.pal[1], lod > 2);
    const m = R * (lod === 1 ? k.duzy * 1.25 : k.duzy * .92);
    c.fillStyle = lod === 1 ? k.pal[1] : k.pal[2]; if (lod > 2) { c.shadowColor = 'rgba(50,30,15,.35)'; c.shadowBlur = R * .04; c.shadowOffsetY = R * .025; }
    c.beginPath();
    if (k.srodek === 'kolo' || k.srodek === 'otwor') c.arc(0, 0, m, 0, 7); else if (k.srodek === 'romb') { c.moveTo(0, -m * 1.3); c.lineTo(m * 1.3, 0); c.lineTo(0, m * 1.3); c.lineTo(-m * 1.3, 0); } else c.rect(-m * .95, -m * .95, m * 1.9, m * 1.9);
    c.fill(); c.shadowColor = 'transparent';
    if (k.srodek === 'otwor') { c.fillStyle = lod === 1 ? k.pal[0] : k.pal[1]; c.beginPath(); c.arc(0, 0, m * .5, 0, 7); c.fill(); }
    else if (lod > 2) { c.fillStyle = k.pal[0]; c.beginPath(); for (let i = 0; i < k.n; i++) { const a = i / k.n * Math.PI * 2; c.moveTo(Math.cos(a) * m * .62 + m * .13, Math.sin(a) * m * .62); c.arc(Math.cos(a) * m * .62, Math.sin(a) * m * .62, m * .13, 0, 7); } c.arc(0, 0, m * .2, 0, 7); c.fill(); }
    c.restore();
  }
  function plotno(seed, px, gest = 2) { const c = document.createElement('canvas'); c.width = c.height = Math.round(px * gest); const x = c.getContext('2d'); x.translate(c.width / 2, c.height / 2); rysuj(x, seed, c.width * .46, px); c.style.width = c.style.height = px + 'px'; c.setAttribute('role', 'img'); c.setAttribute('aria-label', 'Wycinanka: ' + seed); return c; }
  return { kod, slowa, podpowiedz, pelny, plotno, cechy, rysuj, bezOgonkow };
})();
