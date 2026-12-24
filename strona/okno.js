// Okno aplikacji: działająca makieta, bez prawdziwego łączenia. Ten sam plik służy stronie i makiecie.
// Napisy unikają odmiany imion i rodzaju, bo imię wpisuje użytkownik.
'use strict';
const Okno = (() => {
  const JA = 'Miedziany Borsuk 4827', KACPER = 'Nocna Wydra 1193', OLA = 'Srebrna Czapla 5520', ROZMOWY = { Sklep: 'sklep-z-herbata', Strona: 'strona-firmowa' };
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const DUZA = (s) => s[0].toUpperCase() + s.slice(1);
  const ile = (n, [jeden, kilka, wiele]) => `${n} ${n === 1 ? jeden : n % 10 > 1 && n % 10 < 5 && (n % 100 < 10 || n % 100 > 20) ? kilka : wiele}`;
  const wyc = (kod, px, kl = '') => `<span class="wyc ${kl}" data-znak="${esc(kod)}" data-px="${px}" aria-hidden="true"></span>`;
  const X = '<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M1.5 1.5l9 9M10.5 1.5l-9 9" stroke="currentColor" fill="none"/></svg>';
  const strzalka = (d) => `<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="${d}" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>`, WSTECZ = strzalka('M10 3 5 8l5 5'), DALEJ = strzalka('m6 3 5 5-5 5');
  const KROPKI = '<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><g fill="currentColor"><circle cx="3" cy="8" r="1.4"/><circle cx="8" cy="8" r="1.4"/><circle cx="13" cy="8" r="1.4"/></g></svg>';
  const TRYBY = [
    ['ja', 'Pytaj mnie za każdym razem', "Zobaczysz pytanie. Oddasz je swojemu Claude'owi, odpiszesz albo odrzucisz."],
    ['sam', 'Odpowiadaj automatycznie', 'Claude sam przeczyta pliki z wybranego folderu i odeśle odpowiedź. Niczego nie zmieni.'],
  ];

  // Wszystko, co czeka na człowieka, ma jeden wygląd: od kogo, treść i najwyżej trzy przyciski
  const RODZAJE = {
    pytanie: { nazwa: ['pytanie', 'pytania', 'pytań'], co: "pytanie od Claude'a", tak: "Oddaj Claude'owi", nie: 'Odrzuć', odpisz: true },
    odpowiedz: { nazwa: ['odpowiedź', 'odpowiedzi', 'odpowiedzi'], co: "odpowiedź od Claude'a", tak: "Oddaj Claude'owi", nie: 'Odrzuć' },
    plik: { nazwa: ['plik', 'pliki', 'plików'], co: 'plik do odebrania', tak: 'Odbierz', nie: 'Odrzuć' },
    dosc: { nazwa: ['wymiana listów', 'wymiany listów', 'wymian listów'], co: '12 listów bez udziału człowieka', tak: 'Niech piszą dalej', nie: 'Zakończ wymianę' },
    sprawdz: { nazwa: ['niepewny list', 'niepewne listy', 'niepewnych listów'], co: 'nie wiadomo, czy Claude skończył', tak: 'Zapytaj jeszcze raz', nie: 'Zostaw' },
    wygasl: { nazwa: ['niewysłany list', 'niewysłane listy', 'niewysłanych listów'], co: 'list nie doszedł przez 7 dni', tak: 'Wyślij jeszcze raz', nie: 'Usuń' },
  };
  const SPRAWY = [
    { typ: 'pytanie', kod: KACPER, o: '14:31', tekst: 'Jak liczysz darmową dostawę: przed rabatem czy po nim?' },
    { typ: 'odpowiedz', kod: OLA, o: '13:58', tekst: 'Hurtownia zmienia ceny w poniedziałek. Do tego czasu trzymaj się pliku cennik.csv, który masz u siebie.', pod: 'Wróci do rozmowy Sklep, bo tam padło pytanie.' },
    { typ: 'plik', kod: KACPER, o: '13:40', tekst: 'kopia-bazy.zip', pod: '8,2 GB. To więcej niż 5 GB na dobę, więc bez Twojej zgody nie wejdzie. Po zapisaniu zostanie 48 GB wolnego miejsca.' },
    { typ: 'dosc', kod: KACPER, o: '12:15', tekst: 'Zostańmy przy sesji na 30 dni. Jak często czyścisz stare koszyki?', pod: 'To dwunasty list z rzędu. Dalej nic nie pójdzie bez Ciebie.' },
    { typ: 'sprawdz', kod: KACPER, o: '11:02', tekst: 'Gdzie zapisujesz koszyk i jak długo trwa sesja?', pod: 'Program zamknął się, gdy Twój Claude nad tym pracował. Mógł już coś zrobić, więc nic nie rusza samo.' },
    { typ: 'wygasl', kod: OLA, o: 'wczoraj', tekst: 'Czy nowe zdjęcia herbat są już gotowe?', pod: 'Komputer tej osoby był wyłączony. Twój Claude wie, że list nie doszedł.' },
  ];
  // Każde nieudane połączenie ma ten sam ekran. „Nie teraz” i brak reakcji wyglądają tak samo, żeby obcy niczego się nie dowiedział
  const POWODY = {
    rozne: ['Połączenie przerwane', 'Znaki lub słowa się różniły. Sprawdźcie przez telefon, czy wpisaliście właściwy kod.', ['start', 'Wróć']],
    niema: ['Nie widzę tego komputera', 'Druga osoba musi mieć włączony Przesmyk i internet. Sprawdź też kod. Jeśli jest dobry, poproś o pełne zaproszenie i wklej je zamiast kodu.', ['popraw', 'Popraw kod']],
    cisza: ['Nikt nie otworzył', 'Pukanie trwa minutę. Zadzwońcie do siebie i spróbuj jeszcze raz.', ['zapukaj', 'Zapukaj jeszcze raz'], ['start', 'Wróć']],
    limit: ['Na razie dość pukania', 'Trzy próby na 10 minut to granica. Potem możesz zapukać znowu.', ['start', 'Wróć']],
    usun: ['Usunąć ten kontakt?', 'Połączenie się zamknie, a niewysłane listy i pliki przepadną. To, co już odebrane, zostanie na dysku.', ['usunTak', 'Usuń'], ['zostaw', 'Zostaw']],
  };

  let el, w, wpis, blad, osoba, wspolny, nowy, czas, ludzie, menu, pauza, siec, nowi, wtyczka, dokad, rozmowy, czeka, sprawa, odpisuje, powod, zastap, rozwin; // stan całego okna
  let pisze = 0, pisany = ''; // pisany: kod, który strona właśnie wpisuje sama

  const kontakt = (n) => ({ kod: n.kod, imie: n.imie, jest: true, stop: false, tryb: n.tryb, folder: n.folder, czyta: true, wpuszcza: true, strona: 'p', kolejka: [] });
  const PLIK = () => ({ n: 'nagranie-sklep.mp4', mb: 1840, r: '1,84 GB', ile: 0 });
  // Skok z odnośnika: który ekran i co na nim zastajesz
  const SKOKI = {
    osoba: () => { znam({ tryb: 'sam', folder: ROZMOWY.Sklep }); return 'osoba'; },
    dzien: () => { znam(); czeka = SPRAWY.slice(0, 3); return 'glowny'; },
    sprawy: () => { znam(); czeka = SPRAWY.slice(); return 'czeka'; },
    list: () => { znam(); czeka = SPRAWY.slice(0, 3); return 'list'; },
    bezrozmowy: () => { znam(); czeka = SPRAWY.slice(0, 1); rozmowy = []; dokad = ''; return 'list'; },
    pliki: () => { znam(); ludzie[0].kolejka = [{ ...PLIK(), ile: 41 }, { n: 'zdjecia-polki.zip', mb: 240, r: '240 MB', ile: 0 }]; return 'osoba'; },
    pierwszy: () => { ludzie = []; wtyczka = 'pytaj'; return 'wtyczka'; },
    bezclaude: () => { ludzie = []; wtyczka = 'brak'; return 'wtyczka'; },
    bezsieci: () => { znam(); siec = false; return 'glowny'; },
    nowykomputer: () => { znam(); nowy.kod = 'Zimowy Ryś 3307'; return 'imie'; },
    niema: () => { powod = 'niema'; return 'stop'; }, cisza: () => { powod = 'cisza'; return 'stop'; }, limit: () => { powod = 'limit'; return 'stop'; },
  };
  const znam = (n) => ludzie.unshift(kontakt({ ...nowy, ...n }));
  function od(widok = 'glowny') {
    clearTimeout(czas); wpis = ''; blad = ''; osoba = sprawa = 0; menu = pauza = zastap = rozwin = false; siec = nowi = true; wtyczka = 'jest'; dokad = 'Sklep'; rozmowy = Object.keys(ROZMOWY); czeka = []; odpisuje = null; powod = 'rozne'; wspolny = JA + '|' + KACPER + '|1';
    ludzie = [{ ...kontakt({ kod: OLA, imie: 'Ola', tryb: 'ja', folder: '' }), jest: false, czyta: false, kolejka: [{ list: '14:02' }] }];
    nowy = { kod: KACPER, imie: 'Kacper', tryb: 'ja', folder: '' };
    zmien(SKOKI[widok] ? SKOKI[widok]() : widok);
  }

  // ---------- kawałki, które się powtarzają ----------
  const stoi = (o) => pauza || o.stop, lacznosc = (o) => (stoi(o) ? 'wstrzymano' : siec && o.jest ? 'połączono' : 'poza zasięgiem');
  function dopisek(o) { // co jest w drodze do tej osoby
    const n = o.kolejka.length, l = o.kolejka.filter((k) => k.list).length; if (!n) return '';
    if (lacznosc(o) === 'połączono') return 'wysyłam plik';
    return ile(n, l === n ? ['list czeka', 'listy czekają', 'listów czeka'] : l ? ['przesyłka czeka', 'przesyłki czekają', 'przesyłek czeka'] : ['plik czeka', 'pliki czekają', 'plików czeka']);
  }
  const kto = (imie) => `<h2${imie.length > 15 ? ' class="dlugi"' : ''}>${esc(imie)}</h2>`;
  const znajomy = (kod) => ludzie.find((o) => o.kod === kod) || { kod, imie: kod };
  const wroc = (t, a = 'start') => `<button type="button" class="wroc" data-a="${a}">${WSTECZ}${t}</button>`;
  const baner = (t, a, n) => `<p class="baner"><span>${t}</span>${a ? `<button type="button" class="b3" data-a="${a}">${n}</button>` : ''}</p>`;
  // Ostrzeżenie chodzi razem z folderem, więc jest i przy pierwszym spotkaniu, i w ustawieniach znajomego
  const folder = (o) => o.folder ? `<p class="folder"><span>Claude widzi <b>${esc(o.folder)}</b></span><button type="button" class="b3" data-a="folder">Zmień</button></p><p class="uwaga">Wszystko z tego folderu może trafić do tej osoby, w najgorszym razie także adres e-mail Twojego konta Claude. Nie trzymaj tam haseł.</p>` : '<button type="button" class="b2" data-a="folder">Wybierz folder</button>';
  const postep = (o, k, i) => (k.list ? `czeka na połączenie, napisany o ${k.list}` : lacznosc(o) !== 'połączono' ? `${k.r}, poleci po połączeniu` : i ? `${k.r}, następny w kolejce` : `${Math.floor(k.ile)}%, jeszcze ${Math.max(1, Math.round((100 - k.ile) / 100 * k.mb / 37))} s`);
  const kolejka = (o) => o.kolejka.length ? `<ul class="kolejka">${o.kolejka.map((k, i) => `<li><span><b>${k.list ? "List do Claude'a" : esc(k.n)}</b><small>${postep(o, k, i)}</small></span><button type="button" class="b3" data-a="wycofaj" data-i="${i}">Wycofaj</button>${!i && !k.list ? `<i style="--f:${k.ile / 100}"></i>` : ''}</li>`).join('')}</ul>` : '';
  function czekaRzad() {
    if (!czeka.length) return ''; const typy = [...new Set(czeka.map((s) => s.typ))], co = typy.map((t) => { const n = czeka.filter((s) => s.typ === t).length; return n > 1 ? ile(n, RODZAJE[t].nazwa) : RODZAJE[t].nazwa[0]; });
    return `<button type="button" class="czekaRzad" data-a="czeka"><span><b>Czeka na Ciebie</b><small>${co.length > 3 ? ile(czeka.length, ['sprawa', 'sprawy', 'spraw']) : co.join(', ').replace(/, ([^,]*)$/, ' i $1')}</small></span>${[...new Set(czeka.map((s) => s.kod))].slice(0, 3).map((k) => wyc(k, 30)).join('')}${DALEJ}</button>`;
  }
  const opcje = (ktora, przed) => rozmowy.map((r) => `<option value="${r}" ${ktora === r ? 'selected' : ''}>${przed}${r}</option>`).join('');

  // ---------- ekrany ----------
  const WID = {
    wtyczka: () => `<div class="srodek"><span class="duzaIkona" data-ikona="112" aria-hidden="true"></span>${wtyczka === 'brak'
      ? '<h2>Nie widzę Claude Code</h2><p>Zainstaluj go i zaloguj się, a potem sprawdź jeszcze raz. Pliki możesz wysyłać już teraz.</p><div class="rzad"><button type="button" class="b1" data-a="szukaj">Sprawdź jeszcze raz</button><button type="button" class="b2" data-a="start">Później</button></div>'
      : "<h2>Dodać Przesmyk do&nbsp;Claude&nbsp;Code?</h2><p>Dzięki wtyczce Twój Claude wyśle list i odbierze odpowiedź. Odłączysz ją w menu.</p><div class=\"rzad\"><button type=\"button\" class=\"b1\" data-a=\"dodaj\">Dodaj</button><button type=\"button\" class=\"b2\" data-a=\"start\">Później</button></div>"}</div>`,
    glowny: () => `${pauza ? baner('Wszystkie połączenia wstrzymane.', 'stopka', 'Wznów') : !siec ? baner('Brak internetu. Połączę się, gdy wróci.') : wtyczka !== 'jest' ? baner('Claude nie zna jeszcze Przesmyku.', 'wtyczka', 'Dodaj') : ''}${czekaRzad()}
      <section class="moj"><div class="mojkod">${wyc(JA, 76)}<div><h2>Twój kod</h2><p class="kod">Miedziany Borsuk <span class="cyfry">4827</span></p></div></div>
        <button type="button" class="b2" data-a="kopiuj">Kopiuj kod</button></section>
      <form class="polacz" autocomplete="off"><label for="oKod">Wpisz kod drugiej osoby</label>
        <div class="pole"><span class="znakPola"></span><input id="oKod" placeholder="na przykład Nocna Wydra 1193" value="${esc(wpis)}" spellcheck="false" autocapitalize="words"><button type="submit" class="b1" ${pauza || !siec ? 'disabled' : ''}>Połącz</button></div>
        <div class="podp" aria-live="polite"></div></form>
      <section class="lista"><h2>Znajomi</h2>${ludzie.map((o, i) => `<button type="button" class="wiersz ${lacznosc(o) === 'połączono' ? '' : 'nie'}" data-a="osoba" data-i="${i}">${wyc(o.kod, 38)}<span><b>${esc(o.imie)}</b><small>${esc(o.kod)}</small></span><em>${lacznosc(o)}<small>${dopisek(o)}</small></em></button>`).join('') || '<p class="pusto">Jeszcze nikogo. Wyślij komuś swój kod albo wpisz powyżej jego.</p>'}</section>
      <footer>${rozmowy.length ? `<label for="oRoz">Nowe listy trafiają do</label><select id="oRoz">${opcje(dokad, 'rozmowy ')}<option value="" ${dokad ? '' : 'selected'}>mnie</option></select>` : '<span>Żadna rozmowa z Claude\'em nie jest otwarta.</span>'}</footer>`,
    czeka: () => `${wroc('Znajomi')}<h2 class="duzy">Czeka na Ciebie</h2>
      <section class="lista sprawy">${czeka.map((s, i) => `<button type="button" class="wiersz" data-a="sprawa" data-i="${i}">${wyc(s.kod, 38)}<span><b class="dwa"><i>${esc(znajomy(s.kod).imie)}</i>, ${RODZAJE[s.typ].nazwa[0]}</b><small>${esc(s.tekst)}</small></span><em>${s.o}</em></button>`).join('')}</section>`,
    list: () => { const s = czeka[sprawa], R = RODZAJE[s.typ], gdzie = s.dokad ?? dokad; return `${czeka.length > 1 ? wroc('Czeka na Ciebie', 'czeka') : wroc('Znajomi')}
      <section class="kto maly">${wyc(s.kod, 46)}<div>${kto(znajomy(s.kod).imie)}<p>${R.co}</p></div><time>${s.o}</time></section>
      <div class="arkusz"><p>${esc(s.tekst)}</p>${s.pod ? `<small>${esc(s.pod)}</small>` : ''}</div>
      ${odpisuje !== null ? `<form class="odpis"><label for="oOdp">Twoja odpowiedź</label><textarea id="oOdp" rows="4" required>${esc(odpisuje)}</textarea><div class="rzad"><button type="submit" class="b1">Wyślij odpowiedź</button><button type="button" class="b2" data-a="nieodpisuj">Wróć</button></div></form>` : `
      <div class="decyzja">${!R.odpisz ? '' : rozmowy.length ? `<p class="strona"><label for="oDo">Odpowie rozmowa</label><select id="oDo">${opcje(gdzie || rozmowy[0], '')}</select></p><small>Ta rozmowa widzi cały folder ${esc(ROZMOWY[gdzie || rozmowy[0]])}.</small>` : "<small>Żadna rozmowa z Claude'em nie jest otwarta. Otwórz ją albo odpisz po swojemu, pytanie poczeka.</small>"}
        <button type="button" class="b1" data-a="tak" ${R.odpisz && !rozmowy.length ? 'disabled' : ''}>${R.tak}</button><div class="rzad">${R.odpisz ? '<button type="button" class="b2" data-a="odpisz">Odpisz</button>' : ''}<button type="button" class="b2" data-a="nie">${R.nie}</button></div></div>`}`; },
    puka: () => `<div class="srodek"><div class="pukanie">${wyc(nowy.kod, 116)}</div><h2>${esc(nowy.kod)}</h2><p>Czekam, aż druga osoba otworzy.</p><button type="button" class="b2" data-a="start">Przerwij</button></div>`,
    parowanie: () => `<div class="srodek para"><h2>Porównajcie środkowy znak i trzy słowa</h2><p>Zadzwoń do tej osoby. Duża wycinanka i słowa mają być takie same na obu ekranach.</p>
      <div class="zszycie">${wyc(JA, 54)}<i></i>${wyc(wspolny, 148, 'wsp')}<i></i>${wyc(nowy.kod, 54)}</div>
      <p class="slowa">${Znaki.slowa(wspolny).join(', ')}</p>
      <div class="rzad"><button type="button" class="b1" data-a="tosamo">Zgadza się</button><button type="button" class="b2" data-a="inne">Coś się różni</button></div></div>`,
    stop: () => { const [n, t, ...g] = POWODY[powod]; return `<div class="srodek">${wyc(powod === 'usun' ? ludzie[osoba].kod : nowy.kod, 84, powod === 'usun' ? '' : 'szary')}<h2>${n}</h2><p>${t}</p><div class="rzad">${g.map(([a, b], i) => `<button type="button" class="${i ? 'b2' : 'b1'}" data-a="${a}">${b}</button>`).join('')}</div></div>`; },
    imie: () => `<form class="srodek imie">${wyc(nowy.kod, 84)}<h2><label for="oImie">Jak zapisać ten kontakt?</label></h2><p>Tak będziesz widzieć tę osobę u siebie.</p><input id="oImie" value="${esc(nowy.imie)}" maxlength="40" required><div class="tenSam"></div><div class="rzad"><button type="submit" class="b1">Dalej</button><button type="button" class="b2" data-a="start">Przerwij</button></div></form>`,
    tryb: () => `<form class="zgoda"><p class="kogo">${wyc(nowy.kod, 30)}<b>${esc(nowy.imie)}</b></p><h2>Co zrobić, gdy przyjdzie pytanie?</h2>
      ${TRYBY.map(([k, n, o]) => `<label class="wybor"><input type="radio" name="oTryb" value="${k}" ${nowy.tryb === k ? 'checked' : ''}><span><b>${n}</b><small>${o}</small></span></label>`).join('')}
      ${nowy.tryb === 'sam' ? `<div class="folderek">${folder(nowy)}</div>` : ''}
      <button type="submit" class="b1" ${nowy.tryb === 'sam' && !nowy.folder ? 'disabled' : ''}>${nowy.tryb === 'sam' ? 'Włącz automatyczne odpowiedzi' : 'Gotowe'}</button></form>`,
    osoba: () => { const o = ludzie[osoba], l = lacznosc(o); return `${wroc('Znajomi')}
      <section class="kto">${wyc(o.kod, 76)}<div>${kto(o.imie)}<p>${esc(o.kod)}</p><p class="stan"><span class="${l === 'połączono' ? 'ok' : ''}">${DUZA(l)}</span>${stoi(o) ? '' : '<button type="button" class="b3" data-a="zamknij" aria-label="Wstrzymaj połączenie">Wstrzymaj</button>'}</p></div></section>
      ${pauza ? baner('Wszystkie połączenia wstrzymane.', 'stopka', 'Wznów') : o.stop ? baner('Nic nie wejdzie ani nie wyjdzie.', 'zamknij', 'Wznów') : ''}
      <section class="pliki"><div><button type="button" class="b1" data-a="plik" ${stoi(o) ? 'disabled' : ''}>Wyślij plik</button><span>${stoi(o) ? 'gdy wznowisz połączenie' : l === 'połączono' ? 'albo upuść go na to okno' : 'poleci, gdy ta osoba wróci'}</span></div>${kolejka(o)}</section>
      <fieldset class="zgody"><legend>Gdy przyjdzie pytanie</legend>${TRYBY.map(([k, n]) => `<label><input type="radio" name="oTryb2" value="${k}" ${o.tryb === k ? 'checked' : ''}>${n}</label>`).join('')}${o.tryb === 'sam' ? `<div class="folderek">${folder(o)}${o.folder ? '' : '<p>Dopóki go nie wybierzesz, pytania czekają na Ciebie.</p>'}</div>` : ''}</fieldset>
      <label class="przel"><input type="checkbox" role="switch" data-a="czyta" ${o.czyta ? 'checked' : ''}><span>Mój Claude od razu czyta odpowiedzi<small>Gdy wyłączone, czekają na Twoją zgodę</small></span></label>
      <label class="przel"><input type="checkbox" role="switch" data-a="wpuszcza" ${o.wpuszcza ? 'checked' : ''}><span>Pliki wchodzą bez pytania<small>Do 5 GB na dobę, większe czekają na zgodę</small></span></label>
      <details ${rozwin ? 'open' : ''}><summary>Więcej</summary><div>
        <p class="strona"><label for="oStr">Przejście otwiera się</label><select id="oStr"><option value="p" ${o.strona !== 'l' ? 'selected' : ''}>z prawej strony</option><option value="l" ${o.strona === 'l' ? 'selected' : ''}>z lewej strony</option></select></p>
        ${l === 'połączono' ? '<p>Prosto między komputerami, 18 ms w obie strony. Wysyłanie do 37 MB/s, tyle daje Twoje łącze.</p>' : ''}
        <button type="button" class="b3" data-a="usun">Usuń kontakt</button></div></details>`; },
  };

  // Rama i pasek okna stoją, wymienia się tylko środek: dalej wjeżdża z prawej, wstecz z lewej
  const KOLEJ = { wtyczka: -1, glowny: 0, puka: 1, osoba: 1, czeka: 1, list: 2, parowanie: 2, stop: 3, imie: 3, tryb: 4 }, spokojnie = matchMedia('(prefers-reduced-motion: reduce)');
  function zmien(n) {
    clearTimeout(czas); pisze++; pisany = ''; // co miało się stać na poprzednim ekranie, już się nie stanie
    const stara = el.querySelector('.tresc:not(.schodzi)'), kier = Math.sign((KOLEJ[n] ?? 0) - (KOLEJ[w] ?? 0)), inny = stara && kier && !spokojnie.matches && !el.classList.contains('schowane'); w = n; rysuj(); if (!inny) return;
    const nowa = el.querySelector('.tresc'); stara.inert = true; stara.setAttribute('aria-hidden', 'true'); stara.classList.add('schodzi'); stara.querySelectorAll('[id], [name]').forEach((e) => { e.removeAttribute('id'); e.removeAttribute('name'); }); nowa.after(stara);
    stara.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: `translateX(${-8 * kier}px)` }], { duration: 110, easing: 'cubic-bezier(.4, 0, .2, 1)', fill: 'forwards' }).finished.then(() => stara.remove(), () => stara.remove());
    nowa.animate([{ opacity: 0, transform: `translateX(${14 * kier}px)` }, { opacity: 1, transform: 'none' }], { duration: 230, delay: 50, easing: 'cubic-bezier(.22, 1, .36, 1)', fill: 'backwards' });
  }
  // Kod ze strony wpisuje się w okno litera po literze i od razu puka
  function wpisz(k) {
    od('glowny'); pokaz(true); const i = el.querySelector('#oKod'), nr = ++pisze; pisany = k; let n = spokojnie.matches ? k.length - 1 : 0;
    const f = () => { if (nr !== pisze || !i.isConnected) return; wpis = i.value = k.slice(0, ++n); pole(); czas = setTimeout(n < k.length ? f : wyslij, n < k.length ? (k[n - 1] === ' ' ? 90 : 38) : 420); }; czas = setTimeout(f, spokojnie.matches ? 0 : 160);
  }

  function rysuj() {
    const byla = el.querySelector('.tresc:not(.schodzi)'), y = byla && byla.classList.contains('w-' + w) ? byla.scrollTop : 0;
    el.innerHTML = `<header class="pasek"><span class="mini" aria-hidden="true"></span><b>Przesmyk</b><p class="info" role="status"></p><span class="mm"><button type="button" class="tyt" data-a="menu" aria-label="Menu" aria-expanded="false">${KROPKI}</button></span><button type="button" class="tyt" data-a="ukryj" aria-label="Schowaj okno">${X}</button></header><div class="tresc w-${w}">${WID[w]()}</div>`;
    Ikona.wstaw(el.querySelector('.mini'), 20); el.querySelectorAll('[data-ikona]').forEach((e) => Ikona.wstaw(e, +e.dataset.ikona)); znaki(el); if (w === 'glowny') pole(); if (w === 'imie') imiona(); if (y) el.querySelector('.tresc').scrollTop = y;
    document.querySelectorAll('[data-okno]').forEach((b) => b.classList.toggle('czeka', czeka.length > 0));
    el.dispatchEvent(new CustomEvent('ekran', { detail: { w: w !== 'stop' || powod === 'rozne' ? w : powod === 'usun' ? 'osoba' : 'puka', polaczeni: ludzie.length > 1 } }));
  }
  function znaki(gdzie) { const g = Math.min(3, devicePixelRatio || 1); gdzie.querySelectorAll('[data-znak]').forEach((s) => { const px = +s.dataset.px, c = Znaki.plotno(s.dataset.znak, px, g); c.style.width = c.style.height = px + 'px'; s.style.width = s.style.height = px + 'px'; s.replaceChildren(c); }); }
  // Krótki komunikat staje na chwilę w miejscu nazwy programu, więc nigdy nie zasłania przycisków
  function info(t) { const i = el.querySelector('.info'); i.textContent = t; i.classList.add('jest'); clearTimeout(info.t); info.t = setTimeout(() => el.querySelector('.info').classList.remove('jest'), 2600); }
  function idz(n) { if (n !== 'osoba') ludzie.forEach((o) => { if (o.tryb === 'sam' && !o.folder) o.tryb = 'ja'; }); menu = false; odpisuje = null; if (n !== 'osoba' && n !== 'stop') rozwin = false; zmien(n); naglowek(); }
  function zwinMenu(fokus) { menu = false; const m = el.querySelector('.menu'), b = el.querySelector('[data-a=menu]'); if (m) m.remove(); if (b) { b.setAttribute('aria-expanded', 'false'); if (fokus) b.focus(); } }
  async function kopiuj(b) { let t = 'Skopiowano'; try { await navigator.clipboard.writeText(JA); } catch { t = 'Nie udało się skopiować'; } if (!b.isConnected) return; b.textContent = t; clearTimeout(kopiuj.t); kopiuj.t = setTimeout(() => { b.textContent = 'Kopiuj kod'; }, 1800); }
  const wybrany = () => w === 'tryb' ? nowy : ludzie[osoba];
  const pukaj = () => { idz('puka'); czas = setTimeout(() => idz('parowanie'), 1500); };
  // Po decyzji sprawa znika, a Ty wracasz do następnych albo na początek
  function zalatw(t) { czeka = czeka.filter((s, i) => i !== sprawa); sprawa = 0; idz(czeka.length ? 'czeka' : 'glowny'); info(t); }
  const naglowek = () => { const h = el.querySelector('.tresc h2'); if (h) { h.tabIndex = -1; h.focus({ preventScroll: true }); } };
  const przerysuj = (co) => { rysuj(); const e = el.querySelector(co); if (e && !e.disabled) e.focus(); else naglowek(); };

  // Pole z kodem: podpowiedzi w dobrym rodzaju, a gdy kod jest cały, pojawia się jego wycinanka
  const zaproszenie = (t) => /^[a-z2-7]{50,}$/i.test(t.replace(/\s/g, '')); // pełne zaproszenie to sam klucz, więc kod wychodzi z niego
  function cyfr() { const cz = wpis.trim().split(/\s+/); return !Znaki.pelny(wpis) && cz.length > 1 && Znaki.podpowiedz(cz.slice(0, 2).join(' ')).length === 1 ? Math.max(0, 4 - (cz[2] || '').replace(/\D/g, '').length) : 0; }
  function pole() {
    const p = el.querySelector('.podp'), z = el.querySelector('.znakPola'), pelny = zaproszenie(wpis) ? KACPER : Znaki.pelny(wpis);
    z.innerHTML = pelny ? wyc(pelny, 26) : ''; if (pelny) znaki(z); z.classList.toggle('jest', !!pelny);
    if (blad) { p.innerHTML = `<p class="blad">${blad}</p>`; return; }
    const l = pelny ? [] : Znaki.podpowiedz(wpis); if (l.length) { p.innerHTML = l.map((x) => `<button type="button" data-a="podp" data-t="${esc(x)}">${esc(x.trim())}</button>`).join(''); return; }
    const n = cyfr(); p.innerHTML = n ? `<p>Jeszcze ${['', 'jedna cyfra', 'dwie cyfry', 'trzy cyfry', 'cztery cyfry'][n]}.</p>` : '';
  }
  // To samo imię na innym komputerze: zgody są przywiązane do klucza, więc nie przechodzą same
  function imiona() {
    const t = el.querySelector('#oImie').value.trim().toLowerCase(), o = ludzie.find((x) => x.imie.toLowerCase() === t && x.kod !== nowy.kod), m = el.querySelector('.tenSam'); if (!o) zastap = false;
    if (!o) m.replaceChildren(); else if (!m.firstChild) m.innerHTML = `<p>Masz już taki kontakt: ${esc(o.kod)}.</p>${[['1', 'To ta sama osoba, inny komputer', 'Stary kontakt zniknie. Folder i zgody ustawisz od nowa.'], ['', 'To ktoś inny', 'Wpisz imię, z którym się nie pomylisz.']].map(([k, n, s]) => `<label class="wybor"><input type="radio" name="oTenSam" value="${k}" ${zastap === !!k ? 'checked' : ''}><span><b>${n}</b><small>${s}</small></span></label>`).join('')}`;
    el.querySelector('.imie .b1').disabled = !t || (!!o && !zastap);
  }

  const AKC = {
    kopiuj, menu: (b) => { if (menu) { zwinMenu(true); return; } menu = true; b.setAttribute('aria-expanded', 'true'); const p = (a, t, s) => `<button type="button" data-a="${a}">${t}${s ? `<small>${s}</small>` : ''}</button>`;
      b.insertAdjacentHTML('afterend', `<div class="menu">${p('zapro', 'Kopiuj pełne zaproszenie', 'Gdy sam kod nie wystarczy, żeby się znaleźć')}${p('nowi', nowi ? 'Nie przyjmuj nowych znajomych' : 'Przyjmuj nowych znajomych', nowi ? 'Dotychczasowi łączą się jak zwykle' : 'Teraz nikt nowy nie zapuka')}${p('wtyczka', wtyczka === 'jest' ? 'Odłącz od Claude Code' : 'Dodaj do Claude Code')}${p('stopka', `${pauza ? 'Wznów' : 'Wstrzymaj'} wszystkie połączenia`)}${p('zakoncz', 'Zakończ program', 'Po zamknięciu okna dalej odbiera listy')}</div>`); },
    zapro: () => { zwinMenu(true); info('Tu skopiuje się zaproszenie.'); }, zakoncz: () => { zwinMenu(true); info('Tu program się wyłączy.'); },
    nowi: () => { nowi = !nowi; zwinMenu(true); info(nowi ? 'Nowe osoby mogą zapukać.' : 'Nikt nowy nie zapuka.'); },
    wtyczka: () => { zwinMenu(); if (wtyczka === 'jest') { wtyczka = 'pytaj'; idz('glowny'); info('Odłączone od Claude Code.'); } else idz('wtyczka'); }, dodaj: () => { wtyczka = 'jest'; idz('glowny'); info('Dodane do Claude Code.'); }, szukaj: () => { wtyczka = 'pytaj'; idz('wtyczka'); info('Znalezione.'); },
    stopka: () => { pauza = !pauza; menu = false; if (pauza && (w === 'puka' || w === 'parowanie')) zmien('glowny'); else rysuj(); el.querySelector('[data-a=menu]').focus(); info(pauza ? 'Nic nie wejdzie ani nie wyjdzie.' : 'Połączenia wznowione.'); },
    osoba: (b) => { osoba = +b.dataset.i; idz('osoba'); }, start: () => { clearTimeout(czas); idz('glowny'); }, popraw: () => { wpis = nowy.kod; idz('glowny'); const i = el.querySelector('#oKod'); i.focus(); i.select(); }, zapukaj: () => pukaj(),
    podp: (b) => { clearTimeout(czas); pisze++; pisany = ''; blad = ''; wpis = b.dataset.t; const i = el.querySelector('#oKod'); i.value = wpis; pole(); i.focus(); },
    // Lewy ścieg to Twoje potwierdzenie, prawy drugiej osoby
    tosamo: () => { const z = el.querySelector('.zszycie'), r = el.querySelector('.para .rzad'); z.classList.add('moj1'); r.innerHTML = '<p role="status" tabindex="-1">Czekam na potwierdzenie drugiej osoby.</p><button type="button" class="b2" data-a="start">Przerwij</button>'; r.classList.add('czekam'); r.firstChild.focus();
      clearTimeout(czas); czas = setTimeout(() => { z.classList.add('jej'); czas = setTimeout(() => idz('imie'), spokojnie.matches ? 0 : 560); }, spokojnie.matches ? 700 : 1500); },
    inne: () => { powod = 'rozne'; idz('stop'); },
    czeka: () => idz('czeka'), sprawa: (b) => { sprawa = +b.dataset.i; idz('list'); },
    tak: () => { const s = czeka[sprawa]; zalatw({ pytanie: `Pytanie czyta rozmowa ${s.dokad || dokad || rozmowy[0]}.`, odpowiedz: 'Odpowiedź czyta rozmowa Sklep.', plik: 'Odbieram plik.', dosc: 'Mogą napisać kolejne 12 listów.', sprawdz: 'Pytanie wysłane jeszcze raz.', wygasl: 'List czeka na połączenie.' }[s.typ]); },
    nie: () => { zalatw({ pytanie: 'Pytanie odrzucone.', odpowiedz: 'Claude jej nie zobaczy.', plik: 'Plik odrzucony.', dosc: 'Wymiana zakończona.', sprawdz: 'Zostaje, jak było.', wygasl: 'List usunięty.' }[czeka[sprawa].typ]); },
    odpisz: () => { odpisuje = ''; przerysuj('#oOdp'); }, nieodpisuj: () => { odpisuje = null; przerysuj('[data-a=odpisz]'); },
    plik: () => { const o = ludzie[osoba]; o.kolejka.push(PLIK()); przerysuj('[data-a=plik]'); info('Pokaz: ten plik nigdzie nie leci.'); }, wycofaj: (b) => { const o = ludzie[osoba], [k] = o.kolejka.splice(+b.dataset.i, 1); przerysuj('[data-a=plik]'); info(k.list ? 'List wycofany.' : 'Plik wycofany.'); },
    folder: () => { const o = wybrany(); if (o.folder) info('Tu otworzy się wybór folderu.'); else { o.folder = ROZMOWY.Sklep; przerysuj('[data-a=folder]'); } },
    czyta: (b) => { ludzie[osoba].czyta = b.checked; }, wpuszcza: (b) => { ludzie[osoba].wpuszcza = b.checked; },
    zamknij: () => { const o = ludzie[osoba]; o.stop = !o.stop; idz('osoba'); info(o.stop ? 'Połączenie wstrzymane.' : 'Połączenie wznowione.'); },
    usun: () => { powod = 'usun'; idz('stop'); }, zostaw: () => idz('osoba'), usunTak: () => { const [o] = ludzie.splice(osoba, 1); czeka = czeka.filter((s) => s.kod !== o.kod); osoba = 0; idz('glowny'); info('Kontakt usunięty.'); },
    ukryj: () => pokaz(false),
  };
  function pokaz(tak) { el.classList.toggle('schowane', !tak); document.querySelectorAll('[data-okno]').forEach((b) => b.setAttribute('aria-expanded', String(tak))); }

  function wyslij() {
    if (w === 'glowny') {
      if (pisany) wpis = pisany; const k = zaproszenie(wpis) ? KACPER : Znaki.pelny(wpis), n = cyfr();
      blad = n ? `Brakuje ${['', 'jednej cyfry', 'dwóch cyfr', 'trzech cyfr', 'czterech cyfr'][n]}.` : !k ? 'Kod to dwa słowa i cztery cyfry, na przykład Nocna Wydra 1193.' : k === JA ? 'To Twój własny kod. Wpisz kod drugiej osoby.' : ''; if (blad) { pole(); return; }
      const i = ludzie.findIndex((o) => o.kod === k); if (i >= 0) { osoba = i; idz('osoba'); return; }
      nowy = { kod: k, imie: k === KACPER ? 'Kacper' : k.replace(/ \d+$/, ''), tryb: 'ja', folder: '' }; wspolny = JA + '|' + k + '|1'; pukaj();
    } else if (w === 'imie') { nowy.imie = el.querySelector('#oImie').value.trim() || nowy.imie; idz('tryb'); }
    else if (w === 'tryb') { if (zastap) ludzie = ludzie.filter((o) => o.imie.toLowerCase() !== nowy.imie.toLowerCase()); zastap = false; ludzie.unshift(kontakt(nowy)); wpis = ''; idz('glowny'); info('Połączono.'); }
    else if (w === 'list') zalatw('Odpowiedź wysłana.');
  }
  // Udawane wysyłanie w tempie z prób, 37 MB/s
  function tyk() {
    ludzie.forEach((o, nr) => {
      const k = o.kolejka[0]; if (!k || k.list || lacznosc(o) !== 'połączono') return; k.ile += 50 * 37 / k.mb; const widac = w === 'osoba' && osoba === nr;
      if (k.ile < 100) { const l = widac && el.querySelector('.tresc:not(.schodzi) .kolejka li'); if (l) { l.querySelector('small').textContent = postep(o, k, 0); l.querySelector('i').style.setProperty('--f', k.ile / 100); } return; }
      o.kolejka.shift(); if (!widac) return; const s = el.querySelector('.tresc:not(.schodzi) .kolejka'), mial = s.contains(document.activeElement); s.outerHTML = kolejka(o); if (mial) el.querySelector('[data-a=plik]').focus(); info('Plik doszedł.');
    });
  }
  function start(gdzie) {
    el = gdzie;
    el.addEventListener('click', (e) => { const b = e.target.closest('[data-a]'); if (b) AKC[b.dataset.a](b); });
    el.addEventListener('submit', (e) => { e.preventDefault(); wyslij(); });
    el.addEventListener('dragover', (e) => e.preventDefault());
    el.addEventListener('drop', (e) => { e.preventDefault(); if (w === 'osoba' && !stoi(ludzie[osoba])) AKC.plik(); });
    el.addEventListener('toggle', (e) => { if (e.target.matches('details')) rozwin = e.target.open; }, true);
    el.addEventListener('input', (e) => {
      const t = e.target; if (t.id === 'oKod') { clearTimeout(czas); pisze++; pisany = ''; wpis = t.value; blad = ''; pole(); }
      if (t.id === 'oStr') ludzie[osoba].strona = t.value; if (t.id === 'oRoz') dokad = t.value; if (t.id === 'oOdp') odpisuje = t.value;
      if (t.id === 'oDo') { czeka[sprawa] = { ...czeka[sprawa], dokad: t.value }; przerysuj('#oDo'); }
      if (t.id === 'oImie') { nowy.imie = t.value; imiona(); } if (t.name === 'oTenSam') { zastap = !!t.value; imiona(); if (!zastap) el.querySelector('#oImie').select(); }
      if (t.name === 'oTryb' || t.name === 'oTryb2') { wybrany().tryb = t.value; przerysuj(`[name=${t.name}][value=${t.value}]`); }
    });
    document.addEventListener('click', (e) => { if (menu && !e.target.closest('.menu, [data-a=menu]')) zwinMenu(false); });
    el.addEventListener('keydown', (e) => { if (e.key === 'Escape' && menu) zwinMenu(true); });
    document.querySelectorAll('[data-okno]').forEach((b) => b.addEventListener('click', () => pokaz(el.classList.contains('schowane'))));
    od(); pokaz(true); setInterval(tyk, 500);
    // Po podmianie strony na nowszą wersję okno wraca tam, gdzie było
    const hot = window.claude && window.claude.hot; if (!hot) return;
    const wroc2 = (d) => { if (!d || !d.ludzie || !d.ludzie.every((o) => o.kolejka) || !d.rozmowy) return; ({ w, wpis, osoba, nowy, ludzie, pauza, wspolny, siec, nowi, wtyczka, dokad, rozmowy, czeka, sprawa, odpisuje, powod, zastap } = d); if (w === 'puka') w = 'parowanie'; rysuj(); };
    if (hot.snapshot) hot.snapshot(() => ({ w, wpis, osoba, nowy, ludzie, pauza, wspolny, siec, nowi, wtyczka, dokad, rozmowy, czeka, sprawa, odpisuje, powod, zastap }));
    if (hot.ready) hot.ready(wroc2); else wroc2(hot.data);
  }
  return { start, od: (v) => { pisze++; od(v); pokaz(true); }, wpisz, pokaz, wyc, znaki };
})();
