// Sprawdza gotowe pliki: program przed spakowaniem, bo w instalatorze jest już skompresowany, a potem instalator i to, co po nim zostaje.
// Nie może w nich być śladów po komputerze, na którym powstały, przełącznika z prób ani bibliotek, których nie ma świeży Windows.
// Uruchamianie: node narzedzia/sprawdz-program.mjs <plik> [następny plik]
import { readFileSync } from 'node:fs';
import { homedir, hostname, userInfo } from 'node:os';
import { basename, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = dirname(dirname(fileURLToPath(import.meta.url)));
const z = process.env, slady = new Map();
for (const [co, wartosc] of [
  ['nazwa użytkownika', userInfo().username], ['nazwa komputera', hostname()], ['folder domowy', homedir()], ['folder projektu', REPO],
  ['folder Cargo', z.CARGO_HOME], ['folder Rusta', z.RUSTUP_HOME], ['folder budowy', z.CARGO_TARGET_DIR && resolve(z.CARGO_TARGET_DIR)],
  ['przełącznik z prób', 'PRZESMYK_PADNIJ'],
]) if (wartosc?.length > 2) for (const w of [wartosc, wartosc.replaceAll('\\', '/')]) slady.set(w.toLowerCase(), co);

/// Nazwy bibliotek z obu tabel importu, zwykłej i opóźnionej.
function importy(d) {
  const pe = d.readUInt32LE(0x3c), ile = d.readUInt16LE(pe + 6), opt = pe + 24, sekcje = opt + d.readUInt16LE(pe + 20);
  // Program jest 64-bitowy, a instalator 32-bitowy i ma krótszy nagłówek
  const tabele = opt + (d.readUInt16LE(opt) === 0x20b ? 112 : 96);
  const plik = (rva) => {
    for (let i = 0; i < ile; i++) { const s = sekcje + 40 * i, va = d.readUInt32LE(s + 12); if (rva >= va && rva < va + Math.max(d.readUInt32LE(s + 8), d.readUInt32LE(s + 16))) return rva - va + d.readUInt32LE(s + 20); }
    throw new Error('uszkodzona tabela importu');
  };
  const nazwy = [];
  for (const [ktora, krok, gdzie] of [[1, 20, 12], [13, 32, 4]]) {
    const rva = d.readUInt32LE(tabele + 8 * ktora);
    for (let p = rva && plik(rva); p && d.readUInt32LE(p + gdzie); p += krok) { const n = plik(d.readUInt32LE(p + gdzie)); nazwy.push(d.toString('latin1', n, d.indexOf(0, n))); }
  }
  return nazwy;
}

let zle = 0;
const blad = (t) => { zle++; console.log('  ŹLE: ' + t); };
for (const p of process.argv.slice(2)) {
  const d = readFileSync(p), lib = d.toString('latin1', 0, 2) === 'MZ' ? importy(d) : [];
  console.log(`${basename(p)}: ${(d.length / 1e6).toFixed(1)} MB, bibliotek Windows: ${lib.length}`);
  for (const l of lib.filter((l) => /^(vcruntime|msvcp|concrt|vcomp|mfc)\d/i.test(l))) blad('świeży Windows nie ma biblioteki ' + l);
  // Wielkość liter bez znaczenia, a szukane napisy mogą leżeć na parzystym albo nieparzystym miejscu
  const jako = [['UTF-8', d.toString('utf8')], ['UTF-16', d.toString('utf16le')], ['UTF-16', d.subarray(1).toString('utf16le')]].map(([k, t]) => [k, t.toLowerCase()]);
  for (const [slad, co] of slady) for (const [kod, t] of jako) {
    const i = t.indexOf(slad); if (i < 0) continue;
    blad(`${co}, zapis ${kod}, razy ${t.split(slad).length - 1}: …${t.slice(Math.max(0, i - 40), i + slad.length + 60).replace(/[^\x20-\x7eąćęłńóśźż]/g, '.')}…`);
  }
}
if (process.argv.length < 3) blad('nie podano plików');
console.log(zle ? `Problemów: ${zle}` : 'W plikach nie ma śladów po tym komputerze.');
process.exit(zle ? 1 : 0);
