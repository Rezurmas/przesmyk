// Współrzędne papieru mierzymy w promieniach znaku, sceny w jednostkach na 600 wysokości.
const Wycinanka = (() => {
  'use strict';
  const TRWA = 5000, PI = Math.PI;
  const ogranicz = x => Math.max(0, Math.min(1, x));
  const pomiedzy = (a, b, t) => a + (b - a) * t;
  function krok(t, a, b) {
    const x = ogranicz((t - a) / (b - a));
    return x * x * (3 - 2 * x);
  }
  function plyta(w, h) {
    const c = document.createElement('canvas');
    c.width = Math.ceil(w);
    c.height = Math.ceil(h);
    return c;
  }
  function cien(c, d, h) {
    c.shadowColor = 'rgba(5,16,43,.52)';
    c.shadowBlur = (2 + h * .65) * d;
    c.shadowOffsetX = .24 * h * d;
    c.shadowOffsetY = (.8 * h + 1) * d;
  }
  function okrag(x, y, r) {
    const p = new Path2D();
    p.arc(x, y, r, 0, PI * 2);
    return p;
  }
  function koloruj(c, p, kolor) {
    c.fillStyle = kolor;
    c.fill(p);
  }

  // Z tych samych krzywych co w znaki.js potrzebujemy też negatywów na ścinki.
  function wykroj(k) {
    const s = PI / k.n;
    const w = { kwiat: .98, gwiazda: .74, rozeta: 1.12, krzyz: .62 }[k.uklad]
      * Math.sin(s) * (k.n === 4 ? .74 : .92);
    function rozeta(r, szer, koniec, rdzen, obrot) {
      const p = new Path2D(), calosc = okrag(0, 0, r * rdzen);
      const x = szer * r, y = -r, h = y * rdzen * .4;
      p.moveTo(-.42*x, h);
      if (koniec === 'okragly') {
        p.bezierCurveTo(-1.25*x,.5*y,-1.15*x,y,0,y);
        p.bezierCurveTo(1.15*x,y,1.25*x,.5*y,.42*x,h);
      } else if (koniec === 'ostry') {
        p.bezierCurveTo(-1.5*x,.52*y,-.55*x,.78*y,0,1.04*y);
        p.bezierCurveTo(.55*x,.78*y,1.5*x,.52*y,.42*x,h);
      } else if (koniec === 'plaski') {
        p.bezierCurveTo(-.7*x,.45*y,-.95*x,.7*y,-1.02*x,.95*y);
        p.quadraticCurveTo(0,1.06*y,1.02*x,.95*y);
        p.bezierCurveTo(.95*x,.7*y,.7*x,.45*y,.42*x,h);
      } else {
        p.bezierCurveTo(-x,.45*y,-1.5*x,.8*y,-.78*x,1.03*y);
        p.quadraticCurveTo(-.18*x,.98*y,0,.74*y);
        p.quadraticCurveTo(.18*x,.98*y,.78*x,1.03*y);
        p.bezierCurveTo(1.5*x,.8*y,x,.45*y,.42*x,h);
      }
      p.closePath();
      for (let i = 0; i < k.n; i++) calosc.addPath(p, new DOMMatrix().rotate((i + obrot) * 360 / k.n));
      return calosc;
    }
    const spod = rozeta(.96, w, k.konc, { kwiat: .42, gwiazda: .34, rozeta: .62, krzyz: .30 }[k.uklad], 0);
    const kwiat = rozeta(.60, w * .92, k.konc2, .5, k.obrot);
    const a = w * .36, y = -.72, otwory = new Path2D();
    if (k.wyciecie === 'lza') {
      otwory.moveTo(0, y + a * 1.3);
      otwory.quadraticCurveTo(-a * 1.1, y - a * .2, 0, y - a * .9);
      otwory.quadraticCurveTo(a * 1.1, y - a * .2, 0, y + a * 1.3);
    } else if (k.wyciecie === 'romb') {
      otwory.moveTo(0, y - a);
      otwory.lineTo(a * .62, y);
      otwory.lineTo(0, y + a);
      otwory.lineTo(-a * .62, y);
    } else if (k.wyciecie === 'kropki') {
      otwory.addPath(okrag(0,y - a * .35,a * .36));
      otwory.addPath(okrag(0,y + a * .7,a * .27));
    } else {
      for (const q of [-.5, .25, 1]) {
        otwory.moveTo(0,y + a*(q-.25));
        otwory.lineTo(a*.7,y + a*(q-.62));
        otwory.lineTo(a*.7,y + a*(q-.28));
        otwory.lineTo(0,y + a*(q+.1));
        otwory.lineTo(-a*.7,y + a*(q-.28));
        otwory.lineTo(-a*.7,y + a*(q-.62));
      }
    }
    const m = k.duzy * .92;
    let srodek = new Path2D(), wzor = new Path2D();
    if (k.srodek === 'romb') {
      srodek.moveTo(0,-m*1.3); srodek.lineTo(m*1.3,0);
      srodek.lineTo(0,m*1.3); srodek.lineTo(-m*1.3,0);
    } else if (k.srodek === 'kwadrat') srodek.rect(-m*.95,-m*.95,m*1.9,m*1.9);
    else srodek = okrag(0,0,m);
    if (k.srodek === 'otwor') wzor = okrag(0,0,m*.5);
    else {
      for (let i = 0; i < k.n; i++) wzor.addPath(okrag(Math.cos(2*s*i)*m*.62,Math.sin(2*s*i)*m*.62,m*.13));
      wzor.addPath(okrag(0,0,m*.2));
    }
    return { spod, kwiat, otwory, srodek, wzor };
  }

  // Stały układ włókien, także przy przewijaniu klatka po klatce.
  function faktura(d) {
    const bok = Math.ceil(128*d);
    const c = plyta(bok,bok).getContext('2d');
    let stan = 37;
    function los() {
      stan = Math.imul(stan,1664525) + 1013904223 >>> 0;
      return stan / 4294967296;
    }
    for (let i=0; i<4300; i++) {
      const x = los()*bok, y = los()*bok;
      c.strokeStyle = i%2 ? '#fffae7' : '#0c2140';
      c.lineWidth = Math.max(.65,d*.48);
      c.beginPath();
      c.moveTo(x,y);
      c.lineTo(x + d*(los()-.5)*6, y + d*(los()-.5)*3);
      c.stroke();
    }
    return c.canvas;
  }

  // Wszystkie zgięcia przebiegają przez środek. Ostatni klin to połowa płatka.
  function przygotuj(k, d) {
    const s = PI / k.n, r = Math.ceil(380 * d), marg = 3;
    const ksztalt = wykroj(k);
    const klin = new Path2D();
    klin.moveTo(0,0);
    klin.arc(0,0,1.09,-PI/2,-PI/2+s);
    klin.closePath();
    const szer = Math.ceil(1.09 * Math.sin(s) * r) + 2*marg;
    const wys = Math.ceil(1.09*r) + 2*marg;
    const etapy = [], scinki = [], wlokna = faktura(d);
    for (let i = 0; i <= 3; i++) {
      const el = plyta(szer, wys), c = el.getContext('2d');
      c.translate(marg, wys - marg);
      c.scale(r,r);
      c.clip(klin);
      if (i < 2) {
        c.fillStyle = k.pal[0];
        c.fillRect(-.1, i ? -.86 : -1.1, 1.3, 1.2);
      }
      if (i) koloruj(c, ksztalt.spod, k.pal[0]);
      if (i === 3) {
        c.globalCompositeOperation = 'destination-out';
        c.fill(ksztalt.otwory);
      }
      if (i) {
        const odp = plyta(szer,wys), o = odp.getContext('2d');
        o.translate(marg, wys - marg);
        o.scale(r,r);
        o.clip(klin);
        if (i === 3) {
          o.clip(ksztalt.spod);
          koloruj(o,ksztalt.otwory,k.pal[0]);
        } else {
          o.fillStyle = k.pal[0];
          o.fillRect(0,i === 1 ? -1.1 : -.86,1,i === 1 ? .24 : .86);
          o.globalCompositeOperation = 'destination-out';
          o.fill(ksztalt.spod);
        }
        o.resetTransform();
        o.globalCompositeOperation = 'source-atop';
        o.fillStyle = 'rgba(255,244,218,.15)';
        o.fillRect(0,0,szer,wys);
        o.globalAlpha = .07;
        o.fillStyle = o.createPattern(wlokna,'repeat');
        o.fillRect(0,0,szer,wys);
        scinki.push(odp);
      }
      etapy.push(el);
    }
    const zgiecia = [];
    for (let n = 2*k.n; n > 1; n = Math.ceil(n/2)) zgiecia.push(n);
    return { ...ksztalt, k, s, etapy, scinki, zgiecia, wlokna,
      rysuj(c, obraz) {
        c.drawImage(obraz,-marg/r,(marg-wys)/r,szer/r,wys/r);
      }
    };
  }
  const ciecia = [2010, 2340, 2670];
  function ulozenie(t, a) {
    const { zgiecia, s } = a;
    const ile = zgiecia.length;
    const postep = ile * Math.min(ogranicz((t-400)/1100), ogranicz((4000-t)/1200));
    const i = Math.min(ile-1, Math.floor(postep));
    const n = zgiecia[i], m = Math.ceil(n/2), f = krok(postep-i,0,1);
    const przylot = 1-krok(t,0,370), obrot = krok(t,1500,1800);
    const ciecie2 = krok(t,2040,2280), ciecie3 = krok(t,2370,2620);
    const kat = -.07*(1-krok(t,400,700)) - .18*przylot +
      (-.6*s*obrot - (.4*s+.28)*ciecie2 + (s+.38)*ciecie3) * (1-krok(t,2700,3080));
    // Środek kadru podąża za środkiem złożonego arkusza.
    function polozenie(l) {
      if (l > a.k.n) return [0,0,238];
      if (l === a.k.n) return [.50,0,238];
      const b = l*s;
      return [.53*Math.sin(Math.min(b, PI/2)), -.53*Math.min(1,1+Math.cos(b)), l === 1 ? 378 : 324];
    }
    const p = polozenie(n), q = polozenie(m);
    const [x,y,r] = p.map((v,j) => pomiedzy(v,q[j],krok(f,.25,1)));
    const skala = r*(1+.10*przylot);
    const lewo = -108 * krok(postep, ile-1.1, ile) * (1-krok(t,2800,3150));
    return { n,m,f,kat,r:skala,przylot,
      x: lewo - skala*(x*Math.cos(kat)-y*Math.sin(kat)) - 56*przylot,
      y: -skala*(x*Math.sin(kat)+y*Math.cos(kat)) - 610*przylot
        - 22*krok(t,1190,1510)*(1-krok(t,2800,3130)) };
  }
  function ustaw(c, u) {
    c.translate(u.x,u.y);
    c.rotate(u.kat);
    c.scale(u.r,u.r);
  }
  function papier(c, bufor, d, a, u, t) {
    const { n,m,f,przylot } = u;
    const b = bufor.getContext('2d');
    b.clearRect(0,0,bufor.width,bufor.height);
    b.save();
    b.translate(bufor.width/2,bufor.height/2);
    b.scale(d,d);
    ustaw(b,u);
    const etap = ciecia.filter(czas => t >= czas).length;
    const slady = (1-krok(t,3880,4410)) * (t > 2800 ? 1 : krok(t,400,1450));
    function czesc(od, doIlu, klapa) {
      b.save();
      const fi = m*a.s - PI/2;
      if (klapa) {
        b.rotate(fi);
        b.transform(1,0,-.12*Math.sin(PI*f), Math.cos(PI*f),0,0);
        b.rotate(-fi);
        if (f > .5 && !etap) cien(b,d,19*Math.sin(f*PI));
      }
      if (!etap) {
        b.beginPath();
        b.moveTo(0,0);
        b.arc(0,0,1.09,od*a.s-PI/2,doIlu*a.s-PI/2);
        b.closePath();
        b.fillStyle = a.k.pal[0];
        b.fill();
      } else for (let j = od; j < doIlu; j++) {
        b.save();
        const odbicie = j%2;
        b.rotate((j+odbicie)*a.s);
        if (odbicie) b.scale(-1,1);
        // Lekki zakład usuwa prześwity między antyaliasowanymi brzegami.
        const zaklad = doIlu-od > 1 ? 1.15/(u.r*d) : 0;
        b.translate(-zaklad,zaklad*.5);
        b.scale(1+zaklad*5,1);
        a.rysuj(b,a.etapy[etap]);
        b.restore();
      }
      b.shadowColor = 'transparent';
      if (slady || klapa) {
        b.globalCompositeOperation = 'source-atop';
        for (let j = od; j < doIlu; j++) {
          b.save();
          b.rotate(j*a.s);
          b.beginPath();
          b.moveTo(0,0); b.arc(0,0,1.12,-PI/2,-PI/2+a.s); b.closePath();
          const g = b.createLinearGradient(0,0,Math.sin(a.s),0);
          const blask = j%2 === 0;
          g.addColorStop(0,blask ? 'rgba(255,251,220,.29)' : 'rgba(0,12,43,.28)');
          g.addColorStop(.045,blask ? 'rgba(255,251,220,.11)' : 'rgba(0,12,43,.10)');
          g.addColorStop(1,blask ? 'rgba(255,251,220,0)' : 'rgba(0,12,43,0)');
          b.globalAlpha = slady;
          b.fillStyle = g; b.fill();
          if (klapa) {
            b.globalAlpha = .23*Math.sin(PI*f);
            b.fillStyle = f < .5 ? '#102046' : '#fff3d4';
            b.fill();
          }
          b.restore();
        }
      }
      b.restore();
    }
    if (!f) czesc(0,n,false);
    else {
      czesc(0,m,false);
      if (f < 1 && Math.abs(f-.5) > .001) czesc(m,n,true);
    }
    b.restore();
    // Smuga światła na matowym papierze znika, kiedy znak osiada.
    b.save();
    b.globalCompositeOperation = 'source-atop';
    b.globalAlpha = 1-krok(t,3950,4450);
    b.fillStyle = gradient(b,0,0,bufor.width*.8,bufor.height,
      ['rgba(255,244,209,.30)','rgba(255,250,231,.095)','rgba(8,24,55,.19)']);
    b.fillRect(0,0,bufor.width,bufor.height);
    b.globalAlpha *= .07;
    b.translate(bufor.width/2 + u.x*d,bufor.height/2 + u.y*d);
    b.rotate(u.kat);
    b.fillStyle = b.createPattern(a.wlokna, 'repeat');
    const bok = u.r*d*1.12;
    b.fillRect(-bok,-bok,bok*2,bok*2);
    b.restore();
    c.save();
    c.resetTransform();
    const h = 5 + 25*przylot + 8*Math.sin(f*PI);
    cien(c,d,h);
    const grubosc = Math.round(d * (1 + 3*krok(t,750,1500)*(1-krok(t,2800,3700))));
    c.drawImage(bufor,0,grubosc);
    c.globalAlpha = .35*(1-krok(t,3950,4350));
    c.shadowColor = '#fff3d4';
    c.shadowOffsetX = -.9*d;
    c.shadowOffsetY = -1.4*d;
    c.shadowBlur = 0;
    c.drawImage(bufor,0,0);
    c.globalAlpha = 1;
    c.shadowColor = 'transparent';
    c.drawImage(bufor,0,0);
    c.restore();
  }

  function odpady(c,d,a,t) {
    const miejsca = [[-292,-119,-.76],[277,76,.58],[-308,80,-1.7]];
    ciecia.forEach((start, i) => {
      if (t < start || t >= 4680) return;
      const u = ulozenie(start,a);
      const f = krok(t,start,start+465), lot = Math.sin(f*PI);
      const koniec = krok(t,4090+i*85,4470+i*85);
      const x = [.48*Math.sin(a.s),.53*Math.tan(a.s),0][i], y = [-.94,-.66,-.72][i];
      const ox = u.x+u.r*(x*Math.cos(u.kat)-y*Math.sin(u.kat));
      const oy = u.y+u.r*(x*Math.sin(u.kat)+y*Math.cos(u.kat));
      const [tx,ty,obrot] = miejsca[i];
      c.save();
      c.translate(pomiedzy(ox,tx,f) + (i===1 ? 1 : -1)*koniec*750, pomiedzy(oy,ty,f) - 40*lot);
      c.rotate(u.kat + obrot*(f+koniec));
      const r = u.r*(1-.36*f);
      c.scale(r,r*(1-.58*lot));
      c.translate(-x,-y);
      cien(c,d,3+19*lot);
      a.rysuj(c,a.scinki[i]);
      c.restore();
    });
  }

  function gradient(c, x,y,X,Y, kolory) {
    const g = c.createLinearGradient(x,y,X,Y);
    kolory.forEach((kolor,i) => g.addColorStop(i/(kolory.length-1),kolor));
    return g;
  }
  // Ramiona obracają się przy śrubie, dolne ostrze wchodzi pod papier.
  const stal = new Path2D('M-174 0 Q-177 -3 -166 -6 Q-130 -16 -18 -14 Q-6 -15 12 -9 L79 15 L72 29 Q36 9 10 10 Q-2 16 -14 5 L-22 0 Z');
  const ostrze = new Path2D('M-174 0 Q-154 -6 -133 -6 L-19 -5 L-22 0 Z');
  function ramie(c,d,gorne) {
    c.save();
    if (!gorne) c.scale(1,-1);
    cien(c,d,gorne ? 6 : 10);
    koloruj(c,stal,gradient(c,0,-15,0,12,['#fcffff','#acbac5','#e3edf2','#788799','#576578']));
    c.shadowColor = 'transparent';
    c.strokeStyle = '#526177'; c.lineWidth = 1.2; c.stroke(stal);
    koloruj(c,ostrze,gradient(c,-174,0,0,0,['#faffff','#a9bccb','#fff','#acbac5']));
    c.beginPath(); c.moveTo(-162,-.65); c.lineTo(-22,-.65);
    c.lineWidth = 1; c.strokeStyle = '#fff'; c.stroke();
    const r = gorne ? 46 : 34, x = 81+r;
    const ucho = new Path2D();
    ucho.ellipse(x,43,r,30,.19,0,2*PI);
    const szyjka = new Path2D('M42 0 Q70 6 94 13 L87 37 Q75 30 39 15 Z');
    const czerwien = gradient(c,0,0,0,81,['#ff7850','#cf3426','#b92421','#ed4633','#9e1b1b']);
    c.lineCap = 'round';
    cien(c,d,9);
    koloruj(c,szyjka,'#7b151a');
    c.lineWidth = 19; c.strokeStyle = '#791821'; c.stroke(ucho);
    c.shadowColor = 'transparent';
    c.translate(0,-1.6);
    koloruj(c,szyjka,czerwien);
    c.lineWidth = 16; c.strokeStyle = czerwien; c.stroke(ucho);
    c.beginPath(); c.ellipse(x,43,r+3,33,.19,PI*1.05,PI*1.74);
    c.strokeStyle = '#ff9973'; c.lineWidth = 2.4; c.stroke();
    c.restore();
  }
  function nozyczki(c,d,a,t,gorne) {
    if (t <= 1500 || t >= 2990) return;
    const f = krok(t,1500,1810), g = krok(t,2710,2990);
    const ruch = krok(t,2040,2280), powrot = krok(t,2380,2600);
    const u = ulozenie(Math.min(t,2710),a);
    const x = pomiedzy(pomiedzy(Math.sin(a.s)*.48,Math.sin(a.s)*.63,ruch),0,powrot);
    const y = pomiedzy(pomiedzy(-.865,-.60,ruch),-.72,powrot);
    const kat = .14 + .63*ruch - .84*powrot;
    const odleglosc = Math.min(...ciecia.map(czas => Math.abs(t-czas)));
    const otwarcie = krok(odleglosc,13,135);
    const wysuw = 115+34*otwarcie;
    c.save();
    c.translate(u.x+u.r*(x*Math.cos(u.kat)-y*Math.sin(u.kat)) + wysuw*Math.cos(kat) + (1-f+g)*780,
                u.y+u.r*(x*Math.sin(u.kat)+y*Math.cos(u.kat)) + wysuw*Math.sin(kat) + 60*(1-f+g));
    c.rotate(kat);
    c.save();
    c.rotate((gorne ? 1 : -1) * (.265 * otwarcie - .016));
    ramie(c,d,gorne);
    c.restore();
    if (gorne) {
      cien(c,d,3);
      koloruj(c,okrag(0,0,12),'#485064');
      c.shadowColor = 'transparent';
      koloruj(c,okrag(0,0,10.4),gradient(c,-6,-9,6,9,['#fff7cd','#cea158','#ffe5a0','#866431']));
      c.rotate(-.8); c.fillStyle = '#735227'; c.fillRect(-6,-1.3,12,2.6);
    }
    c.restore();
  }
  function naklej(c,d,a,t) {
    if (t <= 4000) return;
    function warstwa(start,koniec,zLewej,ksztalt,kolor) {
      if (t < start) return;
      const f = 1-krok(t,start,koniec);
      c.save();
      c.translate((zLewej ? -255 : 210)*f,-495*f);
      c.rotate((zLewej ? -.55 : .8)*f);
      c.scale(238*(1+.18*f),238*(1+.18*f));
      cien(c,d,7+30*f);
      koloruj(c,ksztalt,kolor);
      c.shadowColor = 'transparent';
      if (!zLewej) koloruj(c,a.wzor,a.k.pal[+(a.k.srodek === 'otwor')]);
      c.restore();
    }
    warstwa(4000,4290,true,a.kwiat,a.k.pal[1]);
    warstwa(4210,4500,false,a.srodek,a.k.pal[2]);
  }

  function zaloz(canvas, { spokojnie = false } = {}) {
    const c = canvas.getContext('2d', { willReadFrequently: false });
    let szer, wys, d, kod, czas, a, bufor, znak;
    let zadanie = 0, zakoncz;
    function rozmiar() {
      const gest = Math.max(1,Math.min(3,window.devicePixelRatio || 1));
      const w = Math.round(canvas.clientWidth*gest), h = Math.round(canvas.clientHeight*gest);
      if (!w || !h || (w === szer && h === wys)) return;
      canvas.width = szer = w;
      canvas.height = wys = h;
      d = Math.min(w/800,h/600);
      a = znak = bufor = null;
      return true;
    }

    function rysuj() {
      if (!d) return;
      c.clearRect(0,0,szer,wys);
      const koniec = czas >= 4500;
      if (koniec) {
        const bok = Math.round(238*d/.46);
        if (!znak) znak = Znaki.plotno(kod,bok,1);
        const f = 1-krok(czas,4500,5000);
        const z = Math.round(bok*(1+.018*Math.sin(PI*f)));
        c.drawImage(znak,Math.round((szer-z)/2),Math.round((wys-z)/2 - 3*d*Math.sin(PI*f)),z,z);
        if (czas >= 4820) return;
      }
      c.save();
      c.translate(szer/2,wys/2);
      c.scale(d,d);
      if (!a && czas < 4680) a = przygotuj(Znaki.cechy(kod),d);
      if (!koniec) {
        if (!bufor) bufor = plyta(szer,wys);
        const u = ulozenie(czas,a);
        nozyczki(c,d,a,czas,false);
        papier(c,bufor,d,a,u,czas);
      }
      if (czas >= ciecia[0] && czas < 4680) odpady(c,d,a,czas);
      if (!koniec) {
        nozyczki(c,d,a,czas,true);
        naklej(c,d,a,czas);
      }
      c.restore();
    }
    function ustawCzas(nowy, ms) {
      if (nowy !== kod) {
        kod = nowy;
        a = znak = null;
      }
      czas = Math.min(TRWA,Math.max(0,ms));
      rysuj();
      if (czas === TRWA) a = bufor = null;
    }
    function przerwij() {
      if (zadanie) cancelAnimationFrame(zadanie);
      zadanie = 0;
      if (zakoncz) zakoncz();
      zakoncz = null;
    }
    function klatka(nowy,ms) {
      przerwij();
      rozmiar();
      ustawCzas(nowy,ms);
    }
    function pokaz(nowy) { klatka(nowy,TRWA); }
    function graj(nowy) {
      if (spokojnie) {
        pokaz(nowy);
        return Promise.resolve();
      }
      klatka(nowy,0);
      return new Promise(resolve => {
        zakoncz = resolve;
        const start = performance.now();
        function nastepna(teraz) {
          ustawCzas(nowy,teraz-start);
          if (czas >= TRWA) przerwij();
          else zadanie = requestAnimationFrame(nastepna);
        }
        zadanie = requestAnimationFrame(nastepna);
      });
    }
    const obserwator = new ResizeObserver(() => {
      if (rozmiar() && kod !== undefined) rysuj();
    });
    const piksele = 'devicePixelContentBoxSize' in ResizeObserverEntry.prototype;
    obserwator.observe(canvas, { box: piksele ? 'device-pixel-content-box' : 'content-box' });
    rozmiar();
    return { graj, pokaz, klatka, przerwij };
  }
  return { zaloz, TRWA };
})();
