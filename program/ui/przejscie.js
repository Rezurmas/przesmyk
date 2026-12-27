// Pasek przy brzegu ekranu. Gra po kolei to, o czym mówi program, a w spoczynku leży poza ekranem i nic nie rysuje.
(() => {
  const { invoke } = window.__TAURI__.core, { listen } = window.__TAURI__.event;
  const { st, E, seg, mix, clamp, smooth, TRYBY } = Ruch, SRODEK = 264;
  const kartka = document.getElementById('karta'), etykieta = document.getElementById('etykieta'), spokojnie = matchMedia('(prefers-reduced-motion: reduce)');
  const papier = Kartka.plotno(document.getElementById('plotno')), cicho = () => spokojnie.matches || !papier;
  const lezy = (znak, reszta) => Kartka.lezy(SRODEK, znak, reszta);

  let strona = null;      // przy którym brzegu stoi okno; bez strony leży poza ekranem
  let lezaca = null;      // rozłożona karta na ekranie
  let uchylone = false;   // druga strona myśli
  let plik = null;        // przesyłka, którą właśnie widać
  let samaZniknie = 0;

  // ---------- zegar ----------
  let czynne = [], raf = 0, poprz = 0;
  const naKlatke = () => { kartka.style.opacity = st.tekst[0]; }; if (papier) Ruch.naKlatke = naKlatke;
  const rysuj = () => papier ? Ruch.rysuj() : naKlatke();
  function petla(t) {
    raf = 0; const dt = poprz ? Math.min(50, t - poprz) : 0; poprz = t; const kon = [];
    for (const a of czynne) { a.t += dt; a.at(Math.min(a.t, a.dur)); if (a.t >= a.dur) kon.push(a); }
    czynne = czynne.filter((a) => !kon.includes(a)); rysuj(); for (const a of kon) a.ok();
    if (czynne.length) raf = requestAnimationFrame(petla); else poprz = 0;
  }
  const graj = (dur, at) => new Promise((ok) => { czynne.push({ dur, at, t: 0, ok }); raf ||= requestAnimationFrame(petla); });
  const klatka = () => new Promise(requestAnimationFrame);
  let obudz = null; // przerwa kończy się wcześniej, gdy coś nowego czeka w kolejce
  const pilne = () => kolej.some((x) => x.co !== 'plik'); // postęp pliku może poczekać, bo liczy się tylko ostatni
  const przerwa = (ms) => pilne() ? Promise.resolve() : new Promise((ok) => { const c = setTimeout(ok, ms); obudz = () => { clearTimeout(c); ok(); }; });

  // ---------- okno ----------
  function czysto() { clearTimeout(plik?.cisza); Ruch.reset(); etykieta.style.opacity = 0; lezaca = null; plik = null; uchylone = false; }
  async function stan(s, kod) {
    if (strona && strona !== s) { podnies(); czysto(); rysuj(); }
    strona = s; Ruch.scr[0].side = s === 'lewa' ? -1 : 1; document.body.classList.toggle('lewa', s === 'lewa');
    if (papier && kod) Ruch.motyw(0, Znaki.cechy(kod));
    await invoke('pasek', { strona: s }); await klatka(); if (papier) Kartka.zmierz();
  }
  async function odejdz() {
    if (!strona || lezaca || uchylone || plik) return;
    czysto(); rysuj(); await klatka(); await klatka(); // najpierw czysty obraz, bo to on pokaże się następnym razem
    if (kolej.length) return; strona = null; await invoke('pasek', { strona: null });
  }

  // ---------- karta ----------
  const klikalna = (karta, znak, poloz) => invoke('kartka', { karta: karta && { ...karta, znak }, poloz });
  function poloz(karta, znak) {
    lezaca = { karta, znak }; st.list[0] = papier ? lezy(znak) : null; st.tekst[0] = 1; rysuj();
    if (karta.przyciski.length) return klikalna(karta, znak, true);
    // Bez przycisków nie ma na co czekać: karta znika po czasie potrzebnym na przeczytanie
    samaZniknie = setTimeout(() => dodaj({ co: 'schowaj' }), 3500 + Math.min(6500, karta.tekst.length * 30));
  }
  function podnies() { clearTimeout(samaZniknie); return lezaca?.karta.przyciski.length ? klikalna(null, null, false) : undefined; }
  function pojaw(znak) {
    return graj(220, (t) => {
      if (papier) { const k = E.wyj(t / 220); st.list[0] = lezy(znak, { alfa: smooth(seg(t, 0, 120)), ...(cicho() ? {} : { sc: mix(.97, 1, k), y: 8 * (1 - k) }) }); }
      st.tekst[0] = smooth(seg(t, 50, 190));
    });
  }
  async function zniknij() {
    if (!lezaca) return; const znak = lezaca.znak; podnies(); lezaca = null;
    await graj(180, (t) => { const k = t / 180; if (papier) st.list[0] = lezy(znak, { alfa: 1 - smooth(k), y: cicho() ? 0 : 8 * k * k }); st.tekst[0] = 1 - seg(t, 0, 110); if (t >= 180) st.list[0] = null; });
  }

  // ---------- co gramy ----------
  const szpara = (p, o) => { Ruch.szczelina(p, 1); p.o = o; };
  async function mrugnij(r, od) {
    const p = st.por[0], z = cicho(); Object.assign(p, { W: od ? 20 : 11, H: od ? 38 : 30, hit: 0 });
    await graj(260, (t) => {
      if (!z) p.o = od ? E.otw(seg(t, 20, 90)) * (1 - E.dom(seg(t, 130, 250))) : Math.sin(Math.PI * seg(t, 0, 130));
      st.zn[0] = od ? { znak: r.pieczec, u: z ? 34 : mix(-18, 48, E.wyj(seg(t, 30, 190))), sc: .82, alfa: seg(t, 20, 60) * (1 - seg(t, 170, 260)) } : null;
      if (t >= 260 || t >= 130 && !od) { p.o = 0; st.zn[0] = null; }
    });
    if (uchylone) { szpara(p, 1); rysuj(); }
  }
  // Połowa lotu, którą widać na tym ekranie. Druga połowa gra w tej samej chwili u drugiej osoby.
  async function przylot(r, tryb, bylo) {
    const K = Ruch.klipLot({ z: 1, na: 0, tryb, znak: r.pieczec }), otwarcie = 300 * TRYBY[tryb].otw / 250, start = K.Tc - Math.max(r.o + r.za_ms - performance.now(), otwarcie);
    await graj(K.dur - start, (t) => { K.at(start + t); st.list[1] = null; st.por[1].o = 0; if (bylo && start + t < K.Tc) st.por[0].o = Math.max(st.por[0].o, tryb === 'pelny' ? .26 : .33); });
  }
  async function odlot(r, tryb) {
    const K = Ruch.klipLot({ z: 0, na: 1, tryb, znak: r.pieczec, uchyl: uchylone }), start = K.Tc - Math.max(r.o + r.za_ms - performance.now(), 240), znikad = !lezaca;
    podnies(); lezaca = null;
    await graj(K.Tc + 35 + TRYBY[tryb].otw * 1.15 - start, (t) => { K.at(start + t); st.list[1] = null; st.por[1].o = 0; if (znikad) { st.tekst[0] = 0; if (st.list[0]) st.list[0].alfa = smooth(seg(t, 0, 110)); } });
    st.list[0] = null; if (uchylone) szpara(st.por[0], 1); rysuj();
  }

  // Kartka pliku jedzie do `na`. Nowa jazda przejmuje starą w pół drogi, a gdy gra coś innego, kartka stoi i nie rusza wspólnej szpary.
  function jedz(na, ile) {
    const ja = plik, z = ja.wid, moja = ja.jazda = {}, p = st.por[0];
    const ustaw = (wid, o = 1) => { ja.wid = wid; if (st.plik[0] && !cicho()) { st.plik[0].wid = wid; Object.assign(p, { W: 34, H: 100, o: Math.max(p.o, o), hitF: wid, hitB: -400, hy: 0, hit: .55 }); } };
    if (cicho() || Math.abs(na - z) < .25) { ustaw(na); return rysuj(); } // wielki plik rusza się o ułamek piksela, więc nie ma czego animować
    return graj(ile, (t) => { if (plik === ja && ja.jazda === moja) ustaw(mix(z, na, t / ile), E.otw(seg(t, 0, 170))); }); // list mógł po sobie zamknąć szparę
  }

  const GRA = {
    async list(r) {
      // Kartę z przyciskami zabiera tylko ważniejsza: decyzji nie zabiera nic, a „Zatrzymaj” ustępuje miejsca decyzji
      const od = r.kierunek === 'od', wazna = !lezaca?.zalatwiona && lezaca?.karta.przyciski.some((p) => p.polecenie.sprawa !== undefined || !r.karta.przyciski.length);
      if (wazna && strona !== r.strona) return; // leży przy drugim brzegu i zostaje tam
      const tryb = r.tempo === 'pelne' ? 'pelny' : 'zwykly', bylo = uchylone; if (od) uchylone = false;
      await stan(r.strona, wazna ? null : r.kod); Kartka.znak(r.pieczec);
      if (r.tempo === 'mrugniecie' || wazna) return mrugnij(r, od);
      if (od) await zniknij();
      if (!cicho() && !od) return odlot(r, tryb);
      if (!od) await zniknij();
      Kartka.wypelnij(kartka, r.karta, r.pieczec); if (r.karta.przyciski.length) klikalna(r.karta, r.pieczec, false);
      await (cicho() ? pojaw(r.pieczec) : przylot(r, tryb, bylo)); return poloz(r.karta, r.pieczec);
    },
    async uchyl(r) { if (cicho() || plik || (lezaca && strona !== r.strona)) return; await stan(r.strona, r.kod); uchylone = true; const p = st.por[0]; await graj(220, (t) => szpara(p, E.otw(t / 220))); },
    async domknij() { if (!uchylone) return; uchylone = false; const p = st.por[0]; await graj(180, (t) => szpara(p, 1 - E.dom(t / 180))); p.o = 0; },
    async utknal(r) {
      if (cicho() || lezaca) return; await stan(r.strona, r.kod); Kartka.znak(r.pieczec); uchylone = false;
      const p = st.por[0], uk = -34, garb = TRYBY.zwykly.garb, dotyk = (u) => { p.hitF = u - 88; p.hitB = u + 88; p.hy = 0; };
      await graj(800, (t) => {
        const x = E.skl(seg(t, 230, 720)), u = mix(SRODEK, uk, x); st.list[0] = lezy(r.pieczec, { alfa: smooth(seg(t, 0, 110)), q: 1 - seg(t, 20, 230), u, z: 8 + 14 * Math.sin(Math.PI * x), mrok: .2 * x });
        p.o = E.otw(seg(t, 220, 420)); p.W = mix(60, 26, E.dom(seg(t, 610, 800))); p.H = mix(100, 96, seg(t, 610, 800)); dotyk(u); p.hit = garb * seg(t, 260, 440);
      });
      await przerwa(2800);
      await graj(420, (t) => { const u = mix(uk, -96, E.dom(seg(t, 0, 330))); st.list[0] = lezy(r.pieczec, { q: 0, u, mrok: .2 }); dotyk(u); p.o = 1 - E.dom(seg(t, 270, 420)); if (t >= 420) { st.list[0] = null; p.o = p.hit = 0; } });
    },
    async puka(r) {
      await zniknij(); await stan(r.strona, r.kod); Kartka.znak(r.kod); Kartka.wypelnij(kartka, r.karta, r.kod); klikalna(r.karta, r.kod, false);
      if (cicho()) await pojaw(r.kod);
      else {
        const p = st.por[0], puk = (sila) => graj(290, (t) => { const k = t < 46 ? E.wyj(t / 46) : 1 - E.dom(seg(t, 62, 245)); p.hit = 0; p.o = 1; p.W = 34 * sila * k; p.H = 40 + 34 * sila * k; if (t >= 290) p.o = 0; });
        await puk(.86); await puk(1); await graj(200, () => {});
        await przylot({ pieczec: r.kod, o: 0, za_ms: 0 }, 'zwykly', false);
      }
      return poloz(r.karta, r.kod);
    },
    async podmien({ karta }) {
      if (lezaca && strona === karta.strona) {
        clearTimeout(samaZniknie); const mialaGuziki = lezaca.karta.przyciski.length; await stan(strona, karta.kod); Kartka.znak(karta.kod); Kartka.wypelnij(kartka, karta, karta.kod);
        if (mialaGuziki && !karta.przyciski.length) klikalna(null, null, false); return poloz(karta, karta.kod);
      }
      await zniknij(); await stan(karta.strona, karta.kod); Kartka.znak(karta.kod); Kartka.wypelnij(kartka, karta, karta.kod); await pojaw(karta.kod); return poloz(karta, karta.kod);
    },
    async schowaj() {
      if (!lezaca) return; await przerwa(60);
      const n = kolej.find((x) => x.co !== 'plik'); if (n?.co === 'list' && n.kierunek === 'do' && n.kod === lezaca.karta.kod && n.strona === strona && n.tempo !== 'mrugniecie' && !cicho()) { lezaca.zalatwiona = true; return; } // ta sama kartka zaraz złoży się w kopertę
      return zniknij();
    },
    async plik(r) {
      const od = r.kierunek === 'od', f = r.czesc, koniec = f >= 1;
      // Naraz idzie kilka paczek, a kartka jest jedna: zostaje przy swojej, dopóki ta nie dojdzie albo nie stanie
      if (plik && plik.nr !== r.nr) return;
      if (lezaca) return koniec ? GRA.plik_stanal() : undefined;
      clearTimeout(plik?.cisza); etykieta.textContent = koniec ? (od ? 'Doszło w całości' : 'Wysłane w całości') : `${Math.floor(f * 100)}%${r.napis ? ', ' + r.napis : ''}`;
      if (!plik) {
        await stan(r.strona, r.kod); uchylone = false; plik = { nr: r.nr, wid: od ? 0 : 248 };
        if (papier) Ruch.tex.plik = Ruch.texFrom(arkusz(r.nazwa, r.bajty), Ruch.tex.plik);
        await graj(170, (t) => { if (!cicho()) Object.assign(st.por[0], { W: 34, H: 100, o: E.otw(t / 170) }); if (papier) st.plik[0] = { wid: cicho() ? 300 : plik.wid, z: 5, alfa: cicho() || !od ? t / 170 : 1 }; etykieta.style.opacity = t / 170; });
      }
      const na = 248 * (od ? f : 1 - f);
      // Postęp przychodzi co 300 ms, a jazda trwa dłużej, więc następny zastaje kartkę w ruchu. Dlatego nikt tu na nią nie czeka.
      if (!koniec) { plik.cisza = setTimeout(() => dodaj({ co: 'plik_stanal' }), 8000); jedz(na, 500); return; }
      await jedz(na, 240); const p = st.por[0];
      if (!cicho()) await graj(420, (t) => { if (od && st.plik[0]) { st.plik[0].wid = 248 + 52 * E.wyj(t / 420); st.plik[0].z = 5 + 5 * E.wyj(t / 420); } p.hit = .55 * (1 - seg(t, 0, 160)); p.o = 1 - E.dom(seg(t, 90, 320)); });
      await przerwa(2300); return GRA.plik_stanal();
    },
    // Przesyłka stanęła albo się skończyła. Jej kolejka jest w oknie, więc przy brzegu nic nie wisi.
    async plik_stanal() { if (!plik) return; clearTimeout(plik.cisza); const p = st.por[0], o = p.o; await graj(200, (t) => { if (st.plik[0]) st.plik[0].alfa = 1 - t / 200; p.o = o * (1 - t / 200); etykieta.style.opacity = 1 - t / 200; }); st.plik[0] = null; p.o = p.hit = 0; plik = null; },
  };

  // Kartka pliku: nazwa ucięta w środku, żeby było widać końcówkę
  const rozmiar = (b) => { let i = 0; while (b >= 1000 && i < 4) { b /= 1000; i++; } return `${String(+b.toFixed(b < 10 && i ? 1 : 0)).replace('.', ',')} ${['B', 'KB', 'MB', 'GB', 'TB'][i]}`; };
  function arkusz(nazwa, bajty) {
    const g = 3, c = document.createElement('canvas'); c.width = 248 * g; c.height = 116 * g; const x = c.getContext('2d'); x.scale(g, g);
    const t = x.createLinearGradient(0, 0, 0, 116); t.addColorStop(0, '#FFFDF7'); t.addColorStop(1, '#F6F0E3'); x.fillStyle = t;
    x.beginPath(); x.moveTo(7, .5); x.lineTo(226, .5); x.lineTo(247.5, 22); x.lineTo(247.5, 109); x.quadraticCurveTo(247.5, 115.5, 241, 115.5); x.lineTo(7, 115.5); x.quadraticCurveTo(.5, 115.5, .5, 109); x.lineTo(.5, 7); x.quadraticCurveTo(.5, .5, 7, .5); x.fill(); x.strokeStyle = 'rgba(185,169,144,.8)'; x.stroke();
    x.fillStyle = '#E4D9C4'; x.beginPath(); x.moveTo(226, .5); x.lineTo(226, 18); x.quadraticCurveTo(226, 22, 230, 22); x.lineTo(247.5, 22); x.fill();
    const UI = '"Segoe UI Variable Text", "Segoe UI", sans-serif', kon = /\.([^.\s]{1,5})$/.exec(nazwa)?.[1].toLowerCase();
    x.fillStyle = '#2C5AA0'; x.beginPath(); x.roundRect(18, 20, 48, 34, 5); x.fill(); if (kon) { x.fillStyle = '#FFFCF5'; x.textAlign = 'center'; x.font = '600 13px ' + UI; x.fillText(kon, 42, 41.5, 42); x.textAlign = 'left'; }
    x.font = '600 14px ' + UI; const z = [...nazwa]; let n = nazwa, ile = z.length; while (x.measureText(n).width > 212 && ile > 8) { ile--; const tyl = Math.min(8, ile >> 1); n = z.slice(0, ile - tyl).join('') + '…' + z.slice(-tyl).join(''); }
    x.fillStyle = '#302D29'; x.fillText(n, 18, 78); x.font = '12.5px ' + UI; x.fillStyle = '#6D665E'; x.fillText(rozmiar(bajty), 18, 98); return c;
  }

  // ---------- kolejka ----------
  let kolej = [], trwa = false;
  function dodaj(r) {
    r.o = performance.now();
    // Liczy się tylko ostatni postęp, a paczka, którą właśnie widać, ma pierwszeństwo przed innymi
    if (r.co === 'plik') { const i = kolej.findIndex((x) => x.co === 'plik'); if (i >= 0) { if (r.nr === plik?.nr || kolej[i].nr !== plik?.nr) kolej[i] = r; return; } }
    // Gdy ekran był zablokowany, nikt nie chce oglądać wszystkich zaległych lotów po kolei
    if (kolej.length > 5) kolej = kolej.filter((x) => x.co === 'plik_stanal' || x.co === 'podmien' || x.co === 'schowaj' || x.co === 'domknij' || x.karta?.przyciski.length).concat({ co: 'domknij', o: r.o }); // szpara po pominiętym liście nie może zostać
    kolej.push(r); if (r.co !== 'plik') { obudz?.(); obudz = null; } pracuj();
  }
  async function pracuj() {
    if (trwa) return; trwa = true;
    for (;;) {
      while (kolej.length) {
        const r = kolej.shift();
        if (r.co === 'list' && !r.karta.przyciski.length && performance.now() - r.o > 4000) {
          await GRA.domknij(); if (lezaca?.zalatwiona) await zniknij(); // miała się złożyć w kopertę właśnie tego listu
          continue;
        }
        if (plik && r.co !== 'plik') plik.jazda = null;
        try { await GRA[r.co]?.(r); } catch (e) { console.error(e); czysto(); klikalna(null, null, false); }
      }
      await odejdz(); if (!kolej.length) break;
    }
    trwa = false;
  }
  // Po resecie karty graficznej strona wczytuje się od nowa, a okna stoją tam, gdzie stały
  klikalna(null, null, false); invoke('pasek', { strona: null });
  listen('ruch', ({ payload }) => dodaj(payload));
})();
