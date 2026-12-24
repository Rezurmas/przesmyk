// Udawane pulpity: u Ciebie rozmowa z Claude'em, u Kacpra ciemny edytor kodu. Rysowane na płótnie, żeby dało się je odginać.
'use strict';
const Pulpity = (() => {
  const UI = '"Segoe UI Variable Text","Segoe UI",system-ui,sans-serif', MONO = '"Cascadia Code",Consolas,monospace';
  const rr = (c, x, y, w, h, r) => { c.beginPath(); c.roundRect(x, y, w, h, r); };
  function tekst(c, s, x, y, f, k, al = 'left') { c.font = f; c.fillStyle = k; c.textAlign = al; c.fillText(s, x, y); }

  function pasek(c, w, h, ciemny, ikona) {
    const y = h - 44; c.fillStyle = ciemny ? '#17181C' : '#EEF1F5'; c.fillRect(0, y, w, 44); c.fillStyle = ciemny ? '#2A2C33' : '#DDE2E9'; c.fillRect(0, y, w, 1);
    const k = ciemny ? '#E7E8EC' : '#1F2328';
    tekst(c, '14:32', w - 14, y + 19, '12px ' + UI, k, 'right'); tekst(c, '23.12.2026', w - 14, y + 35, '12px ' + UI, k, 'right');
    c.strokeStyle = k; c.lineWidth = 1.5; c.lineCap = 'round'; const gx = w - 122;
    for (let i = 0; i < 3; i++) { c.beginPath(); c.arc(gx, y + 29, 3 + i * 4, -Math.PI * .75, -Math.PI * .25); c.stroke(); }
    rr(c, gx + 16, y + 17, 17, 10, 2.5); c.stroke(); c.fillStyle = k; c.fillRect(gx + 18.5, y + 19.5, 9, 5);
    if (ikona) c.drawImage(ikona, w - 172, y + 12, 20, 20);
    return { x: w - 172, y: y + 12, w: 20, h: 20 };
  }

  // Twoja rozmowa z Claude'em. Kolumna ma szerokość listu, więc list leży w niej jak zwykła wiadomość.
  // etap: 0 samo polecenie, 1 Claude pisze do kolegi, 2 list poleciał i zostało po nim puste miejsce, 3 odpowiedź leży na tym miejscu
  const DALEJ = 'Robię tak samo: sesja na 30 dni, a koszyk w bazie. Zmieniam auth.ts i koszyk.ts.'.split(' ');
  function rozmowa(c, w, h, { cy, etap = 0, slow = 0, ikona } = {}) {
    const x0 = w - 440, xb = x0 - 154, sz = 352, g = cy - 104, d = cy + 104, dy = Math.max(38, g - 86), T = '15px ' + UI, K = '#1F252C';
    c.fillStyle = '#FAFBFC'; c.fillRect(0, 0, w, h); c.fillStyle = '#E9EDF2'; c.fillRect(0, 34, x0 - 32, h); c.fillStyle = '#DEE3EA'; c.fillRect(0, 0, w, 34);
    tekst(c, 'Claude Code', xb, 22, '12.5px ' + UI, '#4A5460'); tekst(c, 'Sklep', x0, 22, '600 13px ' + UI, K);
    c.strokeStyle = '#3A424C'; c.lineWidth = 1.1; c.beginPath(); c.moveTo(w - 115, 18); c.lineTo(w - 105, 18); c.rect(w - 70, 13, 9, 9); c.moveTo(w - 27, 13); c.lineTo(w - 17, 23); c.moveTo(w - 17, 13); c.lineTo(w - 27, 23); c.stroke();
    c.fillStyle = '#FFFFFF'; rr(c, xb - 10, 74, 124, 30, 6); c.fill(); tekst(c, 'Rozmowy', xb, 61, '12.5px ' + UI, '#66707C'); ['Sklep', 'Strona', 'Faktury', 'Newsletter'].forEach((t, i) => tekst(c, t, xb, 94 + i * 32, (i ? '' : '600 ') + T, i ? '#4A5460' : K));
    c.fillStyle = '#E4E9F0'; rr(c, x0, dy, sz, 48, 9); c.fill(); tekst(c, 'Po godzinie klientom znika koszyk. Zapytaj', x0 + 13, dy + 20, T, K); tekst(c, "Claude'a Kacpra, jak to ma, i popraw u nas.", x0 + 13, dy + 38, T, K);
    if (etap) tekst(c, "Piszę do Claude'a Kacpra.", x0, g - 13, T, K);
    if (etap === 2) { c.save(); c.setLineDash([8, 7]); c.lineWidth = 1.5; c.strokeStyle = '#9DAFC7'; rr(c, x0 + 3, g + 3, sz - 6, 202, 8); c.stroke(); c.restore(); tekst(c, 'Tu wróci odpowiedź', x0 + sz / 2, cy + 5, T, '#66707C', 'center'); }
    let x = x0, y = d + 25; c.font = T; for (const s of DALEJ.slice(0, slow)) { const r = c.measureText(s + ' ').width; if (x + r > x0 + sz + 8) { x = x0; y += 21; } tekst(c, s, x, y, T, K); x += r; }
    c.fillStyle = '#FFFFFF'; rr(c, x0, h - 90, sz, 34, 9); c.fill(); c.lineWidth = 1; c.strokeStyle = '#CBD3DC'; c.stroke(); tekst(c, "Napisz do Claude'a", x0 + 13, h - 68.5, T, '#7A8490');
    return pasek(c, w, h, false, ikona);
  }

  const KOD = [
    ['k', 'import '], ['t', '{ createHash } '], ['k', 'from '], ['s', "'node:crypto'"], ['n'], ['n'],
    ['c', '// ciasteczko sesji, 30 dni, odnawiane przy wejściu'], ['n'],
    ['k', 'const '], ['t', 'DNI = '], ['l', '30'], ['n'], ['n'],
    ['k', 'export async function '], ['f', 'zaloguj'], ['t', '(req, res) {'], ['n'],
    ['t', '  '], ['k', 'const '], ['t', 'konto = '], ['k', 'await '], ['f', 'znajdz'], ['t', '(req.body.email)'], ['n'],
    ['t', '  '], ['k', 'if '], ['t', '(!konto) '], ['k', 'return '], ['f', 'odmow'], ['t', '(res)'], ['n'],
    ['t', '  '], ['k', 'const '], ['t', 'token = '], ['f', 'losowy'], ['t', '('], ['l', '32'], ['t', ')'], ['n'],
    ['t', '  '], ['k', 'await '], ['f', 'zapisz'], ['t', '(konto.id, '], ['f', 'skrot'], ['t', '(token))'], ['n'],
    ['t', '  res.'], ['f', 'cookie'], ['t', '('], ['s', "'sesja'"], ['t', ', token, opcje(DNI))'], ['n'], ['t', '}'], ['n'], ['n'],
    ['k', 'export function '], ['f', 'odnow'], ['t', '(req, res, next) {'], ['n'], ['t', '  '], ['k', 'if '], ['t', '(req.sesja?.wiek > '], ['l', '1'], ['t', ') przedluz(res)'], ['n'], ['t', '  next()'], ['n'], ['t', '}']];
  function ciemny(c, w, h, stan = {}) {
    c.fillStyle = '#1E2026'; c.fillRect(0, 0, w, h); c.fillStyle = '#17181C'; c.fillRect(0, 0, w, 34);
    tekst(c, 'Plik    Edycja    Widok    Terminal', 58, 22, '12.5px ' + UI, '#A9AEBA'); tekst(c, 'sklep-z-herbata', 330, 22, '12.5px ' + UI, '#7E8492');
    c.fillStyle = '#191B20'; c.fillRect(0, 34, 48, h - 78); c.fillStyle = '#212329'; c.fillRect(48, 34, 196, h - 78);
    c.strokeStyle = '#8A90A0'; c.lineWidth = 1.7; c.lineJoin = 'round';
    c.strokeStyle = '#E3E6EE'; rr(c, 16, 52, 12, 16, 2); c.stroke(); rr(c, 20, 56, 12, 16, 2); c.stroke(); c.strokeStyle = '#8A90A0';
    c.beginPath(); c.arc(22, 108, 7, 0, 7); c.moveTo(27, 113); c.lineTo(33, 119); c.stroke();
    c.beginPath(); c.arc(18, 152, 3, 0, 7); c.moveTo(18, 155); c.lineTo(18, 166); c.moveTo(33, 156); c.arc(30, 156, 3, 0, 7); c.moveTo(30, 159); c.quadraticCurveTo(30, 164, 18, 165); c.stroke();
    c.beginPath(); c.moveTo(17, 196); c.lineTo(31, 204); c.lineTo(17, 212); c.closePath(); c.stroke();
    for (const [x, y] of [[16, 240], [26, 240], [16, 250], [26, 250]]) { rr(c, x, y, 7, 7, 1.5); c.stroke(); }
    const pl = [[0, 'sklep-z-herbata', 1], [1, 'public', 1], [1, 'src', 1], [2, 'auth.ts', 0, 1], [2, 'cennik.ts', 0], [2, 'koszyk.ts', 0], [2, 'magazyn.ts', 0], [2, 'panel.tsx', 0], [1, 'testy', 1], [2, 'auth.test.ts', 0], [2, 'koszyk.test.ts', 0], [1, 'README.md', 0], [1, 'package.json', 0]];
    pl.forEach(([g, t, kat, akt], i) => { const y = 62 + i * 25; if (akt) { c.fillStyle = '#31343E'; c.fillRect(48, y - 17, 196, 25); } tekst(c, (kat ? '▾ ' : '   ') + t, 60 + g * 13, y, '13px ' + UI, akt ? '#FFFFFF' : kat ? '#C6CAD5' : '#A5ABB9'); });
    c.fillStyle = '#17181C'; c.fillRect(244, 34, w - 244, 34); c.fillStyle = '#1E2026'; c.fillRect(244, 34, 118, 34); tekst(c, 'auth.ts', 262, 56, '13px ' + UI, '#F2F3F7'); tekst(c, 'cennik.ts', 380, 56, '13px ' + UI, '#7E8492');
    const kk = { k: '#C792EA', t: '#D5D9E3', s: '#A5D6A0', c: '#6F7788', l: '#F2A97E', f: '#82B4F5' }; let x = 300, y = 94, ln = 1; c.font = '13px ' + MONO; const nr = () => tekst(c, String(ln), 284, y, '12.5px ' + MONO, '#4F5564', 'right'); nr();
    for (const [t, s] of KOD) { if (t === 'n') { x = 300; y += 21; ln++; nr(); c.font = '13px ' + MONO; continue; } c.font = '13px ' + MONO; c.textAlign = 'left'; c.fillStyle = kk[t]; c.fillText(s, x, y); x += c.measureText(s).width; }
    const ty = h - 44 - 138; c.fillStyle = '#191B20'; c.fillRect(244, ty, w - 244, 138); c.fillStyle = '#2B2E36'; c.fillRect(244, ty, w - 244, 1); tekst(c, 'Terminal', 262, ty + 21, '12.5px ' + UI, '#F2F3F7');
    (stan.linie || ['> npm run dev', '  gotowe w 412 ms']).slice(-4).forEach((s, i) => tekst(c, s, 262, ty + 48 + i * 21, '13px ' + MONO, s.startsWith('>') ? '#F2F3F7' : '#9AA1B0'));
    return pasek(c, w, h, true, stan.ikona);
  }

  // Kartka wysuwającego się pliku, 248x116
  function plik(nazwa, opis, gest) {
    const c = document.createElement('canvas'); c.width = 248 * gest; c.height = 116 * gest; const x = c.getContext('2d'); x.scale(gest, gest);
    const g = x.createLinearGradient(0, 0, 0, 116); g.addColorStop(0, '#FFFDF7'); g.addColorStop(1, '#F6F0E3'); x.fillStyle = g;
    x.beginPath(); x.moveTo(7, .5); x.lineTo(226, .5); x.lineTo(247.5, 22); x.lineTo(247.5, 109); x.quadraticCurveTo(247.5, 115.5, 241, 115.5); x.lineTo(7, 115.5); x.quadraticCurveTo(.5, 115.5, .5, 109); x.lineTo(.5, 7); x.quadraticCurveTo(.5, .5, 7, .5); x.fill(); x.strokeStyle = 'rgba(185,169,144,.8)'; x.stroke();
    x.fillStyle = '#E4D9C4'; x.beginPath(); x.moveTo(226, .5); x.lineTo(226, 18); x.quadraticCurveTo(226, 22, 230, 22); x.lineTo(247.5, 22); x.fill();
    x.fillStyle = '#2C5AA0'; x.beginPath(); x.roundRect(18, 20, 44, 34, 5); x.fill(); x.fillStyle = '#FFFCF5'; x.beginPath(); x.moveTo(35, 29); x.lineTo(48, 37); x.lineTo(35, 45); x.fill();
    tekst(x, nazwa, 18, 78, '600 14px ' + UI, '#302D29'); tekst(x, opis, 18, 98, '12.5px ' + UI, '#6D665E'); return c;
  }
  return { rozmowa, ciemny, plik, slowDalej: DALEJ.length };
})();
