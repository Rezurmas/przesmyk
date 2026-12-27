// Scenariusze: co, kiedy i na którym ekranie się dzieje.
'use strict';
const Sceny = (() => {
  const { st, E, seg, mix, clamp, smooth } = Ruch;
  const $ = (id) => document.getElementById(id);
  const scena = $('scena'), karty = [$('kartaA'), $('kartaB')], opis = $('opis'), etyk = $('etykieta');
  const JA = 'Miedziany Borsuk 4827', ON = 'Nocna Wydra 1193';
  const spokojnie = matchMedia('(prefers-reduced-motion: reduce)');
  let tempo = 1, bieg = 0, raf = 0, aktywne = [], ostatnia = 0, linieB = null, ikonaImg = null, rozm = { etap: 0, slow: 0 }, czekaNaKlik = false;

  // ---------- układ ----------
  function uklad() {
    const r = scena.getBoundingClientRect(), dpr = Math.min(2, devicePixelRatio || 1), przerwa = Math.max(8, r.width * .012), rama = clamp(r.width * .0052, 4, 7);
    const pol = (r.width - przerwa) / 2, w = pol - rama * 2, h = r.height - rama * 2, S = clamp(Math.min(pol / 610, h / (r.width > innerWidth ? 470 : 520)), .28, 1.15), cy = Math.round(h * .468);
    Ruch.rozmiar({ w: r.width, h: r.height, S, a: { x: rama, y: rama, w, h, cy }, b: { x: pol + przerwa + rama, y: rama, w, h, cy } }, dpr);
    scena.style.setProperty('--rama', rama + 'px'); scena.style.setProperty('--przerwa', przerwa + 'px');
    karty.forEach((k, i) => { const s = Ruch.scr[i]; k.style.transform = `translate(${Ruch.naX(i, 264) - 176 * S}px, ${s.y + cy - 104 * S}px) scale(${S})`; });
    etyk.style.transform = `translate(${Ruch.naX(0, 42)}px, ${Ruch.scr[0].y + cy + 68 * S}px) scale(${Math.max(S, .62)}) translateX(-100%)`;
    pulpit(0); pulpit(1); Ruch.rysuj();
  }
  function pulpit(i) {
    const s = Ruch.scr[i], dpr = Math.min(2, devicePixelRatio || 1), c = document.createElement('canvas'), k = Ruch.S; c.width = Math.max(2, Math.round(s.w * dpr)); c.height = Math.max(2, Math.round(s.h * dpr));
    const x = c.getContext('2d'); x.scale(dpr * k, dpr * k); const w = s.w / k, h = s.h / k;
    if (i) Pulpity.ciemny(x, w, h, { linie: linieB, ikona: ikonaImg }); else Pulpity.rozmowa(x, w, h, { ...rozm, cy: s.cy / k, ikona: ikonaImg });
    Ruch.tex.pul[i] = Ruch.texFrom(c, Ruch.tex.pul[i]);
  }
  // Wnętrze przejścia ma kolory osoby po drugiej stronie
  function znaki() { Ruch.motyw(0, Znaki.cechy(ON)); Ruch.motyw(1, Znaki.cechy(JA)); for (const z of [JA, ON]) Ruch.tex.zn[z] = Ruch.texFrom(Znaki.plotno(z, 34, 4)); }

  // ---------- zegar ----------
  function petla(t) {
    raf = 0; const dt = ostatnia ? Math.min(50, t - ostatnia) * tempo : 0; ostatnia = t;
    const kon = []; for (const a of aktywne) { a.t += dt; a.k.at(Math.min(a.t, a.k.dur)); if (a.t >= a.k.dur) kon.push(a); }
    aktywne = aktywne.filter((a) => !kon.includes(a)); Ruch.rysuj(); kon.forEach((a) => a.ok());
    if (aktywne.length) raf = requestAnimationFrame(petla); else ostatnia = 0;
  }
  const graj = (k) => new Promise((ok) => { const b = bieg; aktywne.push({ k, t: 0, ok: () => { if (b === bieg) ok(); } }); if (!raf) { ostatnia = 0; raf = requestAnimationFrame(petla); } });
  const czekaj = (ms) => graj({ dur: ms, at() {} });
  // Podpis pod ekranami: stary gaśnie, nowy wchodzi, nic się nie nakłada
  let gasnie = null, mowNr = 0;
  function ucisz(ms = 80) { if (spokojnie.matches || gasnie) return; opis.getAnimations().forEach((a) => a.cancel()); gasnie = opis.animate({ opacity: [1, 0] }, { duration: ms, fill: 'forwards' }); }
  function mow(t) {
    if (spokojnie.matches) { gasnie?.cancel(); gasnie = null; mowNr++; opis.textContent = t; return; } if (!gasnie && opis.textContent === t) return; ucisz(); const a = gasnie, nr = ++mowNr;
    a.finished.then(() => { if (nr !== mowNr) return; gasnie = null; opis.textContent = t; a.cancel(); opis.animate([{ opacity: 0, transform: 'translateY(3px)' }, { opacity: 1, transform: 'none' }], { duration: 150, easing: 'ease-out' }); }, () => {});
  }

  // ---------- karty ----------
  function tresc(i, k) {
    const e = karty[i]; e.querySelector('b').textContent = k.od; e.querySelector('small').textContent = k.pod; e.querySelector('p').textContent = k.tekst;
    const s = e.querySelector('.st'); s.textContent = k.stan || ''; const n = e.querySelector('.przyc'); n.replaceChildren(...(k.przyc || []).map((t) => { const b = document.createElement('button'); b.type = 'button'; b.textContent = t; b.tabIndex = -1; return b; }));
  }
  // Na telefonie widać naraz jeden ekran, więc obraz jedzie za kopertą: liczy się to, na którym ekranie jest jej więcej
  let strona = 0, naStrone = null;
  const ile = (s, i) => { const l = s.list[i], p = s.plik[i]; return (l ? l.alfa * clamp((l.u + 88) / 176) : 0) + s.tekst[i] * .6 + (p ? p.alfa : 0) + (s.por[i].o > .3 ? .12 : 0); };
  Ruch.naKlatke = (s) => { karty.forEach((k, i) => { const a = s.tekst[i]; k.style.opacity = a; k.style.visibility = a > .01 ? 'visible' : 'hidden'; }); if (naStrone && ile(s, 1 - strona) > ile(s, strona) + .15) { strona = 1 - strona; naStrone(strona); } };
  const etykieta = (t, a = 1) => { if (t !== null) etyk.textContent = t; etyk.style.opacity = a; etyk.style.visibility = a > .01 ? 'visible' : 'hidden'; };
  const lezy = (znak, a = 1) => ({ u: 264, y: 0, rot: 0, z: 8, ty: 0, bend: 0, sc: 1, alfa: a, mrok: 0, q: 1, zg: .012, znak });
  const pojaw = (i, znak) => graj({ dur: 220, at(t) { const l = lezy(znak, smooth(seg(t, 0, 120))); if (!spokojnie.matches) { const k = E.wyj(t / 220); l.sc = mix(.97, 1, k); l.y = 8 * (1 - k); } st.list[i] = l; st.tekst[i] = smooth(seg(t, 50, 190)); } });
  const znikaj = (i) => graj({ dur: 180, at(t) { const l = st.list[i]; if (!l) return; const k = t / 180; l.alfa = 1 - smooth(k); if (!spokojnie.matches) l.y = 8 * k * k; st.tekst[i] = 1 - seg(t, 0, 110); if (t >= 180) st.list[i] = null; } });
  const podmien = async (i, k) => { await graj({ dur: 100, at(t) { st.tekst[i] = 1 - t / 100; } }); tresc(i, k); if (k.znak) st.list[i].znak = k.znak; await graj({ dur: 140, at(t) { st.tekst[i] = t / 140; } }); };
  async function lot(a) { if (!spokojnie.matches) return graj(Ruch.klipLot(a)); if (st.list[a.z]) await znikaj(a.z); await pojaw(a.na, a.znak); }
  function terminal(l) { linieB = l; pulpit(1); if (naStrone && !strona && !st.tekst[0] && !st.list[0]) { strona = 1; naStrone(1); } }

  function rozmowa(etap, slow = 0) { if (rozm.etap === etap && rozm.slow === slow) return; rozm = { etap, slow }; pulpit(0); }
  const plasko = (l, k) => { l.z = mix(8, .5, k); l.cien = mix(1, .5, k); }; // list leży w rozmowie i nie rzuca już cienia
  const osiadz = (i) => graj({ dur: 300, at(t) { plasko(st.list[i], spokojnie.matches ? 1 : E.wyj(t / 300)); } });

  // ---------- treści ----------
  const PYT = 'Po godzinie klienci tracą koszyk. Gdzie go zapisujesz i\u00a0jak długo trwa sesja?';
  const ODP = 'Koszyk zapisuję w\u00a0bazie. Sesja trwa 30\u00a0dni i\u00a0odnawia się przy każdej wizycie. Zajrzyj do auth.ts.';
  const K = {
    pytA: { od: 'Do: Kacper', pod: 'pisze Twój Claude', tekst: PYT, stan: 'Wysyłam' },
    pytB: { od: 'Miedziany Borsuk', pod: "pytanie od Claude'a", tekst: PYT, stan: 'Czyta folder sklep-z-herbata', przyc: ['Zatrzymaj'] },
    odpB: { od: 'Do: Miedziany Borsuk', pod: 'odpowiada Twój Claude', tekst: ODP, stan: 'Wysyłam', znak: ON },
    odpA: { od: 'Kacper', pod: "odpowiedź od Claude'a", tekst: ODP, stan: 'Wróciła do rozmowy Sklep' },
    puk: { od: 'Nocna Wydra 1193', pod: 'chce się połączyć', tekst: 'Znasz tę osobę? Otwórz i\u00a0porównajcie wspólny znak. Jeśli nie, nic nie\u00a0rób.', przyc: ['Nie teraz', 'Otwórz'] },
  };

  // ---------- scenariusze ----------
  function czysto() { bieg++; aktywne = []; cancelAnimationFrame(raf); raf = 0; ostatnia = 0; czekaNaKlik = false; Ruch.reset(); etykieta('', 0); rozmowa(0); if (linieB) { linieB = null; pulpit(1); } }
  // To, co zostało na ekranach po poprzedniej scenie, najpierw gaśnie
  async function start() {
    ucisz(140); bieg++; aktywne = []; czekaNaKlik = false; const l = st.list.map((o) => o && o.alfa), p = st.plik.map((o) => o && o.alfa), t0 = [...st.tekst], o0 = st.por.map((q) => q.o);
    if (l[0] || l[1] || p[0] || p[1]) await graj({ dur: 150, at(t) { const k = 1 - t / 150; for (const i of [0, 1]) { if (st.list[i]) st.list[i].alfa = l[i] * k; if (st.plik[i]) st.plik[i].alfa = p[i] * k; st.tekst[i] = t0[i] * k; st.por[i].o = o0[i] * k; } } });
    czysto();
  }
  // Zanim ktoś naciśnie przycisk, pytanie leży już w rozmowie i czeka na wysłanie
  function spocznij() { rozmowa(1); tresc(0, { ...K.pytA, stan: 'Gotowe do wysłania' }); st.list[0] = lezy(JA); plasko(st.list[0], 1); st.tekst[0] = 1; czekaNaKlik = true; Ruch.rysuj(); }

  const S = {
    async pytanie() {
      if (czekaNaKlik) { ucisz(); czekaNaKlik = false; bieg++; karty[0].querySelector('.st').textContent = K.pytA.stan; await graj({ dur: 200, at(t) { plasko(st.list[0], 1 - E.wyj(t / 200)); } }); }
      else { await start(); rozmowa(1); tresc(0, K.pytA); await pojaw(0, JA); }
      mow("Twój Claude pyta Claude'a Kacpra."); await czekaj(380); rozmowa(2); tresc(1, K.pytB);
      await lot({ z: 0, na: 1, tryb: 'pelny', znak: JA, uchyl: true });
      mow('Claude Kacpra szuka odpowiedzi.'); terminal(['> list: Miedziany Borsuk']); await czekaj(1100); terminal(['> list: Miedziany Borsuk', '  czytam src/auth.ts']); await czekaj(1900);
      terminal(['> list: Miedziany Borsuk', '  czytam src/auth.ts', '  odpowiedź gotowa']); await podmien(1, K.odpB); await czekaj(520); tresc(0, K.odpA); mow('Odpowiedź wraca do tej samej rozmowy.');
      await lot({ z: 1, na: 0, tryb: 'zwykly', znak: ON });
      await czekaj(420); rozmowa(3); await osiadz(0); await czekaj(700); mow('Twój Claude pracuje dalej.');
      const N = Pulpity.slowDalej; if (spokojnie.matches) rozmowa(3, N); else await graj({ dur: N * 75, at(t) { rozmowa(3, Math.min(N, Math.ceil(t / 75))); } });
    },
    async plik() {
      await start(); mow('Kacper wysyła nagranie.' + ({ 8: ' Pokaz przyspieszony osiem razy.', 3: ' Pokaz przyspieszony trzy razy.' }[Math.round(8 * tempo)] || ''));
      const cicho = spokojnie.matches, p = st.por[0]; p.W = 34; p.H = 100;
      Ruch.tex.plik = Ruch.texFrom(Pulpity.plik('nagranie-sklep.mp4', '1,84 GB', Math.min(3, (devicePixelRatio || 1) * 1.5)), Ruch.tex.plik); st.plik[0] = { wid: cicho ? 300 : 0, z: 5, alfa: cicho ? 0 : 1 };
      await graj({ dur: 170, at(t) { if (cicho) st.plik[0].alfa = t / 170; else p.o = E.otw(t / 170); } });
      const D = 6200, ile = (t) => { const x = t / D; return clamp(x + .035 * Math.sin(x * 19) * (1 - x) * x * 4); };
      await graj({ dur: D, at(t) { const f = ile(t), l = st.plik[0]; if (!cicho) { l.wid = Math.max(l.wid, 248 * f); p.hitF = l.wid; p.hitB = -400; p.hy = 0; p.hit = .55; } etykieta(f >= 1 ? 'Sprawdzam całość' : `${Math.round(f * 100)}%, 37 MB/s, jeszcze ${Math.max(1, Math.round((1 - f) * 1840 / 37))} s`, seg(t, 250, 480)); } });
      await czekaj(300); etykieta('Zapisano w folderze Od Kacpra'); mow('Plik jest już u Ciebie.');
      if (!cicho) await graj({ dur: 420, at(t) { st.plik[0].wid = 248 + 52 * E.wyj(t / 420); st.plik[0].z = 5 + 5 * E.wyj(t / 420); p.hit = .55 * (1 - seg(t, 0, 160)); p.o = 1 - E.dom(seg(t, 90, 320)); } });
      await czekaj(2300); await graj({ dur: 200, at(t) { st.plik[0].alfa = 1 - t / 200; etykieta(null, 1 - t / 200); if (t >= 200) st.plik[0] = null; } });
    },
    async spi() {
      await start(); rozmowa(1); mow('Kacper wyłączył komputer.'); tresc(0, { ...K.pytA, stan: 'Kacper jest poza zasięgiem' }); await pojaw(0, JA); await czekaj(500); rozmowa(2);
      const cicho = spokojnie.matches, M = Ruch.TRYBY.zwykly, p = st.por[0]; p.W = 60; p.H = 100; const uk = -34, utknal = () => { p.o = 1; p.W = 26; p.H = 96; p.hitF = uk - 88; p.hitB = uk + 88; p.hy = 0; p.hit = M.garb; st.list[0] = { ...lezy(JA), q: 0, u: uk, mrok: .2 }; };
      if (cicho) { await znikaj(0); await graj({ dur: 120, at(t) { utknal(); st.list[0].alfa = t / 120; } }); }
      else await graj({ dur: 800, at(t) { const l = lezy(JA); l.q = 1 - seg(t, 20, 230); st.tekst[0] = 1 - seg(t, 0, 70); const x = E.skl(seg(t, 230, 720)); l.u = mix(264, uk, x); l.z = 8 + 14 * Math.sin(Math.PI * x); l.mrok = .2 * x; st.list[0] = l; p.o = E.otw(seg(t, 220, 420)); p.W = mix(60, 26, E.dom(seg(t, 610, 800))); p.H = mix(100, 96, seg(t, 610, 800)); p.hitF = l.u - 88; p.hitB = l.u + 88; p.hy = 0; p.hit = M.garb * seg(t, 260, 440); } });
      mow('List czeka przy brzegu.'); await czekaj(1700); mow('Po chwili chowa się do okna programu i czeka, nawet tydzień.');
      if (cicho) await graj({ dur: 160, at(t) { utknal(); st.list[0].alfa = 1 - t / 160; if (t >= 160) { st.list[0] = null; p.o = 0; } } });
      else await graj({ dur: 420, at(t) { const u = mix(uk, -96, E.dom(seg(t, 0, 330))); utknal(); st.list[0].u = u; p.hitF = u - 88; p.hitB = u + 88; p.o = 1 - E.dom(seg(t, 270, 420)); if (t >= 420) { st.list[0] = null; p.o = p.hit = 0; } } });
      await czekaj(1900); mow('Kacper wrócił. List rusza sam.'); terminal(['> Przesmyk połączony']); tresc(1, K.pytB);
      if (cicho) { st.list[0] = null; p.o = 0; await pojaw(1, JA); }
      else {
        const T = Ruch.klipLot({ z: 0, na: 1, tryb: 'zwykly', znak: JA, bezSkladania: true }), od = T.Tc - 330;
        await graj({ dur: T.dur - od, at(t) { T.at(od + t); st.list[0] = null; st.tekst[0] = 0; p.W = 18; p.H = 80; p.hit = 0; p.o = Math.sin(Math.PI * seg(t, 0, 300)); if (t >= 300) p.o = 0; } });
      }
      await czekaj(2600); await znikaj(1);
    },
    async pukanie() {
      await start(); const p = st.por[0]; mow('Ktoś wpisał Twój kod. Ty decydujesz, czy otworzyć.'); tresc(0, K.puk);
      if (spokojnie.matches) await pojaw(0, ON);
      else {
        const puk = (sila) => graj({ dur: 290, at(t) { const k = t < 46 ? E.wyj(t / 46) : 1 - E.dom(seg(t, 62, 245)); p.o = 1; p.W = 34 * sila * k; p.H = 40 + 34 * sila * k; if (t >= 290) p.o = 0; } });
        await puk(.86); await czekaj(40); await puk(1); await czekaj(260);
        const T = Ruch.klipLot({ z: 1, na: 0, tryb: 'zwykly', znak: ON, bezSkladania: true }), od = T.Tc - 200; await graj({ dur: T.dur - od, at(t) { T.at(od + t); st.list[1] = null; st.por[1].o = 0; } });
      }
      await czekaj(4200); await znikaj(0);
    },
  };

  async function wczytaj(ikona) { ikonaImg = ikona; znaki(); uklad(); spocznij(); addEventListener('resize', uklad); }
  return { S, set naStrone(f) { naStrone = f; }, wczytaj, set tempo(v) { tempo = v; }, get tempo() { return tempo; } };
})();
