#!/usr/bin/env sh
set -eu

RUNS="${RUNS:-5}"
WARMUP="${WARMUP:-1}"

node - "$RUNS" "$WARMUP" <<'NODE'
const { execFileSync, spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { performance } = require('node:perf_hooks');

const runs = parseInt(process.argv[2], 10);
const warmup = parseInt(process.argv[3], 10);

const scenarios = [
  ['01_manual_noop', 'bench01', '/work/tests/conformance/01_manual_noop/workflow.json'],
  ['04_expressions_set', 'bench04', '/work/tests/conformance/04_expressions_set/workflow.json'],
  ['07_code_js', 'bench07', '/work/tests/conformance/07_code_js/workflow.json'],
  ['08_diamond_merge', 'bench08', '/work/bench/workflows/08_diamond_merge.json'],
];

const n8nVer = execFileSync('n8n', ['--version'], { encoding: 'utf8' }).trim();
console.log(`Environment: ${os.type()} ${os.release()} (${os.arch()}), CPUs: ${os.cpus().length}`);
console.log(`Runtime: n8n ${n8nVer} (Node.js ${process.version})`);
console.log(`Iterations: ${runs} measured (+ ${warmup} warmup), SQLite import performed beforehand\n`);

const tmpDir = '/tmp/nodeless-bench';
fs.mkdirSync(tmpDir, { recursive: true });

for (const [name, id, srcPath] of scenarios) {
  if (!fs.existsSync(srcPath)) {
    console.error(`Missing workflow file: ${srcPath}`);
    process.exit(1);
  }
  const wf = JSON.parse(fs.readFileSync(srcPath, 'utf8'));
  wf.id = id;
  const dstPath = path.join(tmpDir, `${id}.json`);
  fs.writeFileSync(dstPath, JSON.stringify(wf));
  execFileSync('n8n', ['import:workflow', `--input=${dstPath}`], { stdio: 'pipe' });
}

function median(arr) {
  const sorted = [...arr].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 0 ? (sorted[mid - 1] + sorted[mid]) / 2 : sorted[mid];
}

function mean(arr) {
  return arr.reduce((a, b) => a + b, 0) / arr.length;
}

console.log('| Scenario | Median (ms) | Mean (ms) | Min (ms) | Max (ms) | Median Max RSS (MiB) | Peak Max RSS (MiB) |');
console.log('|---|---:|---:|---:|---:|---:|---:|');

for (const [name, id] of scenarios) {
  for (let i = 0; i < warmup; i++) {
    const w = spawnSync('n8n', ['execute', `--id=${id}`, '--rawOutput'], {
      encoding: 'utf8',
      maxBuffer: 10 * 1024 * 1024,
    });
    if (w.status !== 0) {
      console.error(`Warmup failed for ${name} (exit ${w.status}): ${w.stderr}\n${w.stdout}`);
      process.exit(w.status || 1);
    }
  }

  const timesMs = [];
  const rssMib = [];

  for (let i = 0; i < runs; i++) {
    const t0 = performance.now();
    const res = spawnSync('/usr/bin/time', ['-v', 'n8n', 'execute', `--id=${id}`, '--rawOutput'], {
      encoding: 'utf8',
      maxBuffer: 10 * 1024 * 1024,
    });
    const elapsed = performance.now() - t0;

    if (res.status !== 0) {
      console.error(`Run failed for ${name} (exit ${res.status}): ${res.stderr}\n${res.stdout}`);
      process.exit(res.status || 1);
    }

    const match = res.stderr.match(/Maximum resident set size \(kbytes\):\s*(\d+)/);
    if (!match) {
      console.error(`Failed to parse Max RSS for ${name}. stderr:\n${res.stderr}`);
      process.exit(1);
    }

    timesMs.push(elapsed);
    rssMib.push(parseInt(match[1], 10) / 1024.0);
  }

  console.log(
    `| \`${name}\` | ${median(timesMs).toFixed(2)} | ${mean(timesMs).toFixed(2)} | ` +
    `${Math.min(...timesMs).toFixed(2)} | ${Math.max(...timesMs).toFixed(2)} | ` +
    `${median(rssMib).toFixed(2)} | ${Math.max(...rssMib).toFixed(2)} |`
  );
}

fs.rmSync(tmpDir, { recursive: true, force: true });
NODE
