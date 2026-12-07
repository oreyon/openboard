#!/usr/bin/env node
// Cek lisensi semua dependency desktop/ terhadap daftar yang boleh dipakai app MIT.
// Dipakai lokal dan nanti di CI. Tanpa dependency npm.
//
// Cara pakai (dari mana saja): node desktop/tools/licenses.mjs
// Exit 0 bila semua lolos, exit 1 bila ada package yang lisensinya tidak diizinkan.

import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

// Folder desktop/ (induk dari tools/), jadi cargo memakai rust-toolchain.toml di sana.
const DESKTOP = fileURLToPath(new URL('../', import.meta.url));

// Target yang dicek: app jalan di Windows dan Linux.
const TARGETS = ['x86_64-pc-windows-msvc', 'x86_64-unknown-linux-gnu'];

// Lisensi yang boleh dipakai. Jangan menambah daftar ini tanpa persetujuan.
const ALLOWED = new Set([
  'MIT',
  'MIT-0',
  'Apache-2.0',
  'BSD-2-Clause',
  'BSD-3-Clause',
  'ISC',
  'Zlib',
  'Unlicense',
  'CC0-1.0',
  '0BSD',
  'BSL-1.0',
  'Unicode-3.0',
  'MPL-2.0',
  'Apache-2.0 WITH LLVM-exception',
]);

// Ambil metadata resolve untuk satu target. --filter-platform membuang dependency target lain.
function metadataFor(target) {
  const out = execFileSync(
    'cargo',
    ['metadata', '--locked', '--format-version', '1', '--filter-platform', target],
    { cwd: DESKTOP, encoding: 'utf8', maxBuffer: 256 * 1024 * 1024, stdio: ['ignore', 'pipe', 'inherit'] },
  );
  return JSON.parse(out);
}

// Gabungkan package dari semua target, satu entri per package id.
function collectPackages() {
  const byId = new Map();
  for (const target of TARGETS) {
    const meta = metadataFor(target);
    const packages = new Map(meta.packages.map((p) => [p.id, p]));
    for (const node of meta.resolve.nodes) {
      if (!byId.has(node.id)) byId.set(node.id, packages.get(node.id));
    }
  }
  return [...byId.values()].filter(Boolean);
}

// Parser ekspresi SPDX sederhana: AND mengikat lebih kuat dari OR; "/" dihitung sebagai OR;
// "X WITH Y" dicek sebagai satu lisensi utuh. Hasilnya true bila ekspresi diizinkan.
// Ekspresi yang tidak bisa diparse dilempar sebagai error (dianggap tidak lolos).
function allowedExpression(expr) {
  const tokens = expr.match(/\(|\)|\/|[^\s()/]+/g) ?? [];
  let i = 0;
  const isKw = (t, kw) => t !== undefined && t.toUpperCase() === kw;

  function orExpr() {
    let value = andExpr();
    while (tokens[i] === '/' || isKw(tokens[i], 'OR')) {
      i++;
      value = andExpr() || value;
    }
    return value;
  }

  function andExpr() {
    let value = factor();
    while (isKw(tokens[i], 'AND')) {
      i++;
      value = factor() && value;
    }
    return value;
  }

  function factor() {
    const t = tokens[i++];
    if (t === undefined) throw new Error('ekspresi berakhir tiba-tiba');
    if (t === '(') {
      const value = orExpr();
      if (tokens[i++] !== ')') throw new Error('kurung tidak ditutup');
      return value;
    }
    if (t === ')' || t === '/' || ['AND', 'OR', 'WITH'].some((kw) => isKw(t, kw))) {
      throw new Error(`token tak terduga "${t}"`);
    }
    let id = t;
    if (isKw(tokens[i], 'WITH')) {
      i++;
      const exception = tokens[i++];
      if (exception === undefined) throw new Error('exception WITH kosong');
      id = `${t} WITH ${exception}`;
    }
    return ALLOWED.has(id);
  }

  const value = orExpr();
  if (i !== tokens.length) throw new Error(`sisa token mulai "${tokens[i]}"`);
  return value;
}

function main() {
  const packages = collectPackages()
    // Crate sendiri punya source null; bukan dependency pihak ketiga, jadi dilewati.
    .filter((p) => p.source !== null);

  const rows = packages
    .map((p) => ({ name: p.name, version: p.version, license: p.license ?? null }))
    .sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));

  // Lisensi yang dipakai gpui-kit selalu dicetak supaya terlihat di log.
  for (const r of rows) {
    if (r.name === 'gpui-kit' && r.version === '0.12.0') {
      console.log(`${r.name} ${r.version} ${r.license}`);
    }
  }

  const failed = [];
  const counts = new Map();
  for (const r of rows) {
    const label = r.license ?? '(tanpa lisensi)';
    counts.set(label, (counts.get(label) ?? 0) + 1);

    if (r.license === null) {
      failed.push({ ...r, reason: 'tanpa lisensi' });
      continue;
    }
    try {
      if (!allowedExpression(r.license)) failed.push({ ...r, reason: 'tidak diizinkan' });
    } catch (err) {
      failed.push({ ...r, reason: `tidak bisa diparse: ${err.message}` });
    }
  }

  console.log('\nLisensi dan jumlah package:');
  for (const [label, n] of [...counts].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))) {
    console.log(`  ${String(n).padStart(4)}  ${label}`);
  }

  for (const f of failed) {
    console.log(`NOT_ALLOWED ${f.name} ${f.version} ${f.license ?? '-'} (${f.reason})`);
  }

  if (failed.length > 0) {
    console.log(`\nLICENSES_FAILED packages=${rows.length} failed=${failed.length}`);
    process.exit(1);
  }
  console.log(`\nLICENSES_OK packages=${rows.length}`);
}

main();
