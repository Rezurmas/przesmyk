// Papierowe przejście w WebGL2. Arkusze są z tego samego modelu co film, więc obraz i film pasują do siebie co do milimetra.
// Jednostka: centymetr. Strona leży na głębokości 0, domek kolegi na 24. Kamera patrzy w głąb.
'use strict';
const Tunel = (() => {
  const CIEN = [-14.7857, 14.7857, -8.317, 8.317], RABCIEN = [-7.2, 7.2, -7.2, 7.2]; // obszary cieni na płaszczyźnie strony
  const D0 = 23, OTWOR = 4.674, SPOKOJ = { x: -6.933, y: -1.2, z: -.336, sk: .9478 };
  // nazwa: [głębokość, lewo, prawo, dół, góra]
  const W = {
    niebo: [27.9, -7.6, 7.6, -2.6, 6.4], slonce: [27.2, -.35, 3.79, -.57, 3.57], chmurki: [26.7, -3, 4.2, .1, 2.8], pola: [25.5, -7.4, 7.4, -3, 1.6], dym0: [24.45, .3, 1.6, 2.2, 3.5], dym1: [24.45, .3, 1.6, 2.2, 3.5], dym2: [24.45, .3, 1.6, 2.2, 3.5],
    laka: [24.4, -6.2, 6.2, -4.2, -.5], wnetrze: [24.39, -.62, .62, -.6, .62], dom: [24, -2.6, 2.6, -1.75, 2.75], plot: [23.1, -4.6, 4.6, -1.95, -.6], ogrod: [22.5, -6.2, 6.2, -4.4, 2.2], a0: [20.4, -5.4, 5.4, -5.4, 5.4], a1: [18.3, -5.4, 5.4, -5.4, 5.4], a2: [16.2, -5.4, 5.4, -5.4, 5.4], smigla: [16.02, -3.85, -1.25, -1.9, .7],
    a3: [14.1, -5.4, 5.4, -5.4, 5.4], a4: [12, -5.4, 5.4, -5.4, 5.4], a5: [9.9, -5.4, 5.4, -5.4, 5.4], a6: [7.8, -5.4, 5.4, -5.4, 5.4], a7: [5.7, -5.4, 5.4, -5.4, 5.4], a8: [3.6, -5.4, 5.4, -5.4, 5.4], a9: [1.4, -5.9, 5.9, -5.9, 5.9], rabek: [-.86, -6.3, 6.3, -6.3, 6.3],
  };
  // te arkusze ciągną się poza swój obraz: brzegowe punkty powtarzają się aż za krawędź ekranu, także na wysokim telefonie
  const DALEJ = (n) => n === 'niebo' || n === 'pola' || n === 'laka' || n === 'ogrod' || /^a\d$/.test(n) ? 1.5 : 0;
  const OSIE = { slonce: [1.72, 1.5], smigla: [-2.55, -.6] };
  const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x)), smooth = (x) => { x = clamp(x); return x * x * (3 - 2 * x); }, seg = (x, a, b) => clamp((x - a) / (b - a));

  // Gładka krzywa przez punkty [p, wartość], bez przestrzelenia
  function krzywa(pk) {
    const n = pk.length, d = [], m = []; for (let i = 0; i < n - 1; i++) d[i] = (pk[i + 1][1] - pk[i][1]) / (pk[i + 1][0] - pk[i][0]);
    m[0] = d[0]; m[n - 1] = d[n - 2]; for (let i = 1; i < n - 1; i++) m[i] = d[i - 1] * d[i] <= 0 ? 0 : 2 / (1 / d[i - 1] + 1 / d[i]);
    return (t) => { if (t <= pk[0][0]) return pk[0][1]; if (t >= pk[n - 1][0]) return pk[n - 1][1]; let i = 0; while (pk[i + 1][0] < t) i++; const h = pk[i + 1][0] - pk[i][0], u = (t - pk[i][0]) / h, v = 1 - u; return (1 + 2 * u) * v * v * pk[i][1] + u * v * v * h * m[i] + u * u * (3 - 2 * u) * pk[i + 1][1] - u * u * v * h * m[i + 1]; };
  }

  // Podróż na drugą stronę, p od 0 (kopertę widać na stronie) do 1 (światło w oknie kolegi)
  const KAM = krzywa([[0, -23], [.07, -23], [.16, -20.4], [.26, -13.6], [.35, -7], [.43, -1.6], [.5, 3], [.57, 7.4], [.64, 11.6], [.71, 15.4], [.78, 18.6], [.85, 21], [.92, 22.75], [.97, 23.5], [1, 23.72]]);
  const KOPERTA = { // położenie w świecie; głębokość wyprzedza kamerę
    x: krzywa([[0, SPOKOJ.x], [.05, -7.25], [.13, -4.6], [.2, -1.5], [.27, .1], [.36, .55], [.46, -.35], [.56, .4], [.66, -.3], [.76, .16], [.85, .02], [.92, 0]]),
    y: krzywa([[0, SPOKOJ.y], [.05, -2.5], [.13, -3.4], [.2, -2.2], [.27, .8], [.36, 5.2], [.46, 9.2], [.56, 13.2], [.66, 17.2], [.76, 20.9], [.85, 23.4], [.9, 24.15], [.95, 24.3]]),
    z: krzywa([[0, SPOKOJ.z], [.05, .2], [.13, 1.3], [.2, .9], [.27, .1], [.36, -.2], [.46, .25], [.56, -.2], [.66, .2], [.76, -.05], [.85, .04], [.92, 0]]),
    sk: krzywa([[0, SPOKOJ.sk], [.05, .96], [.13, .84], [.2, .62], [.27, .44], [.36, .34], [.46, .26], [.56, .2], [.66, .155], [.76, .115], [.85, .086], [.92, .078]]),
    ob: krzywa([[0, 0], [.05, -5], [.13, 9], [.2, 15], [.27, 3], [.36, -9], [.46, 9], [.56, -9], [.66, 10], [.76, -5], [.85, 3], [.92, 0]]),
    od: krzywa([[0, 0], [.05, 8], [.13, -30], [.2, -34], [.27, 10], [.36, 26], [.46, -24], [.56, 24], [.66, -20], [.76, 16], [.85, -6], [.92, 0]]),
    po: krzywa([[0, 0], [.05, -12], [.13, 20], [.2, 30], [.27, -14], [.36, 14], [.46, -14], [.56, 14], [.66, -12], [.76, 12], [.85, -8], [.92, 0]]),
    gi: krzywa([[0, 0], [.05, -.35], [.13, .55], [.2, .7], [.27, -.4], [.36, .4], [.46, -.35], [.56, .35], [.66, -.3], [.76, .3], [.85, -.2], [.92, 0]]),
  };

  const VS = `#version 300 es
  in vec2 a; uniform vec4 uR, uK, uE, uP; uniform float uY; uniform vec3 uO; uniform mat3 uM; uniform vec2 uG; uniform float uD; out vec2 v; out float s;
  void main() {
    vec3 p; s = 1.;
    if (uG.y > .5) {
      vec2 q = (a - .5) * vec2(uR.y - uR.x, uR.w - uR.z); float u = q.x / 4.32, w = q.y / 2.7;
      p = uM * (vec3(q.x, -(1.15 * (u * u - .3) + .55 * u * w) * uG.x, q.y) * uP.w) + uP.xyz;
      vec3 n = uM * normalize(vec3(-uG.x * (2.3 * u + .55 * w) / 4.32, -1., -uG.x * .55 * u / 2.7));
      s = clamp(max(dot(n, vec3(-.205, -.855, .479)), 0.) / .855, 0., 1.);
    } else { vec2 q = mix(uR.xz, uR.yw, a * (1. + 2. * uD) - uD) - uO.xy; float c = cos(uO.z), d = sin(uO.z); q = vec2(c * q.x + d * q.y, c * q.y - d * q.x) + uO.xy; p = vec3(q.x, uY, q.y); }
    float f = uK.w / max(p.y - uK.z, .02); vec2 e = (p.xz - uK.xy) * f + uK.xy * uK.w / ${D0.toFixed(1)};
    v = a * (1. + 2. * uD) - uD; v.y = 1. - v.y; gl_Position = vec4((uE.x + e.x) / uE.z * 2. - 1., 1. - (uE.y - e.y) / uE.w * 2., 0., 1.);
  }`;
  const FS = `#version 300 es
  precision highp float; in vec2 v; in float s; uniform sampler2D t; uniform vec3 uC; uniform vec2 uA; out vec4 o;
  void main() { vec4 c = texture(t, v, uA.y); float k = uC.z < 0. ? 1. : clamp(uC.z - distance(gl_FragCoord.xy, uC.xy) + .5, 0., 1.); o = vec4(c.rgb * mix(vec3(.60, .44, .38), vec3(1.), s), c.a) * uA.x * k; }`;
  const FB = `#version 300 es
  precision highp float; in vec2 v; uniform vec4 uB; uniform vec3 uZ; uniform float uX; out vec4 o;
  void main() { float d = distance(gl_FragCoord.xy, uB.xy) / uB.z, a = clamp(1. - smoothstep(uB.w * 1.5 - .5, uB.w * 1.5, d), 0., 1.) * smoothstep(0., .18, uB.w); a = max(a, uX); o = vec4(uZ * a, a); }`;
  const VB = `#version 300 es
  in vec2 a; out vec2 v; void main() { v = a; gl_Position = vec4(a * 2. - 1., 0., 1.); }`;

  function zaloz(plotno, { baza = 'tunel/', male = false, zloto = [240, 174, 69] } = {}) {
    const gl = plotno.getContext('webgl2', { alpha: true, premultipliedAlpha: true, antialias: false, powerPreference: 'high-performance' }); if (!gl) return null;
    const prog = (vs, fs) => { const p = gl.createProgram(); for (const [t, z] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) { const s = gl.createShader(t); gl.shaderSource(s, z); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s)); gl.attachShader(p, s); } gl.bindAttribLocation(p, 0, 'a'); gl.linkProgram(p); const u = {}; for (let i = 0, n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i < n; i++) { const k = gl.getActiveUniform(p, i).name; u[k] = gl.getUniformLocation(p, k); } return { p, u }; };
    const P = prog(VS, FS), B = prog(VB, FB), NX = 24, NZ = 14, wsp = [], ind = [];
    for (let j = 0; j <= NZ; j++) for (let i = 0; i <= NX; i++) wsp.push(i / NX, j / NZ);
    for (let j = 0; j < NZ; j++) for (let i = 0; i < NX; i++) { const k = j * (NX + 1) + i; ind.push(k, k + 1, k + NX + 1, k + 1, k + NX + 2, k + NX + 1); }
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(wsp), gl.STATIC_DRAW); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(ind), gl.STATIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    const tex = {}, U = { w: 2, h: 2, dpr: 1, cx: 1, cy: 1, s: 50 }; let gotowy = false, zgubiony = false;
    plotno.addEventListener('webglcontextlost', (e) => { e.preventDefault(); zgubiony = true; });

    async function obraz(n) {
      const i = new Image(); i.decoding = 'async'; i.src = `${baza}${n}.webp`; await i.decode();
      const m = male ? await createImageBitmap(i, { resizeWidth: Math.round(i.naturalWidth / 2), resizeHeight: Math.round(i.naturalHeight / 2), resizeQuality: 'high' }) : await createImageBitmap(i).catch(() => i);
      const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, m); gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE); tex[n] = t; m.close?.();
    }
    const wczytaj = async () => { const L = [...Object.keys(W), 'koperta', 'cien', 'cienr']; await Promise.all([0, 1, 2].map(async (k) => { for (let i = k; i < L.length; i += 3) { await obraz(L[i]); await new Promise((r) => setTimeout(r, 0)); } })); gotowy = true; };

    function uklad(u) { Object.assign(U, u); plotno.width = Math.round(U.w * U.dpr); plotno.height = Math.round(U.h * U.dpr); }

    // p: podróż 0..1, t: czas w ms (słońce, wiatrak, dym), mx i my: mysz -1..1
    function rysuj({ p = 0, t = 0, mx = 0, my = 0, koperta = 1 } = {}) {
      if (!gotowy || zgubiony) return false; const g = U.dpr, yc = KAM(p), F = U.s * D0 * g, wsrodku = smooth(seg(p, .06, .36)), cx = (U.cx + (U.w / 2 - U.cx) * wsrodku) * g, cy = (U.cy + (U.h / 2 - U.cy) * wsrodku) * g, ruch = 1 - smooth(seg(p, 0, .3)), kx = mx * .42 * ruch, kz = -my * .28 * ruch;
      const k12 = Math.floor(t / 1000 * 12) / 12, Hpx = plotno.height;
      gl.viewport(0, 0, plotno.width, Hpx); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT); gl.useProgram(P.p); const u = P.u;
      gl.uniform4f(u.uK, kx, kz, yc, F); gl.uniform4f(u.uE, cx, cy, plotno.width, Hpx); const naStronie = yc < -.3, R = naStronie ? OTWOR * F / -yc : -1;
      const kop = { x: KOPERTA.x(p), y: KOPERTA.y(p), z: KOPERTA.z(p), sk: KOPERTA.sk(p) }, ostrosc = Math.max(.6, (p < .02 ? 30 : kop.y - yc)), rozm = (y) => { const d = Math.max(.05, y - yc), c = .012 * F * Math.abs(1 / d - 1 / ostrosc) * smooth(seg(p, .02, .2)); return Math.min(3, Math.log2(1 + c * .55)); };
      const arkusz = (n, y, alfa = 1, dx = 0) => {
        const d = y - yc; if (d < .12 || !tex[n]) return; const w = W[n], o = OSIE[n], kat = n === 'slonce' ? (5 * k12) % 30 : n === 'smigla' ? (-30 * k12) % 90 : 0;
        gl.uniform4f(u.uR, w[1] + dx, w[2] + dx, w[3], w[4]); gl.uniform1f(u.uY, y); gl.uniform3f(u.uO, o ? o[0] : 0, o ? o[1] : 0, kat * Math.PI / 180); gl.uniform2f(u.uG, 0, 0); gl.uniform1f(u.uD, DALEJ(n));
        if (y > .5 && naStronie) gl.uniform3f(u.uC, cx, Hpx - cy, R); else gl.uniform3f(u.uC, 0, 0, -1);
        gl.uniform2f(u.uA, alfa * smooth(seg(d, .12, .5)), rozm(y)); gl.bindTexture(gl.TEXTURE_2D, tex[n]); gl.drawElements(gl.TRIANGLES, ind.length, gl.UNSIGNED_SHORT, 0);
      };
      const plama = (n, w, o) => { // cień leżący płasko na stronie
        if (o <= 0 || !tex[n] || yc > -.2) return; gl.uniform4f(u.uR, w[0], w[1], w[2], w[3]); gl.uniform1f(u.uY, 0); gl.uniform3f(u.uO, 0, 0, 0); gl.uniform2f(u.uG, 0, 0); gl.uniform1f(u.uD, 0); gl.uniform3f(u.uC, 0, 0, -1); gl.uniform2f(u.uA, o, 0); gl.bindTexture(gl.TEXTURE_2D, tex[n]); gl.drawElements(gl.TRIANGLES, ind.length, gl.UNSIGNED_SHORT, 0);
      };
      const list = () => {
        const a = KOPERTA.po(p) * Math.PI / 180, b = KOPERTA.ob(p) * Math.PI / 180, c = KOPERTA.od(p) * Math.PI / 180, [sa, ca, sb, cb, sc, cc] = [Math.sin(a), Math.cos(a), Math.sin(b), Math.cos(b), Math.sin(c), Math.cos(c)];
        // obrót: najpierw pochylenie (x), potem przechył w kadrze (y), potem odchylenie (z); kolumny macierzy
        gl.uniformMatrix3fv(u.uM, false, [cc * cb, sc * cb, -sb, cc * sb * sa - sc * ca, sc * sb * sa + cc * ca, cb * sa, cc * sb * ca + sc * sa, sc * sb * ca - cc * sa, cb * ca]);
        gl.uniform1f(u.uD, 0); gl.uniform4f(u.uR, -4.5, 4.5, -3.1, 3.1); gl.uniform4f(u.uP, kop.x, kop.y, kop.z, kop.sk / SPOKOJ.sk); gl.uniform2f(u.uG, KOPERTA.gi(p), 1); gl.uniform3f(u.uC, cx, Hpx - cy, kop.y > .2 && naStronie ? R : -1); gl.uniform2f(u.uA, koperta * (1 - seg(p, .955, .975)), 0);
        gl.bindTexture(gl.TEXTURE_2D, tex.koperta); gl.drawElements(gl.TRIANGLES, ind.length, gl.UNSIGNED_SHORT, 0);
      };
      const dym = 'dym' + (((Math.floor(t / 200) % 3) + 3) % 3); let byla = false;
      for (const n of Object.keys(W)) {
        const y = W[n][0]; if (n.startsWith('dym') && n !== dym) continue; if (!byla && kop.y > y) { list(); byla = true; }
        if (n === 'rabek' && tex.cienr) plama('cienr', RABCIEN, 1 - seg(p, .05, .2));
        arkusz(n, n === 'rabek' ? y + .78 * smooth(seg(p, .05, .22)) : y, 1, n === 'chmurki' ? .1 * Math.sin(k12 / 6 * Math.PI * 2) : 0);
      }
      if (p < .12 && koperta > 0) plama('cien', CIEN, (1 - seg(p, 0, .07)) * koperta);
      if (!byla) list();
      const bl = seg(p, .84, .985); if (bl > 0) { gl.useProgram(B.p); gl.uniform4f(B.u.uB, cx, Hpx - cy, Math.hypot(plotno.width, Hpx) / 2, bl * bl * 1.05); const k = smooth(seg(p, .925, 1)), z = [255, 236, 176].map((v, i) => (v + (zloto[i] - v) * k) / 255); gl.uniform3f(B.u.uZ, z[0], z[1], z[2]); gl.uniform1f(B.u.uX, smooth(seg(p, .955, 1))); gl.drawElements(gl.TRIANGLES, ind.length, gl.UNSIGNED_SHORT, 0); }
      return true;
    }
    return { wczytaj, uklad, rysuj, get gotowy() { return gotowy && !zgubiony; }, U, gl };
  }
  return { zaloz, KAM, KOPERTA, W, D0, krzywa };
})();
