// Ikona: koperta wychodząca z papierowego przejścia. Jeden rysunek we wszystkich rozmiarach, tylko zmniejszony.
'use strict';
const Ikona = (() => {
  const f = (n) => n.toFixed(1);
  // obrys z płatkami dookoła okręgu (cx, cy)
  function platki(cx, cy, R, n, wci, ostre) {
    let d = ''; const N = n * 12;
    for (let i = 0; i <= N; i++) { const a = i / N * Math.PI * 2, x = Math.abs((((a / (Math.PI * 2) * n) % 1) + 1) % 1 - .5) * 2; const r = R - wci * (ostre ? x : 1 - Math.sqrt(Math.max(0, 1 - x * x))); d += (i ? 'L' : 'M') + f(cx + Math.cos(a) * r) + ' ' + f(cy + Math.sin(a) * r); }
    return d + 'Z';
  }
  const kolo = (cx, cy, r) => `M${f(cx - r)} ${cy}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0Z`;
  function kwiat(cx, cy, r) { let s = ''; for (let i = 0; i < 6; i++) { const a = i / 6 * Math.PI * 2 + .26; s += `<circle cx="${f(cx + Math.cos(a) * r * .62)}" cy="${f(cy + Math.sin(a) * r * .62)}" r="${f(r * .43)}"/>`; } return `<g fill="#C23B2B">${s}</g><circle cx="${cx}" cy="${cy}" r="${f(r * .46)}" fill="#E0A030"/>`; }

  function rysunek(id) {
    const cx = 250, cy = 128;
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" role="img" aria-label="Przesmyk"><defs>
<linearGradient id="t${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3B70C2"/><stop offset="1" stop-color="#23498A"/></linearGradient>
<radialGradient id="s${id}" cx="${cx}" cy="${cy}" r="60" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#FFEDC2"/><stop offset="1" stop-color="#E3A33A"/></radialGradient>
<linearGradient id="r${id}" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#FFFBF1"/><stop offset="1" stop-color="#EFE3CC"/></linearGradient>
<clipPath id="k${id}"><rect width="256" height="256" rx="56"/></clipPath>
<filter id="c${id}" x="-20%" y="-20%" width="140%" height="150%"><feDropShadow dx="2" dy="6" stdDeviation="6" flood-color="#0E1F3D" flood-opacity=".42"/></filter></defs>
<g clip-path="url(#k${id})"><rect width="256" height="256" fill="url(#t${id})"/>
<circle cx="${cx}" cy="${cy}" r="92" fill="#A93325"/><circle cx="${cx}" cy="${cy}" r="92" fill="none" stroke="#5E1A12" stroke-opacity=".5" stroke-width="10"/><path d="${platki(cx, cy, 68, 16, 7, false)}" fill="url(#s${id})"/>
<g filter="url(#c${id})"><g transform="rotate(-5 98 134)"><rect x="21" y="82" width="170" height="106" rx="7" fill="#F6EFE1"/><path d="M24 184 92 128M188 184 120 128" stroke="#CDBD9F" stroke-width="4" stroke-linecap="round"/><path d="M22 88Q25 82 31 82H181Q187 82 190 88L114 146Q106 152 98 146Z" fill="#FFFBF1" stroke="#CDBD9F" stroke-width="4" stroke-linejoin="round"/>${kwiat(106, 143, 21)}</g></g>
<g filter="url(#c${id})"><path fill="url(#r${id})" fill-rule="evenodd" d="${platki(cx, cy, 118, 18, 8)}${kolo(cx, cy, 90)}"/></g></g></svg>`;
  }
  let nr = 0;
  const svg = () => rysunek(++nr);
  const obraz = (px) => new Promise((ok) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => ok(null); i.width = i.height = px * 4; i.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg().replace('<svg ', `<svg width="${px * 4}" height="${px * 4}" `)); });
  function wstaw(el, px) { el.innerHTML = svg(); const s = el.firstElementChild; s.setAttribute('width', px); s.setAttribute('height', px); s.style.display = 'block'; if (el.getAttribute('aria-hidden')) s.removeAttribute('role'); return s; }
  return { svg, obraz, wstaw };
})();
