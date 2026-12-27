// Klikalny środek papieru. Decyduje silnik, karta tylko oddaje kliknięcie.
(() => {
  const { invoke } = window.__TAURI__.core, { listen } = window.__TAURI__.event, e = document.getElementById('karta');
  // Karta wysuwa się pod ręką, więc kliknięcie wymierzone w coś innego nie może jeszcze o niczym decydować
  const ZWLOKA = 450;
  const papier = Kartka.plotno(document.getElementById('plotno')); let sprawa, rozmowa, lezyOd = 0, zmianaOd = 0, trzyma = false;
  const wyslij = (polecenie) => invoke('z_karty', { polecenie });

  listen('kartka', ({ payload: { karta, poloz } }) => {
    if (!karta) { lezyOd = 0; trzyma = false; document.body.classList.add('pusta'); return; }
    // Kolejna sprawa może zająć to samo miejsce między kliknięciami dwukliku.
    const numer = Kartka.sprawa(karta) ?? JSON.stringify(karta.przyciski.map((p) => p.polecenie.nr)); // „Zatrzymaj” ma tylko numer pytania
    // Silnik trzyma jedną kartę, a nieruchoma myszka nie powie mu o następnej
    if (numer !== sprawa) { sprawa = numer; lezyOd = 0; if (trzyma) wyslij({ co: 'trzymaj', tak: true }); }
    if (karta.rozmowa !== rozmowa) { rozmowa = karta.rozmowa; zmianaOd = performance.now(); }
    Kartka.wypelnij(e, karta, karta.znak); const nowa = !document.body.classList.contains('pusta');
    if (papier) { Kartka.zmierz(); Kartka.znak(karta.znak); Ruch.st.list[0] = Kartka.lezy(innerWidth / 2, karta.znak, { cien: 0 }); Ruch.rysuj(); }
    if (nowa) for (const x of e.children) x.classList.add('nowa');
    if (poloz) { document.body.classList.remove('pusta'); lezyOd ||= performance.now(); }
  });
  addEventListener('resize', () => { if (papier && Ruch.st.list[0]) { Kartka.zmierz(); Ruch.st.list[0].u = innerWidth / 2; Ruch.rysuj(); } });

  e.addEventListener('click', (z) => {
    const b = z.target.closest('[data-p]'); if (!b || !lezyOd) return;
    // „Zmień” wolno klikać raz za razem, bo o niczym jeszcze nie decyduje
    if (performance.now() - (b.classList.contains('zmien') ? lezyOd : Math.max(lezyOd, zmianaOd)) < ZWLOKA) return;
    e.classList.add('czeka'); wyslij(JSON.parse(b.dataset.p));
    setTimeout(() => e.classList.remove('czeka'), 4000); // odpowiedź silnika i tak rysuje kartę od nowa
  });
  const trzymaj = (tak) => { if (lezyOd && trzyma !== tak) { trzyma = tak; wyslij({ co: 'trzymaj', tak }); } };
  document.addEventListener('mouseenter', () => trzymaj(true)); document.addEventListener('mouseleave', () => trzymaj(false));
  document.addEventListener('contextmenu', (z) => z.preventDefault());
})();
