// Przyciski z papieru. Główny to czerwony papier na białej koronce, jak otwór na dużym rysunku.
// Wybór jednego z kilku to pasek biletów, po którym jeździ granatowa opaska.
'use strict';
const Guziki = (() => {
  const NS = 'http://www.w3.org/2000/svg', spokojnie = matchMedia('(prefers-reduced-motion: reduce)'), n2 = (x) => x.toFixed(2);

  // Punkt na obwodzie kształtu o okrągłych końcach i kierunek na zewnątrz
  function obwod(x0, y0, w, h) {
    const r = h / 2, a = w - h, q = Math.PI * r, L = 2 * a + 2 * q;
    return { L, w: (s) => { s = ((s % L) + L) % L;
      if (s < a) return [x0 + r + s, y0, -Math.PI / 2]; s -= a; if (s < q) { const k = -Math.PI / 2 + s / r; return [x0 + w - r + Math.cos(k) * r, y0 + r + Math.sin(k) * r, k]; } s -= q;
      if (s < a) return [x0 + w - r - s, y0 + h, Math.PI / 2]; const k = Math.PI / 2 + (s - a) / r; return [x0 + r + Math.cos(k) * r, y0 + r + Math.sin(k) * r, k]; } };
  }
  // Zęby równo rozłożone po obwodzie, w każdym wycięta łezka
  function zeby(w, h, poza, zab) {
    const o = obwod(-poza, -poza, w + 2 * poza, h + 2 * poza), n = Math.round(o.L / zab), z = o.L / n; let d = '', dz = '';
    for (let i = 0; i < n; i++) {
      const a = o.w(i * z), b = o.w((i + 1) * z), [mx, my, k] = o.w((i + .5) * z), R = Math.hypot(b[0] - a[0], b[1] - a[1]) / 2, c = Math.cos(k), s = Math.sin(k), l = zab * .29, q = zab * .19, X = mx + c * zab * .1, Y = my + s * zab * .1;
      d += (i ? '' : `M${n2(a[0])} ${n2(a[1])}`) + `A${n2(R * 1.03)} ${n2(R)} ${n2(Math.atan2(b[1] - a[1], b[0] - a[0]) * 57.2958)} 0 1 ${n2(b[0])} ${n2(b[1])}`;
      dz += `M${n2(X - c * l)} ${n2(Y - s * l)}Q${n2(X - s * q)} ${n2(Y + c * q)} ${n2(X + c * q)} ${n2(Y + s * q)}Q${n2(X + s * q)} ${n2(Y - c * q)} ${n2(X - c * l)} ${n2(Y - s * l)}z`;
    }
    return d + 'z' + dz;
  }
  function koronka(b) {
    const s = document.createElementNS(NS, 'svg'), p = document.createElementNS(NS, 'path'); s.setAttribute('class', 'kor'); s.setAttribute('aria-hidden', 'true'); p.setAttribute('fill-rule', 'evenodd'); s.append(p); b.append(s); let bylo = '';
    const rysuj = () => {
      const w = b.offsetWidth, h = b.offsetHeight; if (!w || bylo === w + 'x' + h) return; bylo = w + 'x' + h;
      const zab = h > 53 ? 22 : 19, poza = 5; s.setAttribute('width', w); s.setAttribute('height', h); p.setAttribute('d', zeby(w, h, poza, zab));
      const plus = 2 * (poza + zab / 2); b.style.setProperty('--sx', (1 + 9 / (w + plus)).toFixed(4)); b.style.setProperty('--sy', (1 + 9 / (h + plus)).toFixed(4)); // koronka rozchyla się wszędzie o tyle samo
    };
    rysuj(); new ResizeObserver(rysuj).observe(b); document.fonts?.ready.then(rysuj);
  }

  // Opaska niesie kopię wszystkich napisów w kolorze kremowym. Jedzie w jedną stronę, a napisy w niej w drugą, więc litery zmieniają kolor dokładnie na jej krawędzi
  function pasek(el) {
    const op = document.createElement('div'), pola = [...el.children]; op.className = 'opaska'; op.setAttribute('aria-hidden', 'true'); let teraz = -1;
    op.innerHTML = `<div><div>${pola.map((x) => `<span>${(x.querySelector('span') || x).innerHTML}</span>`).join('')}</div></div>`; el.append(op); const napisy = op.firstChild.firstChild;
    const poloz = (i) => { el.style.setProperty('--i', i); el.style.setProperty('--ix', i % 2); el.style.setProperty('--iy', i >> 1); }, odRazu = (i) => { op.style.transition = napisy.style.transition = 'none'; poloz(i); napisy.getBoundingClientRect(); op.style.transition = napisy.style.transition = ''; };
    return (i) => {
      if (i === teraz) return; const skad = teraz; teraz = i; [...napisy.children].forEach((s, n) => { s.style.visibility = n === i || n === skad ? '' : 'hidden'; }); /* mijane nazwy zakrywa czysty papier, więc nie wyglądają na wybrane */ if (skad < 0) { odRazu(i); el.classList.add('wybrane'); return; }
      if (getComputedStyle(el).getPropertyValue('--kol').trim() !== '2' || skad >> 1 === i >> 1 || spokojnie.matches) { poloz(i); return; }
      op.getAnimations().forEach((a) => a.cancel()); op.animate({ opacity: [1, 0] }, { duration: 80, fill: 'forwards' }).finished.then((a) => { odRazu(teraz); a.cancel(); op.animate({ opacity: [0, 1] }, 130); }).catch(() => {}); // między rzędami nie jedzie na ukos po nazwach
    };
  }
  document.querySelectorAll('.glowny').forEach(koronka);
  return { koronka, pasek };
})();
