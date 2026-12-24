// Wspólne dla paska i karty: ten sam papier i ta sama treść, żeby przy przekazaniu nic nie drgnęło.
const Kartka = (() => {
  const el = (n, klasa, tekst) => { const e = document.createElement(n); if (klasa) e.className = klasa; if (tekst !== undefined) e.textContent = tekst; return e; };
  const czeka = (n) => `Jeszcze ${n} ${n % 10 > 1 && n % 10 < 5 && !(n % 100 > 11 && n % 100 < 15) ? 'czekają' : 'czeka'}`;
  const sprawa = (k) => k.przyciski.map((p) => p.polecenie.sprawa).find((s) => s !== undefined);

  // Cudze słowa wchodzą tylko przez textContent
  function wypelnij(e, k, znak) {
    const gora = el('header'), dol = el('footer'), tekst = el('p', '', k.tekst), guziki = el('span', 'guziki'), id = sprawa(k);
    gora.append(el('b', '', k.od), el('small', '', k.pod)); if (k.jeszcze) gora.append(el('span', 'jeszcze', czeka(k.jeszcze)));
    if (id > 0) { tekst.className = 'calosc'; tekst.title = 'Pokaż w oknie'; tekst.dataset.p = JSON.stringify({ co: 'pokaz', sprawa: id, odpisz: false }); }
    const stan = el('span', 'stan', k.stan), i = k.rozmowy.findIndex((r) => r.id === k.rozmowa);
    if (i >= 0) {
      stan.textContent = `Odpowie rozmowa ${k.rozmowy[i].nazwa}`;
      // Lista do rozwinięcia zabrałaby klawiaturę, więc przycisk podaje następną rozmowę
      if (k.rozmowy.length > 1) { const z = el('button', 'zmien', 'Zmień'); z.type = 'button'; z.dataset.p = JSON.stringify({ co: 'rozmowa_sprawy', sprawa: id, rozmowa: k.rozmowy[(i + 1) % k.rozmowy.length].id }); stan.append(z); }
    }
    // Program podaje najpierw „tak”, a na karcie główny przycisk stoi na końcu
    k.przyciski.forEach((p, n) => { const b = el('button', n || k.przyciski.length < 2 ? '' : 'glowny', p.napis); b.type = 'button'; b.dataset.p = JSON.stringify(p.polecenie); guziki.prepend(b); });
    if (stan.textContent) dol.append(stan); if (k.przyciski.length) dol.append(guziki);
    const trzy = k.przyciski.length > 2 || (k.przyciski.length > 1 && !!stan.textContent);
    e.className = 'karta' + (dol.firstChild ? ' dol' : '') + (trzy ? ' trzy' : '') + (stan.textContent.length > 52 ? ' dlugi' : '');
    if (znak && !Ruch.gl) gora.prepend(Znaki.plotno(znak, 34)); // normalnie wycinankę rysuje papier
    e.replaceChildren(gora, tekst, ...(dol.firstChild ? [dol] : []));
  }

  const lezy = (u, znak, reszta) => ({ u, y: 0, rot: 0, z: 8, ty: 0, bend: 0, sc: 1, alfa: 1, mrok: 0, q: 1, zg: .012, znak, docisk: 0, ...reszta });
  function znak(kod) {
    const t = Ruch.tex.zn; if (t[kod] || !kod || !Ruch.gl) return;
    const stare = Object.keys(t); if (stare.length > 23) { Ruch.gl.deleteTexture(t[stare[0]]); delete t[stare[0]]; }
    t[kod] = Ruch.texFrom(Znaki.plotno(kod, 34, 4));
  }
  function plotno(c) {
    let jest = false; try { jest = Ruch.init(c); } catch { /* sterownik bez potrzebnych funkcji */ }
    document.body.classList.toggle('plasko', !jest);
    // Po uśpieniu albo aktualizacji sterownika karta graficzna traci wszystko, co miała
    c.addEventListener('webglcontextlost', (e) => e.preventDefault()); c.addEventListener('webglcontextrestored', () => location.reload());
    return jest;
  }
  let miara = '';
  function zmierz() { // zmienia się tylko po przejściu na ekran z innym powiększeniem
    const w = innerWidth, h = innerHeight, d = devicePixelRatio, n = [w, h, d].join(); if (n === miara) return; miara = n;
    Ruch.rozmiar({ w, h, S: 1, a: { x: 0, y: 0, w, h, cy: h / 2 }, b: { x: -5000, y: 0, w: 0, h: 0, cy: 0 } }, d);
  }
  return { sprawa, wypelnij, lezy, znak, plotno, zmierz };
})();
