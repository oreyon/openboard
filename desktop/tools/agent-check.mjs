// Cek jeda agent ke layar: app release jalan di store temp, CLI core menambah satu task, lalu
// tunggu baris berikutnya di OPENBOARD_RELOAD_LOG (frame pertama setelah polling reload).
// Cetak `AGENT delay_ms=<n>`, atau `AGENT_FAIL <sebab>` dengan exit 1. Node saja, tanpa npm.
//
//   node desktop/tools/agent-check.mjs   (butuh desktop/target/release/openboard-desktop.exe)

import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const desktop = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repo = resolve(desktop, '..');
const exe = join(desktop, 'target', 'release', 'openboard-desktop.exe');
const cli = join(repo, 'core', 'target', 'debug', process.platform === 'win32' ? 'openboard.exe' : 'openboard');
const LIMIT_MS = 10_000;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const lines = (path) =>
  existsSync(path) ? readFileSync(path, 'utf8').split(/\r?\n/).filter((l) => /^\d+$/.test(l.trim())) : [];

class Fail extends Error {}

async function waitFor(what, timeoutMs, test, app) {
  const start = Date.now();
  for (;;) {
    const value = test();
    if (value !== undefined) return value;
    if (app && app.exitCode !== null) throw new Fail(`app keluar (kode ${app.exitCode}) sebelum ${what}`);
    if (Date.now() - start > timeoutMs) throw new Fail(`${what} tidak muncul dalam ${timeoutMs} ms`);
    await sleep(20);
  }
}

const work = mkdtempSync(join(tmpdir(), 'ob-agent-'));
const store = join(work, 'store.sqlite');
const startupLog = join(work, 'start.log');
const reloadLog = join(work, 'reload.log');
let app = null;
let code = 0;

try {
  if (!existsSync(exe)) throw new Fail(`exe tidak ada: ${exe} (cargo build --release --locked dari desktop/)`);
  const build = spawnSync('cargo', ['build', '--manifest-path', join(repo, 'core', 'Cargo.toml'), '--bin', 'openboard'], {
    cwd: join(repo, 'core'),
    stdio: ['ignore', 'ignore', 'pipe'],
    encoding: 'utf8',
  });
  if (build.status !== 0) throw new Fail(`build CLI gagal: ${(build.stderr || '').trim().split('\n').pop()}`);

  app = spawn(exe, [], {
    cwd: work,
    stdio: 'ignore',
    env: {
      ...process.env,
      OPENBOARD_STORE: store,
      OPENBOARD_SEED: join(repo, 'samples', 'sample-data.json'),
      OPENBOARD_STARTUP_LOG: startupLog,
      OPENBOARD_RELOAD_LOG: reloadLog,
    },
  });
  app.on('error', () => {});

  await waitFor('frame pertama', 30_000, () => (existsSync(startupLog) && statSync(startupLog).size > 0 ? true : undefined), app);
  // Beri app satu putaran polling supaya data_version awal sudah tercatat.
  await sleep(1500);
  const before = lines(reloadLog).length;

  const add = spawnSync(cli, ['add', 'OB', 'Agent check', '--store', store], { encoding: 'utf8' });
  const done = Date.now();
  if (add.status !== 0) throw new Fail(`CLI add gagal: ${(add.stderr || add.error?.message || '').trim()}`);

  const shown = await waitFor('baris reload log', LIMIT_MS, () => lines(reloadLog)[before], app);
  const delay = Math.max(0, Number(shown.trim()) - done);
  if (delay > LIMIT_MS) throw new Fail(`jeda ${delay} ms lebih dari ${LIMIT_MS} ms`);
  console.log(`AGENT delay_ms=${delay}`);
} catch (err) {
  console.log(`AGENT_FAIL ${err instanceof Fail ? err.message : err?.stack || err}`);
  code = 1;
} finally {
  if (app && app.exitCode === null && app.signalCode === null) {
    const exited = new Promise((r) => app.once('exit', r));
    app.kill();
    await Promise.race([exited, sleep(5000)]);
  }
  rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
process.exit(code);
