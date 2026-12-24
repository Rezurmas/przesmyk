// Łączy wszystko: film otwierający, papierowy tunel, sceny, wycinankę, plik i kopertę na końcu.
'use strict';
(() => {
  const g = (i) => document.getElementById(i), $ = (s) => document.querySelectorAll(s), K = document.documentElement.classList, spokojnie = K.contains('spokojnie');
  const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x)), seg = (x, a, b) => clamp((x - a) / (b - a)), lagod = (x) => x * x * x * (x * (6 * x - 15) + 10), mix = (a, b, k) => a + (b - a) * k, sen = (ms) => new Promise((r) => setTimeout(r, ms));
  Ikona.wstaw(g('ikonaGora'), 46); Ikona.wstaw(g('ikonaDol'), 54); $('.ik20').forEach((e) => Ikona.wstaw(e, 20));

  // ---------- papierowy tunel ----------
  const droga = g('droga'), stol = g('stol'), obraz = g('obraz'), czolo = document.querySelector('.czolo'), szyld = document.querySelector('.szyld'), jak = g('jak');
  const T = spokojnie ? null : (() => { try { return Tunel.zaloz(g('tunel'), { male: innerWidth < 700 }); } catch (e) { console.warn(e); return null; } })();
  let p = 0, cel = 0, mx = 0, my = 0, cmx = 0, cmy = 0, raf = 0, ost = 0, ost12 = -1, widac = true, wiezie = 0, koperta = 1, dziala = !!T, jakosc = 1, suma = 0, ile = 0;
  // Bez akceleracji grafiki zostaje nieruchomy obrazek, a złota część stoi zwyczajnie pod spodem
  const bezTunelu = () => { if (spokojnie) return; dziala = false; K.remove('tunel-gotowy'); K.add('bezgl'); jak.style.pointerEvents = ''; for (const e of [czolo, szyld, jak]) { e.style.opacity = e.style.visibility = ''; } };
  if (!T) bezTunelu();
  const uklad = () => {
    if (!dziala) return; const s = stol.getBoundingClientRect(), o = obraz.getBoundingClientRect(), d = Math.min(devicePixelRatio || 1, innerWidth < 700 ? 2 : 1.75) * jakosc;
    T.uklad({ w: s.width, h: s.height, dpr: d, cx: o.left - s.left + o.width / 2, cy: o.top - s.top + o.height / 2, s: o.width / 29.5714 }); rusz(true);
  };
  const skad = () => clamp((scrollY - droga.offsetTop) / Math.max(1, droga.offsetHeight - stol.offsetHeight));
  function napisy() {
    if (!dziala) return;
    const a = 1 - seg(p, .005, .075), ukryj = a <= .01; for (const e of [czolo, szyld]) { e.style.opacity = K.contains('film') && !K.contains('siada') ? '' : p > 0 ? a : ''; e.style.visibility = ukryj ? 'hidden' : ''; }
    const b = seg(p, .955, 1); jak.style.opacity = b >= 1 ? '' : b; jak.classList.toggle('jest', b >= 1); jak.style.pointerEvents = b < .5 ? 'none' : '';
  }
  function klatka(t) {
    raf = 0; if (!dziala) return; const dt = ost ? Math.min(60, t - ost) : 16; ost = t; let zyje = false;
    if (wiezie || scrollY > droga.offsetTop + droga.offsetHeight - stol.offsetHeight + 2) p = cel; else if (Math.abs(cel - p) > .0003) { p += (cel - p) * (1 - Math.exp(-dt / 85)); zyje = true; } else p = cel;
    if (Math.abs(cmx - mx) + Math.abs(cmy - my) > .002) { const k = 1 - Math.exp(-dt / 140); mx += (cmx - mx) * k; my += (cmy - my) * k; zyje = true; }
    if (zyje || wiezie) { suma += dt; if (++ile >= 20) { if (suma / ile > 25 && jakosc > .55) { jakosc *= .74; uklad(); } suma = ile = 0; } } // słabsza karta: mniej punktów, ten sam ruch
    const takt = Math.floor(t / 83.4); if (zyje || wiezie || takt !== ost12 || rusz.pilne) { ost12 = takt; rusz.pilne = false; T.rysuj({ p, t, mx, my, koperta }); napisy(); }
    if (widac && !document.hidden) raf = requestAnimationFrame(klatka); else ost = 0;
  }
  function rusz(pilne) { if (!dziala || !T.gotowy) return; if (pilne) rusz.pilne = true; if (!raf && widac && !document.hidden) raf = requestAnimationFrame(klatka); }
  let gotowe = Promise.resolve();
  if (T) {
    gotowe = T.wczytaj().then(() => { uklad(); T.rysuj({ p, t: 0 }); K.add('tunel-gotowy'); rusz(true); }).catch((e) => { console.warn('Tunel', e); bezTunelu(); }); g('tunel').addEventListener('webglcontextlost', bezTunelu);
    new ResizeObserver(uklad).observe(stol); new IntersectionObserver((w) => { widac = w[0].isIntersecting; rusz(true); }).observe(stol);
    const przewin = () => { if (!wiezie) { cel = skad(); rusz(); } }; addEventListener('scroll', przewin, { passive: true }); p = cel = skad(); napisy();
    addEventListener('visibilitychange', () => rusz(true)); if (matchMedia('(hover: hover)').matches) stol.addEventListener('pointermove', (e) => { cmx = clamp(e.clientX / innerWidth * 2 - 1, -1, 1); cmy = clamp(e.clientY / innerHeight * 2 - 1, -1, 1); rusz(); });
  }

  // Naciśnięcie przycisku wysyła kopertę, a my lecimy za nią na drugą stronę
  async function jedz() {
    koniecFilmu(true); const meta = droga.offsetTop + droga.offsetHeight - stol.offsetHeight;
    if (!dziala || !T.gotowy) { jak.scrollIntoView({ behavior: spokojnie ? 'auto' : 'smooth' }); await sen(spokojnie ? 0 : 700); }
    else {
      const od = skad(), D = 2600 * (1 - od), t0 = performance.now(); let stop = false; const przerwij = () => { stop = true; }; const zd = ['wheel', 'touchstart', 'keydown', 'pointerdown']; zd.forEach((z) => addEventListener(z, przerwij, { passive: true, once: true })); wiezie = 1;
      await new Promise((ok) => { const f = (t) => { const x = clamp((t - t0) / D), k = x < .5 ? 2 * x * x * (1.5 - x) * 1 : 1 - 2 * (1 - x) * (1 - x) * (1.5 - (1 - x)); cel = od + (1 - od) * k; scrollTo({ top: droga.offsetTop + cel * (meta - droga.offsetTop), behavior: 'instant' }); rusz(true); if (x < 1 && !stop) requestAnimationFrame(f); else ok(); }; requestAnimationFrame(f); });
      wiezie = 0; zd.forEach((z) => removeEventListener(z, przerwij)); cel = skad(); rusz(true); if (stop) return;
    }
    jak.focus({ preventScroll: true }); scena('pytanie');
  }
  g('zobacz').addEventListener('click', jedz);
  jak.addEventListener('focusin', () => { if (dziala && !wiezie && skad() < 1) scrollTo({ top: droga.offsetTop + droga.offsetHeight - stol.offsetHeight, behavior: 'instant' }); }); // klawiszem Tab też się tu dochodzi
  document.querySelector('a[href="#jak"]').addEventListener('click', (e) => { e.preventDefault(); jedz(); });

  // ---------- film otwierający ----------
  const film = g('film'), wideo = film.querySelector('video'), brzegi = film.querySelector('i'); let gra = false, filmNr = 0;
  const podFilmem = [czolo, szyld, ...$('main, .stopka')], zaslon = (tak) => podFilmem.forEach((e) => { e.inert = tak; }); // dopóki gra film, klawisz Tab nie ucieka pod spód
  // Na telefonie widać tylko wąski pas filmu, więc obraz podąża za kopertą. Jej środek co osiem klatek, wygładzony.
  const SLAD = [.5, .5, .502, .503, .509, .535, .565, .568, .546, .507, .47, .45, .44, .454, .489, .49, .423, .326, .266, .249, .251, .252, .252]; let nrKlatki = 0;
  const srodekKoperty = (f) => { const i = Math.min(SLAD.length - 2, Math.floor(f / 8)), u = f / 8 - i, a = SLAD[Math.max(0, i - 1)], b = SLAD[i], c = SLAD[i + 1], d = SLAD[Math.min(SLAD.length - 1, i + 2)]; return b + .5 * u * (c - a + u * (2 * a - 5 * b + 4 * c - d + u * (3 * (b - c) + d - a))); };
  const sledz = (_, m) => { nrKlatki = m.mediaTime * 30; if (gra) wideo.requestVideoFrameCallback(sledz); };
  function polozFilm() { // najpierw wypełnia cały ekran, potem siada dokładnie tam, gdzie na stronie jest otwór
    const s = stol.getBoundingClientRect(), o = obraz.getBoundingClientRect(), t = wideo.currentTime, e = lagod(seg(t, 4.55, 5.62));
    const waski = seg(s.height / s.width, .9, 1.4), caly = Math.max(s.width / o.width, s.height / o.height) * mix(1.12, 1.02, waski), sk = mix(caly, 1, e), luz = (o.width * caly - s.width) / 2;
    if (!wideo.requestVideoFrameCallback) nrKlatki = t * 30;
    const bok = Math.max(-luz, Math.min(luz, (.5 - srodekKoperty(nrKlatki)) * o.width * caly * waski));
    const x = mix(s.width / 2 + bok, o.left - s.left + o.width / 2, e), y = mix(s.height / 2, o.top - s.top + o.height / 2, e); film.style.transform = `translate(${x - (o.left - s.left) - o.width * sk / 2}px, ${y - (o.top - s.top) - o.height * sk / 2}px) scale(${sk})`; brzegi.style.opacity = seg(e, .02, .3); film.style.backgroundColor = e > 0 ? 'var(--kobalt)' : ''; return t;
  }
  function koniecFilmu(szybko) {
    if (!K.contains('film')) return; const nr = filmNr; gra = false; zaslon(false); K.add('siada'); film.classList.add('znika'); g('odnowa').classList.remove('czeka'); try { sessionStorage.setItem('przesmyk-film', '1'); } catch {}
    setTimeout(() => { if (nr !== filmNr) return; K.remove('film', 'siada'); film.classList.remove('znika'); wideo.pause(); rusz(true); napisy(); }, szybko ? 320 : 340);
  }
  async function zagrajFilm() {
    const nr = ++filmNr; K.add('film'); K.remove('siada'); film.classList.remove('znika'); zaslon(true); try { wideo.currentTime = 0; } catch {} nrKlatki = 0; polozFilm(); gra = true; wideo.requestVideoFrameCallback?.(sledz);
    try { if (wideo.readyState < 3) await Promise.race([new Promise((ok, zle) => { wideo.addEventListener('canplay', ok, { once: true }); wideo.addEventListener('error', zle, { once: true }); [...wideo.querySelectorAll('source')].at(-1).addEventListener('error', zle, { once: true }); }), sen(4000).then(() => { throw new Error('film nie doszedł na czas'); })]); if (!gra || nr !== filmNr) return; await wideo.play(); } catch (e) { if (gra && nr === filmNr) { console.info(String(e)); koniecFilmu(true); } return; }
    const f = () => { if (!gra || nr !== filmNr) return; const t = polozFilm(); if (t > 5.22) K.add('siada'); if (wideo.ended || t >= 5.66) gotowe.then(() => nr === filmNr && koniecFilmu()); else requestAnimationFrame(f); }; requestAnimationFrame(f);
  }
  addEventListener('scroll', () => gra && scrollY > 8 && koniecFilmu(true), { passive: true });
  if (K.contains('film')) { g('odnowa').hidden = false; g('odnowa').classList.add('czeka'); zagrajFilm(); for (const z of ['wheel', 'touchmove']) addEventListener(z, () => gra && koniecFilmu(true), { passive: true }); addEventListener('keydown', (e) => gra && ['Escape', ' ', 'PageDown', 'ArrowDown', 'End'].includes(e.key) && koniecFilmu(true)); } else if (!spokojnie) g('odnowa').hidden = false;
  g('pomin').addEventListener('click', () => { koniecFilmu(true); g('zobacz').focus({ preventScroll: true }); }); g('odnowa').addEventListener('click', () => { scrollTo({ top: 0, behavior: 'instant' }); zagrajFilm(); });

  document.querySelector('.krocej').addEventListener('click', () => { g('ostrzezenie').open = true; });

  // ---------- dwa komputery ----------
  const wybory = [...$('[data-scena]')], opaska = Guziki.pasek(document.querySelector('.sceny'));
  function scena(n) { if (!Sceny.gotowe) return; wybory.forEach((b, i) => { b.setAttribute('aria-pressed', String(b.dataset.scena === n)); if (b.dataset.scena === n) opaska(i); }); Sceny.S[n](); } // zaznaczenie odpowiada od razu, zanim poprzednia scena zgaśnie
  if (Ruch.init(g('gl'))) { Ikona.obraz(20).then((i) => { Sceny.wczytaj(i); Sceny.gotowe = true; Sceny.naStrone = (i) => document.querySelector('.rama').classList.toggle('druga', !!i); }); wybory.forEach((b) => b.addEventListener('click', () => scena(b.dataset.scena))); }
  else { g('scena').classList.add('nieruchoma'); document.querySelector('.sceny').hidden = true; g('opis').textContent = 'Odpowiedź leży już w Twojej rozmowie. Ta przeglądarka pokazuje to nieruchomo.'; }

  // ---------- wycinanka i imiona ----------
  const pole = g('wycinanka'), wyc = Wycinanka.zaloz(pole, { spokojnie }); let kod = 'Miedziany Borsuk 4827', nr = 0, dosc = false; wyc.klatka(kod, spokojnie ? Wycinanka.TRWA : 0);
  const nazwij = () => { const [, a, b] = kod.match(/^(.*) (\d+)$/); g('nazwaSlowa').textContent = a; g('nazwaCyfry').textContent = b; pole.setAttribute('aria-label', 'Papierowa wycinanka komputera ' + kod); };
  // Pierwsze rysowanie kosztuje najwięcej, więc robimy je po cichu, kiedy nic się nie rusza
  (async () => {
    if (spokojnie) return; await gotowe; const spokoj = () => new Promise((ok) => { let od = 0; const f = () => { if (dosc) return ok(); if (K.contains('film') || wiezie || document.hidden || Math.abs(cel - p) > .001) od = 0; else if (++od > 2) return ok(); setTimeout(f, 90); }; f(); });
    await spokoj(); const t = document.createElement('canvas'); t.style.cssText = `position:absolute;left:0;top:0;visibility:hidden;pointer-events:none;width:${pole.clientWidth}px;height:${pole.clientHeight}px`; t.setAttribute('aria-hidden', 'true'); document.body.append(t);
    try { const cicha = Wycinanka.zaloz(t); for (const ms of [0, 460, 1100, 1480, 1560, 1640, 1800, 2060, 2400, 2720, 3000, 4060, 4260, 4600]) { await spokoj(); if (dosc) break; cicha.klatka(kod, ms); (await createImageBitmap(t)).close(); } } catch (e) { console.info(String(e)); } t.remove();
  })();
  // Pierwszy znak wycina się sam, raz, gdy ktoś do niego dojdzie
  if (!spokojnie) { let chwila = 0; const oko = new IntersectionObserver((w) => { clearTimeout(chwila); if (w.at(-1).isIntersecting) chwila = setTimeout(() => { oko.disconnect(); if (!nr) { dosc = true; wyc.graj(kod); } }, 200); }, { threshold: .6 }); oko.observe(pole); }
  g('wytnij').addEventListener('click', async () => {
    kod = nr++ ? Znaki.kod('gosc-' + Math.random()) : 'Nocna Wydra 1193'; dosc = true; wyc.graj(kod); if (spokojnie) { nazwij(); return; }
    const n = g('imieT'); n.getAnimations().forEach((x) => x.cancel()); try { await n.animate({ opacity: [1, 0] }, { duration: 90, fill: 'forwards' }).finished; } catch { return; } nazwij(); n.getAnimations().forEach((x) => x.cancel()); n.animate({ opacity: [0, 1] }, { duration: 170, easing: 'ease-out' });
  });

  // ---------- okno aplikacji, plik, koperta ----------
  const etapy = $('[data-skok]');
  g('okno').addEventListener('ekran', (e) => { const n = { puka: 0, parowanie: 1, stop: 1, imie: 2, tryb: 2 }[e.detail.w] ?? (e.detail.polaczeni ? 2 : 0); etapy.forEach((b, i) => (i === n ? b.setAttribute('aria-current', 'step') : b.removeAttribute('aria-current'))); });
  Okno.start(g('okno')); etapy.forEach((b) => b.addEventListener('click', () => Okno.od(b.dataset.skok))); g('wpisz').addEventListener('click', () => Okno.wpisz('Nocna Wydra 1193'));
  Pliki.zaloz(g('plik'), { spokojnie });
  const list = g('list'), koperta2 = list.querySelector('video'), kopiuj = g('kopiuj'), napis = kopiuj.firstChild; let lotNr = 0;
  kopiuj.addEventListener('click', async () => {
    const stan = g('skopiowane'), adres = location.href.split('#')[0], nr = ++lotNr;
    try { await navigator.clipboard.writeText(adres); } catch { stan.innerHTML = 'Skopiuj ten adres ręcznie: <span class="adres"></span>'; stan.querySelector('span').textContent = adres; return; }
    stan.textContent = ''; kopiuj.style.minWidth = kopiuj.offsetWidth + 'px'; kopiuj.classList.add('udane'); napis.textContent = 'Skopiowano'; sen(2200).then(() => { if (nr === lotNr) { kopiuj.classList.remove('udane'); napis.textContent = 'Skopiuj link'; } });
    if (spokojnie) return; list.classList.remove('pusta'); try { koperta2.currentTime = 0; await koperta2.play(); } catch { return; }
    await new Promise((ok) => { koperta2.addEventListener('ended', ok, { once: true }); setTimeout(ok, 4000); }); if (nr !== lotNr) return; // poleciała; po chwili leży gotowa następna
    list.classList.add('pusta'); await sen(270); if (nr !== lotNr) return; koperta2.currentTime = 0; await sen(120); list.classList.remove('pusta');
  });
})();
