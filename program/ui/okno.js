// Główne okno. Rysuje stan, który przyszedł z programu, i oddaje polecenia. Samo niczego nie liczy i niczego nie zapisuje.
// Napisy unikają odmiany imion i rodzaju, bo imię wpisuje użytkownik.
'use strict';
(() => {
  const { invoke } = window.__TAURI__.core, { listen } = window.__TAURI__.event;

  // ---------- napisy ----------
  // Każda wstawka do `h` staje się zwykłym tekstem. Wyjątek to kawałki, które same powstały przez `h`.
  // Dzięki temu imię, kod ani treść listu od drugiej osoby nigdy nie wejdą jako kod strony.
  class Html { constructor(t) { this.t = t; } }
  const ZAMIANY = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
  const tekst = (x) => x instanceof Html ? x.t : Array.isArray(x) ? x.map(tekst).join('') : x == null || x === false ? '' : String(x).replace(/[&<>"']/g, (c) => ZAMIANY[c]);
  const h = (cz, ...w) => new Html(cz.reduce((a, c, i) => a + tekst(w[i - 1]) + c));

  const DUZA = (s) => s.charAt(0).toUpperCase() + s.slice(1);
  const odmien = (n, [jeden, kilka, wiele]) => n === 1 ? jeden : n % 10 > 1 && n % 10 < 5 && (n % 100 < 10 || n % 100 > 20) ? kilka : wiele;
  const ile = (n, formy) => `${n} ${odmien(n, formy)}`;
  const liczba = (n) => String(+n.toFixed(n < 10 ? 2 : n < 100 ? 1 : 0)).replace('.', ',');
  function rozmiar(b) {
    for (const [d, j] of [[1e9, 'GB'], [1e6, 'MB'], [1e3, 'KB']]) if (b >= d) return `${liczba(b / d)} ${j}`;
    return ile(b, ['bajt', 'bajty', 'bajtów']);
  }
  function kiedy(ms) {
    const d = new Date(ms), dzis = new Date(), dni = Math.round((new Date(dzis).setHours(0, 0, 0, 0) - new Date(d).setHours(0, 0, 0, 0)) / 864e5);
    if (dni <= 0) return d.toLocaleTimeString('pl-PL', { hour: '2-digit', minute: '2-digit' });
    return dni === 1 ? 'wczoraj' : d.toLocaleDateString('pl-PL', { day: 'numeric', month: 'numeric' });
  }
  const zaIle = (s) => s < 90 ? `${Math.max(1, s)} s` : s < 5400 ? `${Math.round(s / 60)} min` : `${liczba(Math.round(s / 360) / 10)} godz.`;

  const strzalka = (d) => h`<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="${d}" stroke="currentColor" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
  const WSTECZ = strzalka('M10 3 5 8l5 5'), DALEJ = strzalka('m6 3 5 5-5 5');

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
    wyslac: { nazwa: ['zgoda na wysłanie', 'zgody na wysłanie', 'zgód na wysłanie'], co: 'Twój Claude chce to wysłać', tak: 'Wyślij', nie: 'Nie wysyłaj' },
    bez_pliku: { nazwa: ['pytanie bez pliku', 'pytania bez pliku', 'pytań bez pliku'], co: 'plik do pytania nie został przyjęty', tak: 'Wyślij bez pliku', nie: 'Wycofaj pytanie' },
    pukanie: { nazwa: ['pukanie', 'pukania', 'pukań'], co: 'zna Twój kod i puka', tak: 'Otwórz', nie: 'Nie teraz' },
  };
  // „Nie teraz” i brak reakcji wyglądają tak samo, żeby obcy niczego się nie dowiedział
  const POWODY = {
    rozne: ['Połączenie przerwane', 'Znaki lub słowa się różniły. Sprawdźcie przez telefon, czy wpisaliście właściwy kod.', ['przerwij', 'Wróć']],
    zerwane: ['Połączenie się urwało', 'Komputery straciły się z oczu w trakcie porównywania. Spróbujcie jeszcze raz.', ['zapukaj', 'Zapukaj jeszcze raz'], ['przerwij', 'Wróć']],
    niema: ['Nie widzę tego komputera', 'Druga osoba musi mieć włączony Przesmyk i internet. Sprawdź też kod. Jeśli jest dobry, poproś o pełne zaproszenie i wklej je zamiast kodu.', ['popraw', 'Popraw kod']],
    cisza: ['Nikt nie otworzył', 'Pukanie trwa minutę. Zadzwońcie do siebie i spróbuj jeszcze raz.', ['zapukaj', 'Zapukaj jeszcze raz'], ['przerwij', 'Wróć']],
    limit: ['Na razie dość pukania', 'Trzy próby na 10 minut to granica. Potem możesz zapukać znowu.', ['przerwij', 'Wróć']],
  };
  const LACZNOSC = { polaczono: 'połączono', poza: 'poza zasięgiem', wstrzymano: 'wstrzymano' };
  const CYFRY = [['', 'jedna cyfra', 'dwie cyfry', 'trzy cyfry', 'cztery cyfry'], ['', 'jednej cyfry', 'dwóch cyfr', 'trzech cyfr', 'czterech cyfr']];

  // ---------- co pamięta samo okno ----------
  const el = document.getElementById('okno'), spokojnie = matchMedia('(prefers-reduced-motion: reduce)');
  let S = null; // ostatni stan z programu
  let w = '', osoba = null, sprawa = null; // gdzie jesteśmy
  let wpis = '', podp = null, blad = ''; // pole z kodem
  let imie = null, zastap = false, tryb = null; // pierwsze spotkanie
  let odpisuje = null, uwaga = '', skopiowany = false, naPewno = false, rozwin = false, menu = false, czasKopii = 0, czasInfo = 0;
  let cel = null; // osoba, nad którą ktoś trzyma pliki
  let bezSieci = false, czasSieci = 0; // zaraz po starcie i po uśpieniu sieć wraca w kilka sekund, więc nie straszymy od razu

  const ten = () => S.ludzie.find((o) => o.id === osoba), ta = () => S.czeka.find((s) => s.id === sprawa);
  const rozmowa = (id) => S.rozmowy.find((r) => r.id === id);

  // ---------- kawałki, które się powtarzają ----------
  const wyc = (kod, px, kl = '') => h`<span class="wyc ${kl}" data-znak="${kod}" data-px="${px}" aria-hidden="true"></span>`;
  const kto = (n) => h`<h2 class="${n.length > 15 ? 'dlugi' : ''}">${n}</h2>`;
  // Kto dopiero puka, nie ma jeszcze ani imienia, ani kodu, więc nie wolno pokazać niczyjej wycinanki
  const czyj = (s) => s.imie || s.kod || 'Ktoś nowy';
  const znakSprawy = (s, px) => s.kod ? wyc(s.kod, px) : h`<span class="wyc" data-ikona="${px}" aria-hidden="true"></span>`;
  const wroc = (t, a = 'start') => h`<button type="button" class="wroc" data-a="${a}">${WSTECZ}${t}</button>`;
  const baner = (t, a, n) => h`<p class="baner"><span>${t}</span>${a && h`<button type="button" class="b3" data-a="${a}">${n}</button>`}</p>`;
  const klopot = (k) => k && h`<p class="baner"><span>${k.tekst}</span>${k.przycisk && h`<button type="button" class="b3" data-a="klopot" data-id="${k.id}">${k.przycisk}</button>`}</p>`;
  const wybor = (nazwa, k, jest, n, o) => h`<label class="wybor"><input type="radio" name="${nazwa}" value="${k}" ${jest ? 'checked' : ''}><span><b>${n}</b><small>${o}</small></span></label>`;
  const przel = (a, jest, n, o) => h`<label class="przel"><input type="checkbox" role="switch" data-a="${a}" ${jest ? 'checked' : ''}><span>${n}<small>${o}</small></span></label>`;
  const opcja = (v, t, jest) => h`<option value="${v}" ${jest ? 'selected' : ''}>${t}</option>`;
  // Ostrzeżenie chodzi razem z folderem, więc jest i przy pierwszym spotkaniu, i w ustawieniach znajomego
  const folder = (f) => f ? h`<p class="folder"><span>Claude widzi <b>${f}</b></span><button type="button" class="b3" data-a="folder">Zmień</button></p><p class="uwaga">Wszystko z tego folderu może trafić do tej osoby, w najgorszym razie także adres e-mail Twojego konta Claude. Nie trzymaj tam haseł.</p>` : h`<button type="button" class="b2" data-a="folder">Wybierz folder</button>`;

  function dopisek(o) { // co jest w drodze do tej osoby
    const n = o.kolejka.length, l = o.kolejka.filter((k) => k.co === 'list').length;
    if (!n) return '';
    if (o.kolejka.some((k) => k.stan === 'leci')) return o.kolejka.some((k) => k.stan === 'leci' && k.kierunek === 'do') ? 'wysyłam plik' : 'odbieram plik';
    return ile(n, l === n ? ['list czeka', 'listy czekają', 'listów czeka'] : l ? ['przesyłka czeka', 'przesyłki czekają', 'przesyłek czeka'] : ['plik czeka', 'pliki czekają', 'plików czeka']);
  }
  function postep(k) {
    const r = k.co === 'plik' ? rozmiar(k.bajty) + ', ' : '';
    switch (k.stan) {
      case 'czeka_na_osobe': return k.co === 'list' ? `czeka na połączenie, napisany ${kiedy(k.kiedy).includes(':') ? 'o ' : ''}${kiedy(k.kiedy)}` : `${r}poleci po połączeniu`;
      case 'czeka_na_droge': return `${r}czeka na bezpośrednie połączenie`;
      case 'czeka_na_zgode': return `${r}czeka na zgodę drugiej osoby`;
      case 'w_kolejce': return `${r}następny w kolejce`;
      case 'sprawdza': return `${r}sprawdzam, czy dotarł cały`;
      case 'brak_miejsca': return `${r}druga osoba nie ma na to miejsca`;
      default: return [`${Math.floor(100 * k.zrobione / Math.max(1, k.bajty))}%`, k.mb_s && `${liczba(k.mb_s)} MB/s`, k.zostalo_s != null && `jeszcze ${zaIle(k.zostalo_s)}`].filter(Boolean).join(', ');
    }
  }
  const kolejka = (o) => o.kolejka.length > 0 && h`<ul class="kolejka">${o.kolejka.map((k) => h`<li data-id="${JSON.stringify(k.nr)}"><span><b>${k.co === 'list' ? "List do Claude'a" : k.nazwa}</b><small>${postep(k)}</small></span>${k.kierunek === 'do' && h`<button type="button" class="b3" data-a="wycofaj" data-nr="${JSON.stringify(k.nr)}">Wycofaj</button>`}${k.stan === 'leci' && h`<i data-f="${k.zrobione / Math.max(1, k.bajty)}"></i>`}</li>`)}</ul>`;

  const stoiBezDrogi = (o) => o.kolejka.some((k) => k.stan === 'czeka_na_droge');

  function czekaRzad() {
    if (!S.czeka.length) return '';
    const typy = [...new Set(S.czeka.map((s) => s.typ))], co = typy.map((t) => { const n = S.czeka.filter((s) => s.typ === t).length; return n > 1 ? ile(n, RODZAJE[t].nazwa) : RODZAJE[t].nazwa[0]; });
    return h`<button type="button" class="czekaRzad" data-a="czeka"><span><b>Czeka na Ciebie</b><small>${co.length > 3 ? ile(S.czeka.length, ['sprawa', 'sprawy', 'spraw']) : co.join(', ').replace(/, ([^,]*)$/, ' i $1')}</small></span>${[...new Set(S.czeka.map((s) => s.kod).filter(Boolean))].slice(0, 3).map((k) => wyc(k, 30))}${DALEJ}</button>`;
  }
  function klopoty() {
    if (S.pauza) return baner('Wszystkie połączenia wstrzymane.', 'pauza', 'Wznów');
    if (bezSieci) return baner('Brak internetu. Połączę się, gdy wróci.');
    const k = S.klopot || S.ludzie.map((o) => o.klopot).find(Boolean);
    if (k) return klopot(k);
    return S.wtyczka !== 'jest' && baner(S.wtyczka === 'trwa' ? 'Rozmawiam z Claude Code.' : 'Claude nie zna jeszcze Przesmyku.', S.wtyczka !== 'trwa' && 'wtyczka', 'Dodaj');
  }
  function pole() { // to, co pod polem z kodem
    if (blad) return h`<p class="blad">${blad}</p>`;
    if (!podp || !wpis.trim() || podp.pelny) return '';
    if (podp.zaproszenie) return h`<p>To pełne zaproszenie. Możesz łączyć.</p>`;
    if (podp.propozycje.length) return podp.propozycje.slice(0, 4).map((x) => h`<button type="button" data-a="podp" data-t="${x}">${x.trim()}</button>`);
    return podp.brakuje_cyfr > 0 && h`<p>Jeszcze ${CYFRY[0][podp.brakuje_cyfr]}.</p>`;
  }

  // ---------- ekrany ----------
  const WID = {
    wtyczka: () => h`<div class="srodek"><span class="duzaIkona" data-ikona="112" aria-hidden="true"></span>${S.wtyczka === 'brak'
      ? h`<h2>Nie widzę Claude Code</h2><p>Zainstaluj go i zaloguj się, a potem sprawdź jeszcze raz.</p><div class="rzad"><button type="button" class="b1" data-a="szukaj">Sprawdź jeszcze raz</button><button type="button" class="b2" data-a="start">Później</button></div>`
      : h`<h2>Dodać Przesmyk do&nbsp;Claude&nbsp;Code?</h2><p>Dzięki wtyczce Twój Claude wyśle list i odbierze odpowiedź. Odłączysz ją w menu.</p><div class="rzad"><button type="button" class="b1" data-a="dodaj" ${S.wtyczka === 'trwa' ? 'disabled' : ''}>${S.wtyczka === 'trwa' ? 'Dodaję' : 'Dodaj'}</button><button type="button" class="b2" data-a="start">Później</button></div>`}</div>`,

    glowny: () => { const [, slowa, cyfry] = S.moj_kod.match(/^(.*) (\d+)$/) || [0, S.moj_kod, '']; return h`${klopoty()}${czekaRzad()}
      <section class="moj"><div class="mojkod">${wyc(S.moj_kod, 76)}<div><h2>Twój kod</h2><p class="kod">${slowa} <span class="cyfry">${cyfry}</span></p></div></div>
        <button type="button" class="b2" data-a="kopiuj">${skopiowany ? 'Skopiowano' : 'Kopiuj kod'}</button></section>
      <form class="polacz" autocomplete="off"><label for="oKod">Wpisz kod drugiej osoby</label>
        <div class="pole"><span class="znakPola ${podp?.pelny ? 'jest' : ''}">${podp?.pelny && wyc(podp.pelny, 26)}</span><input id="oKod" placeholder="na przykład Nocna Wydra 1193" value="${wpis}" spellcheck="false" autocapitalize="words"><button type="submit" class="b1" ${S.pauza || bezSieci ? 'disabled' : ''}>Połącz</button></div>
        <div class="podp" aria-live="polite">${pole()}</div></form>
      <section class="lista"><h2>Znajomi</h2>${S.ludzie.length ? S.ludzie.map((o) => h`<button type="button" class="wiersz ${o.lacznosc === 'polaczono' ? '' : 'nie'} ${cel === o.id ? 'cel' : ''}" data-a="osoba" data-id="${o.id}">${wyc(o.kod, 38)}<span><b>${o.imie}</b><small>${o.kod}</small></span><em>${LACZNOSC[o.lacznosc]}<small>${dopisek(o)}</small></em></button>`) : h`<p class="pusto">Jeszcze nikogo. Wyślij komuś swój kod albo wpisz powyżej jego.</p>`}</section>
      <footer>${S.rozmowy.length ? h`<label for="oRoz">Nowe pytania dostaje</label><select id="oRoz">${opcja('ostatnia', 'ostatnia rozmowa', S.dokad.gdzie === 'ostatnia')}${S.rozmowy.map((r) => opcja('r' + r.id, `rozmowa ${r.nazwa}`, S.dokad.gdzie === 'rozmowa' && S.dokad.id === r.id))}${opcja('ja', 'najpierw ja', S.dokad.gdzie === 'ja')}</select>` : h`<span>Żadna rozmowa z Claude'em nie jest otwarta.</span>`}</footer>`; },

    czeka: () => h`${wroc('Znajomi')}<h2 class="duzy">Czeka na Ciebie</h2>
      <section class="lista sprawy">${S.czeka.map((s) => h`<button type="button" class="wiersz" data-a="sprawa" data-id="${s.id}">${znakSprawy(s, 38)}<span><b class="dwa"><i>${czyj(s)}</i>, ${RODZAJE[s.typ].nazwa[0]}</b><small>${s.tekst}</small></span><em>${kiedy(s.kiedy)}</em></button>`)}</section>`,

    sprawa: () => {
      const s = ta(), R = RODZAJE[s.typ], r = rozmowa(s.rozmowa) || S.rozmowy[0];
      const znajomy = S.ludzie.find((x) => x.id === s.osoba);
      const wybor = (jest) => R.odpisz || (s.typ === 'odpowiedz' && !s.rozmowa) ? jest : false;
      const osobny = (s.typ === 'pytanie' || s.typ === 'sprawdz') && znajomy?.tryb === 'sam' && znajomy.folder;
      return h`${S.czeka.length > 1 ? wroc('Czeka na Ciebie', 'czeka') : wroc('Znajomi')}
      <section class="kto maly">${znakSprawy(s, 46)}<div>${kto(czyj(s))}<p>${R.co}</p></div><time>${kiedy(s.kiedy)}</time></section>
      <div class="arkusz"><p>${s.tekst.split('\n').map((l, i) => h`${i > 0 && h`<br>`}${l}`)}</p>${s.zalaczniki.length > 0 && h`<ul class="zalaczniki">${s.zalaczniki.map((z) => h`<li><b>${z.nazwa}</b><span>${rozmiar(z.bajty)}${z.jest ? '' : ', w drodze'}</span></li>`)}</ul>`}${s.pod && h`<small>${s.pod}</small>`}</div>
      ${odpisuje !== null ? h`<form class="odpis"><label for="oOdp">Twoja odpowiedź</label><textarea id="oOdp" rows="4" required>${odpisuje}</textarea><div class="rzad"><button type="submit" class="b1">Wyślij odpowiedź</button><button type="button" class="b2" data-a="nieodpisuj">Wróć</button></div></form>` : h`
      <div class="decyzja">${osobny ? h`<small>Odpowie Claude, który widzi tylko folder ${osobny}.</small>` : wybor(r ? h`<p class="strona"><label for="oDo">${R.odpisz ? 'Odpowie' : 'Dostanie ją'} rozmowa</label><select id="oDo">${S.rozmowy.map((x) => opcja(x.id, x.nazwa, x === r))}</select></p><small>Ta rozmowa widzi cały folder ${r.folder}.</small>` : h`<small>Żadna rozmowa z Claude'em nie jest otwarta. ${R.odpisz ? 'Otwórz ją albo odpisz po swojemu, pytanie poczeka.' : 'Otwórz ją, odpowiedź poczeka.'}</small>`)}
        <button type="button" class="b1" data-a="tak" ${(wybor(!r) && !osobny) || !s.gotowa ? 'disabled' : ''}>${R.tak}</button><div class="rzad">${R.odpisz && h`<button type="button" class="b2" data-a="odpisz">Odpisz</button>`}<button type="button" class="b2" data-a="nie">${R.nie}</button></div></div>`}`; },

    puka: () => { const l = S.laczenie; return h`<div class="srodek"><div class="${l.etap === 'puka' ? 'pukanie' : ''}">${wyc(l.kod, 116, l.etap === 'puka' ? '' : 'szary')}</div><h2>${l.kod}</h2><p>${l.etap === 'puka' ? 'Czekam, aż druga osoba otworzy.' : 'Szukam tego komputera.'}</p><button type="button" class="b2" data-a="przerwij">Przerwij</button></div>`; },

    parowanie: () => { const l = S.laczenie; return h`<div class="srodek para"><h2>Porównajcie środkowy znak i trzy słowa</h2><p>Zadzwoń do tej osoby. Duża wycinanka i słowa mają być takie same na obu ekranach.</p>
      <div class="zszycie ${l.moje ? 'moj1' : ''} ${l.jej ? 'jej' : ''}">${wyc(S.moj_kod, 54)}<i></i>${l.wspolny ? wyc(l.wspolny, 148, 'wsp') : h`<span class="wsp"></span>`}<i></i>${wyc(l.kod, 54)}</div>
      <p class="slowa">${(l.slowa || []).join(', ')}</p>
      ${l.moje ? h`<div class="rzad czekam"><p role="status" tabindex="-1">Czekam na potwierdzenie drugiej osoby.</p><button type="button" class="b2" data-a="przerwij">Przerwij</button></div>` : h`<div class="rzad"><button type="button" class="b1" data-a="tosamo" ${l.slowa ? '' : 'disabled'}>Zgadza się</button><button type="button" class="b2" data-a="inne">Coś się różni</button></div>`}</div>`; },

    stop: () => { const l = S.laczenie, [n, t, ...g] = POWODY[l.powod] || POWODY.zerwane; return h`<div class="srodek">${wyc(l.kod, 84, 'szary')}<h2>${n}</h2><p>${t}</p><div class="rzad">${g.map(([a, b], i) => h`<button type="button" class="${i ? 'b2' : 'b1'}" data-a="${a}">${b}</button>`)}</div></div>`; },

    imie: () => { const l = S.laczenie, t = (imie ?? l.imie).trim(), stary = taSama(t); return h`<form class="srodek imie">${wyc(l.kod, 84)}<h2><label for="oImie">Jak zapisać ten kontakt?</label></h2><p>Tak będziesz widzieć tę osobę u siebie.</p><input id="oImie" value="${imie ?? l.imie}" maxlength="40" required>
      <div class="tenSam">${stary && h`<p>Masz już taki kontakt: ${stary.kod}.</p>${wybor('oTenSam', '1', zastap, 'To ta sama osoba, inny komputer', 'Stary kontakt zniknie. Folder i zgody ustawisz od nowa.')}${wybor('oTenSam', '', !zastap, 'To ktoś inny', 'Wpisz imię, z którym się nie pomylisz.')}`}</div>
      <div class="rzad"><button type="submit" class="b1" ${!t || (stary && !zastap) ? 'disabled' : ''}>Dalej</button><button type="button" class="b2" data-a="przerwij">Przerwij</button></div></form>`; },

    tryb: () => { const l = S.laczenie, t = tryb ?? l.tryb; return h`<form class="zgoda"><p class="kogo">${wyc(l.kod, 30)}<b>${l.imie}</b></p><h2>Co zrobić, gdy przyjdzie pytanie?</h2>
      ${TRYBY.map(([k, n, o]) => wybor('oTryb', k, t === k, n, o))}
      ${t === 'sam' && h`<div class="folderek">${folder(l.folder)}</div>`}
      <button type="submit" class="b1" ${t === 'sam' && !l.folder ? 'disabled' : ''}>${t === 'sam' ? 'Włącz automatyczne odpowiedzi' : 'Gotowe'}</button></form>`; },

    osoba: () => { const o = ten(), stoi = o.lacznosc === 'wstrzymano', jest = o.lacznosc === 'polaczono', d = o.droga; return h`${wroc('Znajomi')}
      <section class="kto">${wyc(o.kod, 76)}<div>${kto(o.imie)}<p>${o.kod}</p><p class="stan"><span class="${jest ? 'ok' : ''}">${DUZA(LACZNOSC[o.lacznosc])}</span>${!stoi && h`<button type="button" class="b3" data-a="wstrzymaj" aria-label="Wstrzymaj połączenie">Wstrzymaj</button>`}</p></div></section>
      ${S.pauza ? baner('Wszystkie połączenia wstrzymane.', 'pauza', 'Wznów') : o.stop && baner('Nic nie wejdzie ani nie wyjdzie.', 'wstrzymaj', 'Wznów')}
      <section class="pliki ${cel === o.id ? 'cel' : ''}"><div><button type="button" class="b1" data-a="plik" title="Możesz też upuścić pliki albo folder na to okno" ${stoi ? 'disabled' : ''}>Wyślij plik</button><button type="button" class="b3" data-a="caly" ${stoi ? 'disabled' : ''}>Cały folder</button><button type="button" class="b3" data-a="odebrane" aria-label="Pokaż odebrane pliki">Odebrane</button></div>${klopot(o.klopot)}${kolejka(o)}${d?.rada && stoiBezDrogi(o) && h`<p class="rada">${d.rada}</p>`}</section>
      <fieldset class="zgody"><legend>Gdy przyjdzie pytanie</legend>${TRYBY.map(([k, n]) => h`<label><input type="radio" name="oTryb2" value="${k}" ${o.tryb === k ? 'checked' : ''}>${n}</label>`)}${o.tryb === 'sam' && h`<div class="folderek">${folder(o.folder)}${!o.folder && h`<p>Dopóki go nie wybierzesz, pytania czekają na Ciebie.</p>`}</div>`}</fieldset>
      ${przel('czyta', o.czyta, 'Mój Claude od razu czyta odpowiedzi', 'Gdy wyłączone, czekają na Twoją zgodę')}
      ${przel('wpuszcza', o.wpuszcza, 'Pliki wchodzą bez pytania', 'Do 5 GB na dobę, większe czekają na zgodę')}
      <details ${rozwin ? 'open' : ''}><summary>Więcej</summary><div>
        <p class="strona"><label for="oStr">Przejście otwiera się</label><select id="oStr">${opcja('prawa', 'z prawej strony', o.strona === 'prawa')}${opcja('lewa', 'z lewej strony', o.strona === 'lewa')}</select></p>
        <p class="strona"><label for="oLim">Wysyłanie najwyżej</label><select id="oLim">${opcja('', 'bez limitu', !o.limit_mbit)}${[5, 10, 20, 50, 100, 300].concat(o.limit_mbit && ![5, 10, 20, 50, 100, 300].includes(o.limit_mbit) ? [o.limit_mbit] : []).map((n) => opcja(n, `${n} Mb/s`, o.limit_mbit === n))}</select></p>
        ${jest && d && (d.wprost ? h`<p>Prosto między komputerami, ${d.ms} ms w obie strony.${d.mb_s ? ` Ostatnio wysyłanie szło ${liczba(d.mb_s)} MB/s.` : ''}</p>` : h`<p>Listy idą przez serwer pośredni, ${d.ms} ms w obie strony. Pliki czekają na bezpośrednie połączenie.${d.rada && !stoiBezDrogi(o) ? ' ' + d.rada : ''}</p><button type="button" class="b3" data-a="port">Poproś router o przejście</button>`)}
        <button type="button" class="b3" data-a="usun">Usuń kontakt</button></div></details>`; },

    usun: () => { const o = ten(); return h`<div class="srodek">${wyc(o.kod, 84)}<h2>Usunąć ten kontakt?</h2><p>Połączenie się zamknie, a niewysłane listy i pliki przepadną. To, co już odebrane, zostanie na dysku.</p><div class="rzad"><button type="button" class="b1" data-a="usunTak">Usuń</button><button type="button" class="b2" data-a="zostaw">Zostaw</button></div></div>`; },

    ustawienia: () => { const L = S.limity, ilu = (t, ma) => [...new Set([...t, ma])].sort((a, b) => a - b).map((n) => opcja(n, ile(n, ['pytanie', 'pytania', 'pytań']), n === ma)); return h`${wroc('Znajomi')}<h2 class="duzy">Ustawienia</h2>
      ${przel('autostart', S.autostart, 'Uruchamiaj razem z Windows', 'Bez otwierania okna, z samą ikoną przy zegarze')}
      ${przel('nowi', S.nowi, 'Nowe osoby mogą zapukać', 'Znajomi łączą się tak czy inaczej')}
      <section class="ustaw"><h2>Automatyczne odpowiedzi</h2><p>Każda zużywa Twój limit w Claude. Pytania ponad granicę czekają na Ciebie.</p>
        <p class="strona"><label for="oGodz">Jedna osoba na godzinę</label><select id="oGodz">${ilu([5, 10, 20, 50, 100], L.na_godzine)}</select></p>
        <p class="strona"><label for="oDoba">Wszyscy razem na dobę</label><select id="oDoba">${ilu([20, 50, 100, 200, 500], L.na_dobe)}</select></p></section>
      <section class="ustaw"><h2>Historia</h2><p>Treść zakończonych listów leży tylko na tym komputerze.</p>${naPewno ? h`<div class="rzad"><button type="button" class="b1" data-a="historiaTak">Skasuj na zawsze</button><button type="button" class="b2" data-a="historiaNie">Zostaw</button></div>` : h`<button type="button" class="b2" data-a="historia">Skasuj historię</button>`}</section>
      <footer><span>Przesmyk ${S.program}</span></footer>`; },
  };
  // To samo imię na innym komputerze: zgody są przywiązane do klucza, więc nie przechodzą same
  const taSama = (t) => S.ludzie.find((o) => porownywane(o.imie) === porownywane(t) && o.kod !== S.laczenie.kod);
  // Dokładnie to, co porównuje silnik (`teksty::imie` i `bez_ogonkow`), bo to on odmawia drugiego takiego imienia. „ł” nie rozkłada się na literę i znak.
  const OGONKI = { ą: 'a', ć: 'c', ę: 'e', ł: 'l', ń: 'n', ó: 'o', ś: 's', ź: 'z', ż: 'z' };
  const porownywane = (t) => [...t.replace(/[\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]/g, '').trim().replace(/\s+/g, ' ')].map((z) => z.toLowerCase()).join('').replace(/[ąćęłńóśźż]/g, (z) => OGONKI[z]);

  // ---------- rysowanie ----------
  function zrob(n) {
    const t = document.createElement('template');
    t.innerHTML = h`<div class="tresc w-${n}">${uwaga && baner(uwaga, 'uwaga', 'Rozumiem')}${WID[n]()}</div>`.t;
    return t.content.firstElementChild;
  }
  // Zmienia na ekranie tylko to, co się naprawdę zmieniło: kursor w polu, zaznaczenie i ruch paska zostają na miejscu
  const ZOSTAJE = ['open', 'style', 'tabindex'];
  const odpowiada = (a, b) => a.nodeType === b.nodeType && a.nodeName === b.nodeName && a.id === b.id && a.dataset?.a === b.dataset?.a && a.dataset?.id === b.dataset?.id;
  function dopasuj(a, b) {
    if (a.nodeType !== 1) { if (a.data !== b.data) a.data = b.data; return; }
    for (const { name } of [...a.attributes]) if (!b.hasAttribute(name) && !ZOSTAJE.includes(name)) a.removeAttribute(name);
    for (const { name, value } of b.attributes) if (a.getAttribute(name) !== value) a.setAttribute(name, value);
    if (b.dataset.znak || b.dataset.ikona) return;
    // Nowy wiersz staje obok reszty, a nie na jej miejscu: pole, w którym ktoś pisze, nie może stracić klawiatury
    let s = a.firstChild;
    const usunDo = (k) => { while (s !== k) { const z = s; s = s.nextSibling; z.remove(); } };
    for (const n of [...b.childNodes]) {
      let k = s; while (k && !odpowiada(k, n)) k = k.contains(document.activeElement) ? null : k.nextSibling;
      if (!k) { a.insertBefore(n, s); continue; }
      usunDo(k); s = k.nextSibling; dopasuj(k, n);
    }
    usunDo(null);
    if (a.matches('[type=radio], [type=checkbox]')) a.checked = b.checked;
    else if (a.matches('select') || (a.matches('input, textarea') && a !== document.activeElement)) a.value = b.value;
  }
  function dorysuj(gdzie) {
    const g = Math.min(3, devicePixelRatio || 1);
    gdzie.querySelectorAll('[data-znak]').forEach((s) => {
      const px = +s.dataset.px, co = `${s.dataset.znak} ${px} ${g}`;
      if (s.co === co) return;
      s.co = co; s.style.width = s.style.height = px + 'px'; s.replaceChildren(Znaki.plotno(s.dataset.znak, px, g));
    });
    gdzie.querySelectorAll('[data-ikona]').forEach((e) => { if (!e.firstChild) Ikona.wstaw(e, +e.dataset.ikona); });
    gdzie.querySelectorAll('[data-f]').forEach((e) => e.style.setProperty('--f', e.dataset.f));
  }
  const tresc = () => el.querySelector('.tresc:not(.schodzi)');
  // Gdy znika zaznaczony przycisk, zaznaczenie przechodzi na nagłówek. Bez zaznaczenia w oknie nie działa Escape.
  function rysuj() { const t = tresc(), mial = t.contains(document.activeElement); dopasuj(t, zrob(w)); dorysuj(t); if (mial && !t.contains(document.activeElement)) naglowek(); }
  const naglowek = () => { const e = tresc().querySelector('h2'); if (e) { e.tabIndex = -1; e.focus({ preventScroll: true }); } };
  function skup(co) { const e = tresc().querySelector(co); if (e && !e.disabled) e.focus(); else naglowek(); if (e?.tagName === 'TEXTAREA') e.setSelectionRange(e.value.length, e.value.length); }

  // Pasek okna stoi, wymienia się tylko środek: dalej wjeżdża z prawej, wstecz z lewej
  const KOLEJ = { wtyczka: -1, glowny: 0, puka: 1, osoba: 1, czeka: 1, ustawienia: 1, sprawa: 2, parowanie: 2, usun: 2, stop: 3, imie: 3, tryb: 4 };
  const szkice = new Map(); // zaczęte odpowiedzi, każda przy swojej sprawie
  function odloz() { if (odpisuje) szkice.set(sprawa, odpisuje); else if (odpisuje === '') szkice.delete(sprawa); odpisuje = null; }
  function pokazSprawe(id, odpisz = false) {
    if (!S.czeka.some((s) => s.id === id)) return;
    if (sprawa !== id) { odloz(); sprawa = id; }
    odpisuje ??= szkice.get(id) ?? null;
    idz('sprawa');
    if (odpisz) AKC.odpisz();
  }

  function idz(n) {
    const stara = tresc(), kier = Math.sign((KOLEJ[n] ?? 0) - (KOLEJ[w] ?? 0));
    zwinMenu(false); w = n; naPewno = false;
    if (n !== 'osoba' && n !== 'usun') rozwin = false;
    if (n !== 'sprawa') odloz();
    const nowa = zrob(n); dorysuj(nowa);
    if (!stara) { el.append(nowa); return; }
    stara.before(nowa);
    if (!kier || spokojnie.matches || document.hidden) stara.remove();
    else {
      stara.inert = true; stara.setAttribute('aria-hidden', 'true'); stara.classList.add('schodzi');
      stara.querySelectorAll('[id], [name]').forEach((e) => { e.removeAttribute('id'); e.removeAttribute('name'); });
      const precz = () => stara.remove();
      stara.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: `translateX(${-8 * kier}px)` }], { duration: 110, easing: 'cubic-bezier(.4, 0, .2, 1)', fill: 'forwards' }).finished.then(precz, precz);
      nowa.animate([{ opacity: 0, transform: `translateX(${14 * kier}px)` }, { opacity: 1, transform: 'none' }], { duration: 230, delay: 50, easing: 'cubic-bezier(.22, 1, .36, 1)', fill: 'backwards' });
    }
    naglowek();
  }

  // Pierwsze spotkanie prowadzi program, więc jego ekrany same wchodzą i same schodzą. Reszta znika, gdy zniknie to, co pokazywała.
  const ETAPY = { szukam: 'puka', puka: 'puka', parowanie: 'parowanie', stop: 'stop', imie: 'imie', tryb: 'tryb' };
  function gdzie() {
    if (S.laczenie) return ETAPY[S.laczenie.etap];
    if (!w) return S.wtyczka !== 'jest' && !S.ludzie.length ? 'wtyczka' : 'glowny';
    if (Object.values(ETAPY).includes(w) || (w === 'wtyczka' && S.wtyczka === 'jest') || ((w === 'osoba' || w === 'usun') && !ten())) return 'glowny';
    if ((w === 'sprawa' && !ta()) || (w === 'czeka' && !S.czeka.length)) return S.czeka.length ? 'czeka' : 'glowny';
    return w;
  }
  function przyszedl(s) {
    if (S && s.numer < S.numer) return;
    const bylo = S?.laczenie?.kod; S = s;
    if (S.laczenie?.kod !== bylo) { imie = tryb = null; zastap = false; }
    if (S.siec) { clearTimeout(czasSieci); czasSieci = 0; bezSieci = false; } else czasSieci ||= setTimeout(() => { bezSieci = true; if (w === 'glowny') rysuj(); }, 6000);
    const n = gdzie(); if (n !== w) idz(n); else rysuj();
  }

  // ---------- polecenia ----------
  // Krótki komunikat staje na chwilę w miejscu nazwy programu, więc nigdy nie zasłania przycisków
  const bezInfo = () => el.querySelector('.info').classList.remove('jest');
  function info(t, zostaje) { const i = el.querySelector('.info'); i.textContent = t; i.classList.add('jest'); clearTimeout(czasInfo); if (!zostaje) czasInfo = setTimeout(bezInfo, 2600); }
  function wynik(x) {
    if (x.info) info(x.info);
    if ((x.blad || '') !== uwaga) { uwaga = x.blad || ''; rysuj(); }
    if (x.osoba != null && S.ludzie.some((o) => o.id === x.osoba)) { osoba = x.osoba; idz('osoba'); }
  }
  async function zlec(co, reszta) {
    try { return await invoke('polecenie', { polecenie: { co, ...reszta } }); } catch (e) { console.error(co, e); return { blad: 'Program nie odpowiedział. Spróbuj jeszcze raz.' }; }
  }
  const rob = async (co, reszta) => { const x = await zlec(co, reszta); wynik(x); return x; };
  async function polacz() {
    if (podp?.brakuje_cyfr && !podp.pelny && !podp.zaproszenie) { blad = `Brakuje ${CYFRY[1][podp.brakuje_cyfr]}.`; rysuj(); return; }
    const x = await zlec('polacz', { wpis });
    if (x.blad) { blad = x.blad; rysuj(); return; }
    wpis = ''; podp = null; wynik(x);
  }
  async function podpowiedz() {
    const t = wpis; blad = '';
    const p = t.trim() ? await invoke('podpowiedz', { wpis: t }) : null;
    if (t !== wpis) return;
    podp = p; if (w === 'glowny') rysuj();
  }

  // Pliki upuszczone na okno. Na ekranie osoby całe okno jest dla niej, a na liście liczy się wiersz pod kursorem
  const saPliki = (e) => S && e.dataTransfer.types.includes('Files');
  function nadKim(e) {
    if (w === 'osoba') return ten();
    const wiersz = w === 'glowny' && e.target.closest('.tresc:not(.schodzi) [data-a=osoba]');
    return wiersz ? S.ludzie.find((o) => o.id === +wiersz.dataset.id) : null;
  }
  let cisza; // dopóki pliki są nad oknem, przeglądarka odzywa się kilka razy na sekundę, a przy wyjściu myszy nie zawsze
  function niosa(e) {
    clearTimeout(cisza); if (e) cisza = setTimeout(niosa, 1000);
    const o = e && nadKim(e), nowy = o && o.lacznosc !== 'wstrzymano' ? o.id : null;
    if (!e) bezInfo(); else info(nowy != null ? 'Upuść, a poleci do tej osoby' : o ? 'Najpierw wznów połączenie' : 'Upuść na osobę z listy znajomych', true);
    if (nowy !== cel) { cel = nowy; rysuj(); }
  }
  function nad(e) {
    e.preventDefault(); if (saPliki(e)) niosa(e);
    e.dataTransfer.dropEffect = saPliki(e) && cel != null ? 'copy' : 'none';
  }
  // Strona nie zna ścieżek, więc oddaje programowi same pliki, a on pyta o ścieżki przeglądarkę. Rzecz bez miejsca na dysku,
  // na przykład obrazek przeciągnięty prosto z internetu, kończy się wyjątkiem.
  function upuszczone(e) {
    e.preventDefault(); if (!saPliki(e)) return;
    niosa(e); const kto = cel; niosa(null); if (kto == null) return;
    try { window.chrome.webview.postMessageWithAdditionalObjects(`upuszczone:${kto}`, e.dataTransfer.files); } catch (x) { console.error('upuszczone', x); wynik({ blad: 'Nie wiadomo, gdzie te pliki leżą na dysku. Zapisz je w folderze i użyj przycisku „Wyślij plik”.' }); }
  }

  function zwinMenu(fokus) { menu = false; const m = el.querySelector('.menu'), b = el.querySelector('[data-a=menu]'); if (m) m.remove(); b.setAttribute('aria-expanded', 'false'); if (fokus) b.focus(); }
  const poz = (a, t, s) => h`<button type="button" data-a="${a}">${t}${s && h`<small>${s}</small>`}</button>`;
  const zMenu = (f) => () => { zwinMenu(true); return f(); };
  const pauza = () => rob('wstrzymaj_wszystko', { tak: !S.pauza });

  const AKC = {
    menu: (b) => {
      if (menu) { zwinMenu(true); return; }
      menu = true; b.setAttribute('aria-expanded', 'true');
      const t = document.createElement('template');
      t.innerHTML = h`<div class="menu">${poz('zapro', 'Kopiuj pełne zaproszenie', 'Gdy sam kod nie wystarczy, żeby się znaleźć')}${poz('pauzaMenu', `${S.pauza ? 'Wznów' : 'Wstrzymaj'} wszystkie połączenia`)}${S.wtyczka !== 'trwa' && poz('wtyczka', S.wtyczka === 'jest' ? 'Odłącz od Claude Code' : 'Dodaj do Claude Code')}${poz('ustawienia', 'Ustawienia')}${poz('zakoncz', 'Zakończ program', 'Po zamknięciu okna dalej odbiera listy')}</div>`.t;
      b.after(t.content);
    },
    zapro: zMenu(() => rob('kopiuj_zaproszenie')), pauzaMenu: zMenu(pauza), pauza, zakoncz: zMenu(() => rob('zakoncz')), ustawienia: () => { if (!S.laczenie) idz('ustawienia'); else zwinMenu(true); },
    wtyczka: () => { if (S.wtyczka === 'jest') { zwinMenu(true); rob('odlacz_wtyczke'); } else if (!S.laczenie) idz('wtyczka'); }, dodaj: () => rob('dodaj_wtyczke'), szukaj: () => rob('szukaj_claude'),
    ukryj: () => zlec('ukryj_okno'), uwaga: () => { uwaga = ''; rysuj(); }, klopot: (b) => rob('klopot', { id: b.dataset.id }),
    kopiuj: async () => { const x = await zlec('kopiuj_kod'); if (x.blad) { wynik(x); return; } skopiowany = true; rysuj(); clearTimeout(czasKopii); czasKopii = setTimeout(() => { skopiowany = false; rysuj(); }, 1800); },
    start: () => idz('glowny'), osoba: (b) => { osoba = +b.dataset.id; idz('osoba'); }, czeka: () => idz('czeka'), sprawa: (b) => pokazSprawe(+b.dataset.id),
    podp: (b) => { wpis = b.dataset.t; const i = el.querySelector('#oKod'); i.value = wpis; i.focus(); podpowiedz(); },
    przerwij: () => rob('przerwij_laczenie'), zapukaj: () => rob('zapukaj_jeszcze_raz'), tosamo: () => rob('zgadza'), inne: () => rob('rozni_sie'),
    popraw: async () => { wpis = S.laczenie.kod; await rob('przerwij_laczenie'); podpowiedz(); const i = el.querySelector('#oKod'); if (i) { i.focus(); i.select(); } },
    tak: () => {
      const wybor = tresc().querySelector('#oDo');
      return wybor ? rob('oddaj_rozmowie', { sprawa, rozmowa: wybor.value }) : rob('tak', { sprawa });
    }, nie: () => rob('nie', { sprawa }), odpisz: () => { odpisuje ??= szkice.get(sprawa) ?? ''; rysuj(); skup('#oOdp'); }, nieodpisuj: () => { odloz(); rysuj(); skup('[data-a=odpisz]'); },
    plik: () => rob('wyslij_plik', { osoba, folder: false }), caly: () => rob('wyslij_plik', { osoba, folder: true }), odebrane: () => rob('odebrane', { osoba }), wycofaj: (b) => rob('wycofaj', { nr: JSON.parse(b.dataset.nr) }),
    folder: () => rob('wybierz_folder', { osoba: S.laczenie ? null : osoba }), wstrzymaj: () => rob('wstrzymaj', { osoba, tak: !ten().stop }),
    czyta: (b) => rob('czyta', { osoba, tak: b.checked }), wpuszcza: (b) => rob('wpuszcza', { osoba, tak: b.checked }), autostart: (b) => rob('autostart', { tak: b.checked }), nowi: (b) => rob('nowi', { tak: b.checked }),
    port: () => rob('otworz_port'), usun: () => idz('usun'), zostaw: () => idz('osoba'), usunTak: () => rob('usun', { osoba }),
    historia: () => { naPewno = true; rysuj(); skup('[data-a=historiaNie]'); }, historiaNie: () => { naPewno = false; rysuj(); skup('[data-a=historia]'); }, historiaTak: () => { naPewno = false; rob('skasuj_historie'); },
  };
  const WYSLIJ = {
    glowny: polacz, imie: () => rob('nazwij', { imie: (imie ?? S.laczenie.imie).trim(), zastap }), tryb: () => rob('wybierz_tryb', { tryb: tryb ?? S.laczenie.tryb }),
    sprawa: async () => { const nr = sprawa, x = await rob('odpisz', { sprawa: nr, tekst: odpisuje }); if (x.blad) return; szkice.delete(nr); if (sprawa === nr) odpisuje = null; },
  };
  const WYBOR = {
    oRoz: (v) => rob('dokad', { dokad: v.startsWith('r') ? { gdzie: 'rozmowa', id: v.slice(1) } : { gdzie: v } }), oDo: (v) => rob('rozmowa_sprawy', { sprawa, rozmowa: v }),
    oStr: (v) => rob('strona', { osoba, strona: v }), oLim: (v) => rob('limit_mbit', { osoba, mbit: v ? +v : null }),
    oGodz: (v) => rob('limity', { limity: { ...S.limity, na_godzine: +v } }), oDoba: (v) => rob('limity', { limity: { ...S.limity, na_dobe: +v } }),
    oKod: (v) => { wpis = v; podpowiedz(); }, oImie: (v) => { imie = v; zastap = false; rysuj(); }, oOdp: (v) => { odpisuje = v; },
    oTryb: (v) => { tryb = v; rysuj(); }, oTryb2: (v) => rob('tryb', { osoba, tryb: v }), oTenSam: (v) => { zastap = !!v; rysuj(); if (!zastap) { const i = el.querySelector('#oImie'); i.focus(); i.select(); } },
  };

  el.addEventListener('click', (e) => { const b = e.target.closest('[data-a]'); if (b && !b.disabled) AKC[b.dataset.a](b); else if (menu && !e.target.closest('.menu')) zwinMenu(false); });
  el.addEventListener('submit', (e) => { e.preventDefault(); WYSLIJ[w]?.(); });
  el.addEventListener('input', (e) => WYBOR[e.target.id || e.target.name]?.(e.target.value));
  el.addEventListener('toggle', (e) => { if (e.target.matches('details') && e.target.isConnected) rozwin = e.target.open; }, true);
  el.addEventListener('keydown', (e) => { if (e.key !== 'Escape') return; if (menu) zwinMenu(true); else if (odpisuje !== null) AKC.nieodpisuj(); else tresc().querySelector('.wroc')?.click(); });
  // F5 wczytałby okno od nowa razem z zaczętą odpowiedzią, a pozostałe otwierają okienka przeglądarki. Z Altem to polska litera.
  addEventListener('keydown', (e) => { if (!e.altKey && (/^F[357]$/.test(e.key) || (e.ctrlKey && /^[fghjoprsu]$/i.test(e.key)))) e.preventDefault(); });
  // Każde z tych zdarzeń trzeba zatrzymać, bo inaczej upuszczony plik otworzyłby się zamiast okna
  for (const z of ['dragenter', 'dragover']) document.addEventListener(z, nad);
  document.addEventListener('drop', upuszczone); document.addEventListener('dragleave', (e) => { if (S && !e.relatedTarget) niosa(null); });
  // Prawy przycisk pokazywałby menu przeglądarki
  document.addEventListener('contextmenu', (e) => { if (!e.target.closest('input, textarea, .arkusz')) e.preventDefault(); });

  Ikona.wstaw(el.querySelector('.mini'), 20);
  (async () => {
    await listen('stan', (e) => przyszedl(e.payload));
    await listen('wynik', (e) => wynik(e.payload));
    await listen('pokaz', (e) => { const p = e.payload; if (S && !S.laczenie) pokazSprawe(p.sprawa, p.odpisz); });
    przyszedl(await invoke('stan'));
  })();
})();
