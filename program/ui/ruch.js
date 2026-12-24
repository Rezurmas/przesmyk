// Przesmyk, makieta ruchu. Rysuje dwa pulpity stykające się ramkami i list przechodzący z jednego na drugi.
// Układ: u = odległość od krawędzi z przejściem w głąb pulpitu, v = wysokość względem osi przejścia (px przy skali 1).
'use strict';
const Ruch = (() => {
  const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
  const mix = (a, b, t) => a + (b - a) * t;
  const seg = (t, a, b) => clamp((t - a) / (b - a));
  const smooth = (t) => t * t * (3 - 2 * t);
  const sstep = (a, b, x) => smooth(seg(x, a, b));
  // Krzywa Beziera jak w CSS
  const bez = (x1, y1, x2, y2) => (x) => {
    if (x <= 0) return 0; if (x >= 1) return 1;
    let t = x;
    for (let i = 0; i < 6; i++) {
      const c = 3 * x1 * t * (1 - t) ** 2 + 3 * x2 * t * t * (1 - t) + t ** 3 - x;
      const d = 3 * x1 * (1 - t) * (1 - 3 * t) + 3 * x2 * t * (2 - 3 * t) + 3 * t * t;
      if (Math.abs(d) < 1e-5) break; t = clamp(t - c / d);
    }
    return 3 * y1 * t * (1 - t) ** 2 + 3 * y2 * t * t * (1 - t) + t ** 3;
  };
  const E = { otw: bez(.22, .8, .24, 1), skl: bez(.6, 0, .3, 1), wyj: bez(.16, 1, .3, 1), dom: bez(.4, 0, .35, 1) };

  // ---------- shadery ----------
  const WSPOLNE = `#version 300 es
precision highp float;
uniform vec4 uScr; uniform float uSide,uS,uCy;
uniform vec4 uPW,uPH;          // szerokości i połówki wysokości: wolny brzeg wargi, jej wnętrze, arkusz 2, arkusz 3
uniform vec4 uHit;             // przód koperty, tył koperty, jej wysokość, siła garbu
uniform vec3 uWz,uK1,uK2;       // rodzaj ząbków, ile, jak głębokie; kolory arkuszy
uniform vec4 uTen;             // w: drganie serwetki po przejściu listu
uniform sampler2D uTex;
in vec2 vP; out vec4 o;
const float PI=3.14159265;
const vec3 L=vec3(-.4726,-.5907,.6540);
vec3 lin(vec3 c){return pow(max(c,0.),vec3(2.2));}
vec3 sr(vec3 c){return pow(max(c,0.),vec3(1./2.2));}
float hash(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
float noi(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+vec2(1,1)),f.x),f.y);}
float wlokna(vec2 p){return (noi(p*vec2(.95,.16))+noi(p.yx*vec2(.8,.13)+19.)+noi(p*.045)*1.2)/3.2-.5;}
float F(float q,float ex){return pow(max(0.,1.-q*q),ex);}
float el(vec2 p,float W,float H){W=max(W,.5);H=max(H,.5);vec2 q=p/vec2(W,H);float r=length(q),g=length(p/vec2(W*W,H*H));return r<1e-3?-min(W,H):(r-1.)*r/max(g,1e-5);}
float zab(float f){ // ząbki wycinanki: 0 okrągłe, 1 ostre, 2 płaskie, 3 rozcięte
  float x=abs(sin(f*uWz.y)); if(uWz.x<.5)return 1.-x; if(uWz.x<1.5)return abs(fract(f*uWz.y/PI)*2.-1.);
  if(uWz.x<2.5)return 1.-smoothstep(.30,.52,x); return clamp(1.-x+.75*smoothstep(.86,1.,x),0.,1.);
}
float otw(vec2 p,int i){ // 0 brzeg papieru, 1 otwór, 2 do 4 coraz głębsze arkusze
  if(i<2)return i==0?el(p,uPW.x,uPH.x):el(p,uPW.y,uPH.y);
  float W=i==2?uPW.z:i==3?uPW.w:uPW.w-(uPW.z-uPW.w)*.95, H=i==2?uPH.z:i==3?uPH.w:uPH.w-(uPH.z-uPH.w)*.95, k=clamp(uPW.x/124.,0.,1.);
  if(W<=0.)return 99.; float sh=(i==2?7.:i==3?17.:30.)*k; vec2 q=p+vec2(sh,0.); W+=sh;
  return el(q,W,H)-(zab(atan(q.y/H,q.x/W)+(i==3?1.5708/uWz.y:0.))-.5)*uWz.z*clamp(W/40.,0.,1.)*(i==2?1.:.8)*k;
}
float gau(float x,float s){float q=x/s;return exp(-.5*q*q);}
float garb(float u,float v){
  float pion=1.-smoothstep(36.,74.,abs(v-uHit.z));
  float lo=min(uHit.x,uHit.y), hi=max(uHit.x,uHit.y);
  float korpus=smoothstep(lo-14.,lo+12.,u)*(1.-smoothstep(hi-10.,hi+14.,u));
  return pion*(7.*gau(u-uHit.x,17.)+4.5*korpus)*uHit.w;
}
`;
  const VERT = `#version 300 es
in vec2 aP; uniform vec2 uRes; uniform vec4 uScr; out vec2 vP;
void main(){ vP=aP*uScr.zw; vec2 q=(uScr.xy+vP)/uRes*2.-1.; gl_Position=vec4(q.x,-q.y,0,1); }`;

  // Tło: pulpit, cień listu, wnętrze przejścia
  const F_TLO = WSPOLNE + `
uniform vec4 uObj,uObj2;       // środek i połówki listu; obrót, wysokość nad pulpitem, siła, promień
float sdRB(vec2 p,vec2 b,float r){vec2 q=abs(p)-b+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
float cien(vec2 p,float dz){
  float z=max(uObj2.y-dz,1.); vec2 of=vec2(.30,.85)*z*uS; float bl=(3.5+z*.95)*uS;
  vec2 q=p-uObj.xy-of; float c=cos(uObj2.x),s=sin(uObj2.x); q=vec2(c*q.x+s*q.y,-s*q.x+c*q.y);
  float sd=sdRB(q,uObj.zw,uObj2.w);
  float a=1.-smoothstep(-bl,bl,sd);
  return a*a*mix(.42,.26,clamp(z/34.,0.,1.))*uObj2.z;
}
void main(){
  float d=(uSide>0.?uScr.z-vP.x:vP.x)/uS, v=(vP.y-uCy)/uS;
  vec3 c=vec3(0.); float kr=0.;
  vec2 p=vec2(d,v); float s0=otw(p,0);
  if(s0<1.5 && uPW.x>.4){
    float s1=otw(p,1), s2=otw(p,2), s3=otw(p,3), s4=otw(p,4), kk=clamp(uPW.x/124.,0.,1.);
    vec3 cieplo=lin(vec3(.929,.722,.475)), k1=lin(uK1), k2=lin(uK2);
    k1=mix(vec3(dot(k1,vec3(.30,.59,.11))),k1,.80); k2=mix(vec3(dot(k2,vec3(.30,.59,.11))),k2,.68);
    vec2 sw=vec2(-uSide*2.6,5.2), z=p+vec2(18.*kk+3.,0.); // cień pada w dół w prawo; światło stoi za ramką
    float g=length(z*vec2(1.,.60)), blask=exp(-max(g-18.*kk,0.)/(5.+30.*kk));
    vec3 w=mix(lin(vec3(.188,.137,.165))*.75,cieplo*1.10,blask*.96); w=mix(w,lin(vec3(1.,.925,.765)),pow(blask,5.)*.85);
    w*=1.-.45*smoothstep(-7.,5.,otw(p-sw*1.2,4))*(1.-blask*.5);
    vec3 a4=k1*.20*(1.+.16*wlokna(p*1.9+13.)); a4+=cieplo*(.42*exp(-max(s4,0.)/1.8)*blask+.20*blask*exp(-max(s4,0.)/16.));
    a4*=1.-.50*smoothstep(-8.,5.,otw(p-sw*1.1,3)); w=mix(w,a4,smoothstep(-.6,.6,s4));
    vec3 a3=k2*.46*(1.+.16*wlokna(p*1.7+40.)); a3+=cieplo*(.34*exp(-max(s3,0.)/1.7)*blask+.12*blask*exp(-max(s3,0.)/16.));
    a3*=1.-.52*smoothstep(-8.,5.,otw(p-sw,2))-.22*exp(s2/2.6); w=mix(w,a3,smoothstep(-.6,.6,s3));
    vec3 a2=k1*.86*(1.+.16*wlokna(p*1.5+80.)); a2+=cieplo*(.16*exp(-max(s2,0.)/1.6)*blask+.05*blask);
    a2*=1.-.55*smoothstep(-9.,6.,otw(p-sw*1.6,1))-.30*exp(s1/3.2); w=mix(w,a2,smoothstep(-.6,.6,s2));
    kr=smoothstep(2.2,.8,s1); c=sr(w); // reszta zostaje przezroczysta
  }
  float dz=s0<0.&&otw(p,1)<0.?-6.:0.;
  float ci=cien(vP,dz);
  o=vec4(c*kr*(1.-ci),kr+(1.-kr)*ci);
}`;

  // Warga: brzeg przejścia odwinięty na pulpit i wycięty jak serwetka. Zawsze nad listem, więc przez dziurki widać, jak list sunie pod spodem.
  const F_WARGA = WSPOLNE + `
const float NL=36.;
float sila(){return clamp(uPW.x/104.,0.,1.15);}
float skala(){return clamp((uPW.x-uPW.y)/30.,0.,1.);}
float kropla(vec2 p,float r1,float r2,float h){p.x=abs(p.x);float b=(r1-r2)/h,a=sqrt(1.-b*b),k=dot(p,vec2(-b,a));if(k<0.)return length(p)-r1;if(k>a*h)return length(p-vec2(0,h))-r2;return dot(p,vec2(a,b))-r1;}
float sdM(vec2 p,float wyp){ // odległość ze znakiem od papieru serwetki: ujemna w papierze
  float k=skala(), f=atan(p.y/uPH.x,p.x/uPW.x), kr=2.*PI/NL, ds=sqrt(uPW.x*uPW.x*sin(f)*sin(f)+uPH.x*uPH.x*cos(f)*cos(f));
  float s0=otw(p,0)-wyp, s1=otw(p,1), g=-s0;
  float nr=floor(f/kr+.5), h1=hash(vec2(nr,3.1))-.5, h2=hash(vec2(nr,7.7))-.5; // cięte ręką: każdy ząbek trochę inny
  float a=(fract(f/kr+.5)-.5)*kr*ds, sz=kr*ds*.5;
  float brz=s0+(3.6+1.1*h1)*k*(1.-sqrt(max(0.,1.-pow(min(abs(a)/sz,1.),2.)))), m=max(brz,-s1);
  float dz=smoothstep(.40,.72,k);
  if(dz>0.){ float r=dz*min(1.,sz/10.), g2=g-(8.+h2*1.1)*k; vec2 q=vec2(a+h1*.14*g2+h2*.7,g2); m=max(m,-kropla(q,(2.75+.35*h1)*r*k+.01,.75*r*k,(9.+1.6*h2)*k)); }
  return m;
}
float ten(vec2 p){float s0=otw(p,0),s1=otw(p,1);return clamp(s1/max(s1-s0,.01),0.,1.);}
float Zw(vec2 p){ // zagięcie przy otworze, dalej prawie płasko, wolny brzeg lekko uniesiony
  float t=ten(p),g=skala(); return g*(3.8*smoothstep(-.10,.34,t)+3.*t*t)+(garb(p.x,p.y)*smoothstep(0.,.25,t)+uTen.w*t)*sila();
}
float sw(float j){return j>0.?1.+.42*j:1./(1.-1.1*j);} // matowy papier: miękkie światła, cienie bez czerni
void main(){
  float d=(uSide>0.?uScr.z-vP.x:vP.x)/uS, v=(vP.y-uCy)/uS; vec2 p=vec2(d,v);
  if(uPW.x<.4){o=vec4(0);return;}
  float A=sila(), nac=garb(d,v), wyp=3.2*clamp(nac/9.,0.,1.)*A, s0=otw(p,0)-wyp, s1=otw(p,1);
  if(s0>40.){o=vec4(0);return;}
  float m=sdM(p,wyp), aa=.55/uS*1.2, maska=smoothstep(aa,-aa,m);
  // cień serwetki na pulpit i na przechodzący list, przesunięty zgodnie ze światłem
  float tip=(3.2+nac)*A*(.35+.65*skala()); vec2 of=vec2(-uSide*.42,.9)*(1.+tip*.62);
  float x=max(m,0.), cs=.24*exp(-x/1.8)+.27*(1.-smoothstep(-2.-tip*.45,3.5+tip*1.0,sdM(p-of,wyp)));
  float cw=s1<0.?.42*exp(s1/4.5)+.18*exp(s1/16.):0.;
  float cien=(s1>=0.?cs*min(A*1.6,1.):cw)*smoothstep(0.,6.,uPW.x);
  if(maska<.002){o=vec4(vec3(.11,.075,.05)*cien,cien);return;}
  float h=.7;
  vec2 gr=vec2(Zw(p+vec2(h,0))-Zw(p-vec2(h,0)),Zw(p+vec2(0,h))-Zw(p-vec2(0,h)))/(2.*h);
  vec3 N=normalize(vec3(uSide*gr.x,-gr.y,1.));
  float t=ten(p), jas=dot(N,L)-L.z, fib=wlokna(p*1.6);
  vec3 c=lin(vec3(.966,.940,.890))*(1.+.15*fib)*sw(jas)*mix(.70,1.,smoothstep(0.,.20,t));
  // grubość papieru: jasna krawędź od światła, ciemniejsza po drugiej stronie
  vec2 sl=vec2(uSide*.62,-.78)*.62; float kj=smoothstep(-.55,.25,sdM(p+sl,wyp)), kc=smoothstep(-.55,.25,sdM(p-sl,wyp));
  c=mix(c,lin(vec3(1.,.995,.982)),.80*kj); c*=1.-.30*kc*(1.-kj);
  vec3 cc=vec3(.11,.075,.05)*cien;
  o=vec4(mix(cc,sr(c),maska),mix(cien,1.,maska));
}`;

  // List: siatka z zagięciami
  const V_LIST = `#version 300 es
in vec3 aPoz; in vec3 aN; in vec4 aK; in vec4 aR; uniform vec2 uRes; out vec3 vN; out vec4 vK; out vec4 vR;
void main(){ vN=aN; vK=aK; vR=aR; vec2 q=aPoz.xy/uRes*2.-1.; gl_Position=vec4(q.x,-q.y,-aPoz.z/2000.,1); }`;
  const F_LIST = WSPOLNE.replace('in vec2 vP; out vec4 o;', 'out vec4 o;') + `
in vec3 vN; in vec4 vK; in vec4 vR; // vK: współrzędne na rozłożonej kartce i w płaszczyźnie koperty; vR: odległość od własnego brzegu, panel, rozłożenie, kąt klapy
uniform float uAlfa,uMrok,uKlapa,uZgiecia; // uKlapa: kąt górnej klapy
float sdRB(vec2 p,vec2 b,float r){vec2 q=abs(p)-b+r;return length(max(q,0.))+min(max(q.x,q.y),0.)-r;}
float sdT(vec2 p,vec2 a,vec2 b,vec2 c){vec2 e0=b-a,e1=c-b,e2=a-c,v0=p-a,v1=p-b,v2=p-c;
 vec2 q0=v0-e0*clamp(dot(v0,e0)/dot(e0,e0),0.,1.),q1=v1-e1*clamp(dot(v1,e1)/dot(e1,e1),0.,1.),q2=v2-e2*clamp(dot(v2,e2)/dot(e2,e2),0.,1.);
 float s=sign(e0.x*e2.y-e0.y*e2.x);vec2 d=min(min(vec2(dot(q0,q0),s*(v0.x*e0.y-v0.y*e0.x)),vec2(dot(q1,q1),s*(v1.x*e1.y-v1.y*e1.x))),vec2(dot(q2,q2),s*(v2.x*e2.y-v2.y*e2.x)));return -sqrt(d.x)*sign(d.y);}
void main(){
  vec3 N=normalize(vN); bool srodek=N.z>0.; if(!srodek)N=-N;
  float panel=vR.y, m=vR.z, kat=vR.w;
  vec3 wn=lin(vec3(1.,.988,.961)), ze=lin(panel>.5&&panel<1.5?vec3(.929,.896,.832):panel>2.5&&panel<3.5?vec3(.949,.925,.876):vec3(.962,.942,.900));
  vec3 c=srodek?wn:ze;
  c*=1.+.055*wlokna(vK.xy*1.35);
  { float j=dot(N,L)-L.z; c*=j>0.?1.+.40*j:1./(1.-.52*j); }
  // cień klapy na spodzie koperty
  if(panel<.5||panel>1.5){ float zam=smoothstep(1.7,3.1,uKlapa);
    float s=sdT(vK.zw-vec2(1.2,3.2),vec2(-88,-52),vec2(88,-52),vec2(0,14));
    c*=1.-.30*zam*(1.-smoothstep(-3.,5.5,s)); }
  if(panel<.5) c*=1.-.10*smoothstep(1.7,3.1,uKlapa)*smoothstep(60.,10.,abs(vK.x)*.6+abs(vK.y));
  float skz=sdRB(vK.xy,vec2(176,104),12.), ska=sdRB(vK.zw,vec2(88,52),4.);
  float a=1.; if(m>.5) a=clamp(.5-skz*uS,0.,1.); else if(panel<.5) a=clamp(.5-ska*uS,0.,1.);
  // zagięcia i cienka krawędź, która trzyma sylwetkę na białym tle
  float wlasny=smoothstep(1.5,.3,vR.x)*(1.-m);
  float zewn=mix(smoothstep(-1.6,-.4,ska),smoothstep(-1.6,-.4,skz),step(.5,m));
  c=mix(c,lin(vec3(.725,.663,.565)),clamp(wlasny*.60+zewn*.62,0.,.7));
  float zgx=1.-smoothstep(.4,2.6,abs(abs(vK.x)-88.)), zgy=1.-smoothstep(.4,2.6,abs(abs(vK.y)-52.));
  c*=1.-uZgiecia*max(zgx,zgy)*m;
  c*=1.-uMrok;
  o=vec4(sr(c)*a,a)*uAlfa;
}`;

  // Obrazek (wycinanka, wysuwający się plik)
  const V_OBR = `#version 300 es
in vec4 aQ; uniform vec2 uRes; out vec2 vT; void main(){ vT=aQ.zw; vec2 q=aQ.xy/uRes*2.-1.; gl_Position=vec4(q.x,-q.y,0,1); }`;
  const F_OBR = `#version 300 es
precision highp float; in vec2 vT; out vec4 o; uniform sampler2D uTex; uniform float uAlfa,uCien;
void main(){ if(uCien>0.){ float a=0.; for(int i=-3;i<=3;i++)for(int j=-3;j<=3;j++)a+=texture(uTex,vT+vec2(i,j)*.016).a; a/=49.; o=vec4(vec3(.13,.09,.06)*a,a)*uCien*uAlfa; return; } o=texture(uTex,vT)*uAlfa; }`;

  let gl, cv, P = {}, buf = {}, W = 0, H = 0, dpr = 1, S = 1;
  const scr = [{ side: 1 }, { side: -1 }], tex = { pul: [], zn: {}, plik: null };
  let naKlatke = () => {};

  function prog(vs, fs, attrs) {
    const p = gl.createProgram();
    for (const [t, s] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
      const sh = gl.createShader(t); gl.shaderSource(sh, s); gl.compileShader(sh);
      if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(sh));
      gl.attachShader(p, sh);
    }
    attrs.forEach((a, i) => gl.bindAttribLocation(p, i, a));
    gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    const u = {}; const n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS);
    for (let i = 0; i < n; i++) { const nm = gl.getActiveUniform(p, i).name; u[nm] = gl.getUniformLocation(p, nm); }
    return { p, u };
  }
  function texFrom(src, old) {
    const t = old || gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, src);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return t;
  }
  function init(canvas) {
    cv = canvas; gl = cv.getContext('webgl2', { alpha: true, antialias: true, premultipliedAlpha: true, preserveDrawingBuffer: true });
    if (!gl) return false;
    P.tlo = prog(VERT, F_TLO, ['aP']); P.war = prog(VERT, F_WARGA, ['aP']);
    P.lis = prog(V_LIST, F_LIST, ['aPoz', 'aN', 'aK', 'aR']); P.obr = prog(V_OBR, F_OBR, ['aQ']);
    buf.q = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, buf.q); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    buf.l = gl.createBuffer(); buf.li = gl.createBuffer(); buf.o = gl.createBuffer();
    return true;
  }

  // ---------- siatka listu ----------
  const NX = 18, NY = 10, VS = 14;
  let idx = null;
  function siatka(x0, y0, o) {
    const pan = 5, vert = new Float32Array(pan * (NX + 1) * (NY + 1) * VS); let k = 0;
    if (!idx) {
      const a = []; for (let p = 0; p < pan; p++) { const b = p * (NX + 1) * (NY + 1); for (let j = 0; j < NY; j++) for (let i = 0; i < NX; i++) { const q = b + j * (NX + 1) + i; a.push(q, q + 1, q + NX + 1, q + 1, q + NX + 2, q + NX + 1); } }
      idx = new Uint16Array(a); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, buf.li); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, idx, gl.STATIC_DRAW);
    }
    const q = o.q, eT = E.skl(seg(q, 0, .5)), eS = E.skl(seg(q, .2, .78)), eB = E.skl(seg(q, .42, 1));
    const cr = Math.cos(o.rot), sr = Math.sin(o.rot), cy = Math.cos(o.ty), sy = Math.sin(o.ty), f = 900, sc = o.sc * S;
    const out = (X, Y, Z, nx, ny, nz, kx, ky, px, py, d, pn, m, kat) => {
      // ugięcie całej kartki od pędu
      const kap = o.bend * (1 - .55 * q); const zz = Z - kap * X * X / 7744; nx += 2 * kap * X / 7744 * nz;
      let x = X * cy + zz * sy, z = -X * sy + zz * cy; const nnx = nx * cy + nz * sy, nnz = -nx * sy + nz * cy;
      const y = Y * cr + x * sr, xx = x * cr - Y * sr, nny = ny * cr + nnx * sr, nxx = nnx * cr - ny * sr;
      const pr = f / (f - z - o.z * .55);
      const w = [x0 + xx * sc * pr, y0 + y * sc * pr, z + 20, nxx, nny, nnz, kx, ky, px, py, d, pn, m, kat];
      vert.set(w, k); k += VS; return w;
    };
    for (let j = 0; j <= NY; j++) for (let i = 0; i <= NX; i++) { const s = i / NX * 2 - 1, r = j / NY * 2 - 1; out(s * 88, r * 52, 0, 0, 0, 1, s * 88, r * 52, s * 88, r * 52, 99, 0, q, Math.PI * (1 - eT)); }
    // klapy: górna, lewa, dolna, prawa. Zamknięte są trójkątem, otwarte łączą się w prostokąt.
    const fl = [
      { n: 1, h: [0, -52], d: [0, -1], t: [1, 0], w0: 88, l0: 66, l1: 52, e1: 176, e: eT, lay: 2.4, cur: .5 },
      { n: 2, h: [-88, 0], d: [-1, 0], t: [0, 1], w0: 52, l0: 86, l1: 88, e1: 104, e: eS, lay: 1.6, cur: .25 },
      { n: 3, h: [0, 52], d: [0, 1], t: [1, 0], w0: 88, l0: 60, l1: 52, e1: 176, e: eB, lay: .8, cur: .35 },
      { n: 4, h: [88, 0], d: [1, 0], t: [0, 1], w0: 52, l0: 86, l1: 88, e1: 104, e: eS, lay: 1.6, cur: .25 }];
    let tip = null;
    for (const c of fl) {
      const th = Math.PI * (1 - c.e), l = mix(c.l0, c.l1, c.e), cu = c.cur * Math.sin(Math.PI * c.e);
      let a = 0, z = c.lay * (1 - c.e);
      for (let j = 0; j <= NY; j++) {
        const r = j / NY, tr = th - cu * (r - .5); if (j) { a += Math.cos(tr) * l / NY; z += Math.sin(tr) * l / NY; }
        const wz = c.w0 * Math.pow(1 - Math.pow(r, 1.35), .82), wo = mix(c.w0, c.e1, clamp(a / c.l1)) + 1.6 * r * c.e, w = mix(wz, wo, sstep(.34, .60, c.e)); // kształt klapy zmienia się, gdy stoi na sztorc i tego nie widać
        const nx = -c.d[0] * Math.sin(tr), ny = -c.d[1] * Math.sin(tr), nz = Math.cos(tr);
        for (let i = 0; i <= NX; i++) {
          const s = i / NX * 2 - 1, X = c.h[0] + c.t[0] * s * w + c.d[0] * a, Y = c.h[1] + c.t[1] * s * w + c.d[1] * a;
          const kx = c.h[0] + c.t[0] * s * wo + c.d[0] * c.l1 * r, ky = c.h[1] + c.t[1] * s * wo + c.d[1] * c.l1 * r;
          const dist = Math.min((1 - Math.abs(s)) * w, (1 - r) * l + (r > .98 ? 0 : .2));
          const v = out(X, Y, z, nx, ny, nz, kx, ky, X, Y, dist, c.n, c.e, th);
          if (c.n === 1 && i === NX / 2 && j === NY - 2) tip = { x: v[0], y: v[1], nz: v[5], k: r };
        }
      }
    }
    return { vert, tip, klapa: Math.PI * (1 - eT) };
  }

  // ---------- stan ----------
  const nowyPortal = () => ({ o: 0, W: 118, H: 160, hitF: -999, hitB: -999, hy: 0, hit: 0, drg: 0 });
  const st = { por: [nowyPortal(), nowyPortal()], list: [null, null], plik: [null, null], zn: [null, null], tekst: [0, 0] };
  const reset = () => { st.zn = [null, null]; st.por = [nowyPortal(), nowyPortal()]; st.list = [null, null]; st.plik = [null, null]; st.tekst = [0, 0]; };

  function portalU(p) {
    const w = (x) => sstep(.03, 1, x), h = (x) => sstep(0, .72, x), W = p.W * w(p.o), H = mix(p.H * .15, p.H, h(p.o));
    const g = Math.min(30, W * .265), W1 = W - g, H1 = Math.max(3, H - g * .95), o1 = w(clamp(p.o * 1.12 - .10)), o2 = w(clamp(p.o * 1.2 - .19));
    const W2 = Math.max(0, W1 - W * .165) * o1, H2 = Math.max(2, H1 - H * .125), W3 = Math.max(0, W1 - W * .335) * o2, H3 = Math.max(1, H1 - H * .265);
    return { W: [W, W1, W2, W3], H: [H, H1, H2, H3] };
  }
  const ZAB = { okragly: 0, ostry: 1, plaski: 2, rozciety: 3 }, hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
  function motyw(i, c) { scr[i].motyw = { k1: hex(c.pal[0]), k2: hex(c.pal[1]), wz: [ZAB[c.konc], { 4: 8, 5: 9, 6: 10, 8: 12 }[c.n], c.konc === 'ostry' ? 5.5 : 5] }; }

  function ustawEkran(pr, i) {
    const s = scr[i], p = st.por[i], u = portalU(p); gl.useProgram(pr.p);
    gl.uniform2f(pr.u.uRes, W, H); gl.uniform4f(pr.u.uScr, s.x, s.y, s.w, s.h); gl.uniform1f(pr.u.uSide, s.side); gl.uniform1f(pr.u.uS, S);
    gl.uniform1f(pr.u.uCy, s.cy);
    gl.uniform4fv(pr.u.uPW, u.W); gl.uniform4fv(pr.u.uPH, u.H);
    if (pr.u.uHit) gl.uniform4f(pr.u.uHit, p.hitF, p.hitB, p.hy, p.hit);
    if (pr.u.uTen) gl.uniform4f(pr.u.uTen, 0, 0, 0, p.drg);
    const m = s.motyw; if (m) { gl.uniform3fv(pr.u.uK1, m.k1); gl.uniform3fv(pr.u.uK2, m.k2); gl.uniform3fv(pr.u.uWz, m.wz); }
    gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, tex.pul[i]); if (pr.u.uTex) gl.uniform1i(pr.u.uTex, 0);
  }
  const quad = () => { gl.bindBuffer(gl.ARRAY_BUFFER, buf.q); gl.enableVertexAttribArray(0); for (const a of [1, 2, 3]) gl.disableVertexAttribArray(a); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0); gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4); };
  const naX = (i, u) => { const s = scr[i]; return s.side > 0 ? s.x + s.w - u * S : s.x + u * S; };

  function obrazek(t, c, e1, e2, alfa, cien = 0) { // c środek, e1 i e2 półosie
    const v = new Float32Array([c[0] - e1[0] - e2[0], c[1] - e1[1] - e2[1], 0, 0, c[0] + e1[0] - e2[0], c[1] + e1[1] - e2[1], 1, 0, c[0] - e1[0] + e2[0], c[1] - e1[1] + e2[1], 0, 1, c[0] + e1[0] + e2[0], c[1] + e1[1] + e2[1], 1, 1]);
    gl.useProgram(P.obr.p); gl.uniform2f(P.obr.u.uRes, W, H); gl.uniform1f(P.obr.u.uAlfa, alfa); gl.uniform1f(P.obr.u.uCien, cien);
    gl.bindTexture(gl.TEXTURE_2D, t); gl.uniform1i(P.obr.u.uTex, 0);
    gl.bindBuffer(gl.ARRAY_BUFFER, buf.o); gl.bufferData(gl.ARRAY_BUFFER, v, gl.DYNAMIC_DRAW); gl.enableVertexAttribArray(0); for (const a of [1, 2, 3]) gl.disableVertexAttribArray(a);
    gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 0, 0); gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  function rysujList(i, o) {
    const s = scr[i], x0 = naX(i, o.u), y0 = s.y + s.cy + o.y * S, g = siatka(x0, y0, o);
    gl.useProgram(P.lis.p); const u = P.lis.u; gl.uniform2f(u.uRes, W, H); if (u.uS) gl.uniform1f(u.uS, S * o.sc); gl.uniform1f(u.uAlfa, o.alfa); gl.uniform1f(u.uMrok, o.mrok || 0); gl.uniform1f(u.uKlapa, g.klapa); gl.uniform1f(u.uZgiecia, o.zg ?? .045);
    gl.bindBuffer(gl.ARRAY_BUFFER, buf.l); gl.bufferData(gl.ARRAY_BUFFER, g.vert, gl.DYNAMIC_DRAW);
    [[0, 3, 0], [1, 3, 12], [2, 4, 24], [3, 4, 40]].forEach(([a, n, of]) => { gl.enableVertexAttribArray(a); gl.vertexAttribPointer(a, n, gl.FLOAT, false, VS * 4, of); });
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, buf.li);
    gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL); gl.clear(gl.DEPTH_BUFFER_BIT);
    gl.drawElements(gl.TRIANGLES, idx.length, gl.UNSIGNED_SHORT, 0); gl.disable(gl.DEPTH_TEST);
    // wycinanka: najpierw zamknięcie koperty, potem znak nadawcy w nagłówku
    if (o.znak && tex.zn[o.znak]) {
      const k = E.skl(seg(o.q, .03, .66)), hx = x0 + (-176 + 32) * S * o.sc, hy = y0 + (-104 + 31) * S * o.sc;
      const cx = mix(g.tip.x, hx, k), cyy = mix(g.tip.y, hy, k) - Math.sin(Math.PI * k) * 7 * S;
      const r = mix(17, 17, k) * S * o.sc * (1 + (o.docisk || 0)), ob = o.rot * (1 - k), fl = mix(Math.max(.68, Math.abs(g.tip.nz)), 1, sstep(0, .25, k));
      const e1 = [r * Math.cos(ob), r * Math.sin(ob)], e2 = [-r * fl * Math.sin(ob), r * fl * Math.cos(ob)], wys = 1 + 4 * Math.sin(Math.PI * k);
      obrazek(tex.zn[o.znak], [cx + wys * .5 * S, cyy + wys * S], e1, e2, o.alfa, .30); obrazek(tex.zn[o.znak], [cx, cyy], e1, e2, o.alfa);
    }
  }
  function rysujPlik(i, f) { // kartka 248x116, nigdy nie rozciągana, tylko przesuwana
    const w = 248, h = 116, u = f.wid - w / 2, x = naX(i, u), y = scr[i].y + scr[i].cy;
    if (tex.plik) { obrazek(tex.plik, [x, y], [w / 2 * S, 0], [0, h / 2 * S], f.alfa); }
  }

  function rysuj() {
    gl.viewport(0, 0, cv.width, cv.height); gl.disable(gl.SCISSOR_TEST); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.enable(gl.SCISSOR_TEST);
    for (let i = 0; i < 2; i++) {
      const s = scr[i]; gl.scissor(Math.round(s.x * dpr), Math.round((H - s.y - s.h) * dpr), Math.round(s.w * dpr), Math.round(s.h * dpr));
      ustawEkran(P.tlo, i); const l = st.list[i], f = st.plik[i], u = P.tlo.u;
      if (l) { const e = E.skl(seg(l.q, .2, .78)), eb = E.skl(seg(l.q, .42, 1)), et = E.skl(seg(l.q, 0, .5)), hw = mix(88, 176, e), hh = mix(52, 104, (eb + et) / 2);
        gl.uniform4f(u.uObj, naX(i, l.u) - s.x, s.cy + (l.y + 26 * (eb - et)) * S, hw * S * l.sc, hh * S * l.sc); gl.uniform4f(u.uObj2, l.rot, l.z, l.alfa * (l.cien ?? 1), mix(4, 12, l.q) * S); }
      else if (f) { gl.uniform4f(u.uObj, naX(i, f.wid - 124) - s.x, s.cy, 124 * S, 58 * S); gl.uniform4f(u.uObj2, 0, f.z, f.alfa, 7 * S); }
      else { gl.uniform4f(u.uObj, -9999, -9999, 1, 1); gl.uniform4f(u.uObj2, 0, 1, 0, 1); }
      quad();
      if (f) rysujPlik(i, f);
      if (l && l.alfa > .002) rysujList(i, l);
      const n = st.zn[i]; if (n && tex.zn[n.znak]) { const r = 17 * S * (n.sc || 1), x = naX(i, n.u), y = s.y + s.cy; obrazek(tex.zn[n.znak], [x + S, y + 3 * S], [r, 0], [0, r], n.alfa, .35); obrazek(tex.zn[n.znak], [x, y], [r, 0], [0, r], n.alfa); }
      if (st.por[i].o > .001) { ustawEkran(P.war, i); quad(); }
    }
    naKlatke(st);
  }

  // ---------- przelot ----------
  const TRYBY = {
    pelny: { W: 124, H: 150, T2: 220, pw: 2, garb: 1.25, skl: 310, otw: 220, roz: 330, txt: 110 },
    zwykly: { W: 82, H: 104, T2: 220, pw: 2, garb: .9, skl: 250, otw: 165, roz: 220, txt: 130 },
  };
  const gdzie = (t, M) => t <= 55 ? 1.6 * t : t < 55 + M.T2 ? 88 + 176 * (1 - Math.pow(1 - (t - 55) / M.T2, M.pw)) : 264;
  // Położenie listu względem krawędzi. tau: czas od przecięcia granicy (u nadawcy liczony wstecz).
  function wLocie(tau, M, side, nad) {
    const u = gdzie(tau, M), b = sstep(70, 165, u) * (1 - sstep(165, 262, u)), wn = 1 - sstep(20, 130, u);
    return { u, y: -9 * b, rot: side * (nad ? 1 : -1) * .052 * b, z: 3 + 25 * b + 5 * sstep(190, 264, u), ty: side * .16 * (1 - sstep(60, 230, u)) * sstep(-88, 20, u), bend: 7 * (b + .55 * wn), sc: 1, alfa: 1, mrok: .30 * (1 - sstep(-60, 78, u)) };
  }
  const brzegPelny = (M) => M.W;
  function kontakt(p, l, M, tau, nad) { // garb na wardze i drganie po przejściu
    const przod = nad ? l.u - 88 : l.u + 88, tyl = nad ? l.u + 88 : l.u - 88; p.hitF = przod; p.hitB = tyl; p.hy = l.y; p.hit = M.garb;
    if (!nad) { let tp = 55; while (gdzie(tp, M) - 88 < brzegPelny(M) && tp < 500) tp += 4; const x = tau - tp; p.drg = x > 0 ? 5 * Math.exp(-x / 55) * Math.sin(x / 22) : 0; }
  }

  // Cały lot od rozłożonej karty u nadawcy do rozłożonej karty u odbiorcy
  function klipLot({ z, na, tryb: tr = 'pelny', znak, uchyl = false, bezSkladania = false }) {
    const M = TRYBY[tr], start = bezSkladania ? 0 : M.skl + 25, Tc = start + M.T2 + 55, lad = Tc + 55 + M.T2, r0 = lad - 45, kon = r0 + M.roz + M.txt;
    const otwNad = Tc - 55 - M.T2 * .52 - M.otw * .72;
    return {
      dur: kon, Tc, lad, r0,
      at(t) {
        // nadawca
        const pn = st.por[z], tauN = Tc - t;
        if (t < Tc + 70) {
          const q = bezSkladania ? 0 : 1 - seg(t, 40, 40 + M.skl - 60), l = t < start ? wLocie(9999, M, scr[z].side, true) : wLocie(tauN, M, scr[z].side, true);
          l.q = clamp(q); l.zg = mix(.045, .012, l.q > .98 ? 1 - seg(t, 0, 90) : 0); l.znak = znak; l.z = Math.max(l.z, 8); l.docisk = .10 * Math.sin(Math.PI * seg(t, M.skl - 60, M.skl + 30)); st.list[z] = l; kontakt(pn, l, M, 0, true);
        } else { st.list[z] = null; pn.hit = 0; }
        st.tekst[z] = bezSkladania ? 0 : 1 - seg(t, 0, 70);
        pn.W = M.W; pn.H = M.H; pn.drg = 0;
        const zam = E.dom(seg(t, Tc + 25, Tc + 25 + M.otw * 1.15)); pn.o = E.otw(seg(t, otwNad, otwNad + M.otw)) * (1 - zam);
        if (uchyl && t > Tc + 25) szczelina(pn, zam);
        // odbiorca
        const po = st.por[na], tau = t - Tc, a0 = Tc - 300 * (M.otw / 250);
        po.W = M.W; po.H = M.H;
        let tp = 55; while (gdzie(tp, M) - 88 < M.W + 4 && tp < 500) tp += 4;
        po.o = E.otw(seg(t, a0, a0 + M.otw)) * (1 - E.dom(seg(t, Tc + tp, Tc + tp + M.otw * 1.1)));
        if (tau > -58) { const l = wLocie(tau, M, scr[na].side, false); l.q = seg(t, r0, r0 + M.roz); l.zg = mix(.045, .012, seg(t, r0 + M.roz - 40, kon)); l.znak = znak; st.list[na] = l; kontakt(po, l, M, tau, false); st.tekst[na] = smooth(seg(t, r0 + M.roz - 70, kon)); }
      },
    };
  }
  // Uchylone przejście: druga strona pracuje
  function szczelina(p, k) { p.W = mix(TRYBY.pelny.W, 17, k); p.H = mix(TRYBY.pelny.H, 46, k); p.o = 1; p.hit = 0; p.drg = 0; }

  function rozmiar(box, dp) { W = box.w; H = box.h; dpr = dp; cv.width = Math.round(W * dpr); cv.height = Math.round(H * dpr); S = box.S; Object.assign(scr[0], box.a); Object.assign(scr[1], box.b); }
  return { init, rysuj, motyw, st, scr, reset, rozmiar, tex, texFrom, klipLot, szczelina, TRYBY, E, seg, mix, clamp, smooth, sstep, naX, wLocie,
    get S() { return S; }, set naKlatke(f) { naKlatke = f; }, get gl() { return gl; } };
})();
