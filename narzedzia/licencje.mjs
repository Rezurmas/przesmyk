// Zbiera licencje bibliotek, które są w środku gotowego programu. Ich autorzy proszą o to w zamian za używanie kodu.
// Uruchamianie: node narzedzia/licencje.mjs <plik wynikowy>
import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = dirname(dirname(fileURLToPath(import.meta.url))), SYSTEM = 'x86_64-pc-windows-msvc';
const m = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', SYSTEM], { cwd: REPO, maxBuffer: 1 << 28 }));
const paczki = new Map(m.packages.map((p) => [p.id, p])), wezly = new Map(m.resolve.nodes.map((n) => [n.id, n]));

// Tylko to, co trafia do programu: bez narzędzi budowania i bez prób
const w_srodku = new Set(), kolejka = m.packages.filter((p) => ['przesmyk', 'przesmyk-mcp'].includes(p.name)).map((p) => p.id);
while (kolejka.length) {
  const id = kolejka.pop(); if (w_srodku.has(id)) continue; w_srodku.add(id);
  for (const d of wezly.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null) && !paczki.get(d.pkg).targets.every((t) => t.kind.includes('proc-macro'))) kolejka.push(d.pkg);
}

const teksty = new Map(), bez = [];
for (const id of w_srodku) {
  const p = paczki.get(id); if (!p.source) continue; // nasze własne części
  const f = dirname(p.manifest_path), nazwa = `${p.name} ${p.version}`;
  const pliki = readdirSync(f, { withFileTypes: true }).filter((e) => e.isFile() && /^(licen[cs]e|copying|copyright|notice|unlicense)/i.test(e.name)).map((e) => e.name);
  if (!pliki.length) { bez.push(`${nazwa}: ${p.license ?? 'licencja w repozytorium'}${p.repository ? ', ' + p.repository : ''}`); continue; }
  for (const n of pliki) {
    const t = readFileSync(join(f, n), 'utf8').replace(/\r/g, '').split('\n').map((l) => l.trimEnd()).join('\n').trim(), klucz = t.replace(/\s+/g, ' ').toLowerCase();
    if (!teksty.has(klucz)) teksty.set(klucz, { t, kto: new Set() });
    teksty.get(klucz).kto.add(nazwa);
  }
}

const kreska = '\n\n' + '='.repeat(78) + '\n\n', czcionka = readFileSync(join(REPO, 'program/ui/OFL.txt'), 'utf8').replace(/\r/g, '').trim();
const czesci = [
  'Przesmyk korzysta z pracy wielu osób. Poniżej są licencje bibliotek i czcionki, które są w środku programu.\nSam Przesmyk ma licencję MIT:\n\n' + readFileSync(join(REPO, 'LICENSE'), 'utf8').replace(/\r/g, '').trim(),
  'Czcionka Brygada 1918\n\n' + czcionka,
  ...[...teksty.values()].sort((a, b) => b.kto.size - a.kto.size || (a.t < b.t ? -1 : 1)).map(({ t, kto }) => [...kto].sort().join(', ') + '\n\n' + t),
];
if (bez.length) czesci.push('Te biblioteki podają tylko nazwę swojej licencji:\n\n' + bez.sort().join('\n'));
writeFileSync(process.argv[2], czesci.join(kreska).replace(/\n/g, '\r\n') + '\r\n');
console.log(`Licencje: bibliotek ${[...w_srodku].filter((id) => paczki.get(id).source).length}, różnych tekstów ${teksty.size}, bez tekstu ${bez.length}`);
