#!/usr/bin/env sh
set -eu

BIN="${NODELESS_BIN:-/work/target/release/nodeless}"
RUNS="${RUNS:-20}"
WARMUP="${WARMUP:-1}"

if [ "${SKIP_BUILD:-0}" != "1" ]; then
  cargo build --release --offline -p nodeless-cli >&2
fi

if [ ! -x "$BIN" ]; then
  echo "nodeless release binary not found at $BIN" >&2
  exit 1
fi

python3 - "$BIN" "$RUNS" "$WARMUP" <<'PY'
import os
import platform
import statistics
import subprocess
import sys
import tempfile
import time

bin_path = sys.argv[1]
runs = int(sys.argv[2])
warmup = int(sys.argv[3])

scenarios = [
    ("01_manual_noop", "/work/tests/conformance/01_manual_noop/workflow.json"),
    ("04_expressions_set", "/work/tests/conformance/04_expressions_set/workflow.json"),
    ("07_code_js", "/work/tests/conformance/07_code_js/workflow.json"),
    ("08_diamond_merge", "/work/bench/workflows/08_diamond_merge.json"),
]

bin_size = os.path.getsize(bin_path)
print(f"Environment: {platform.system()} {platform.release()} ({platform.machine()}), CPUs: {os.cpu_count()}")
print(f"Binary: {bin_path} ({bin_size:,} bytes / {bin_size / (1024 * 1024):.2f} MiB)")
print(f"Iterations: {runs} measured (+ {warmup} warmup)\n")
print("| Scenario | Median (ms) | Mean (ms) | Min (ms) | Max (ms) | Median Max RSS (MiB) | Peak Max RSS (MiB) |")
print("|---|---:|---:|---:|---:|---:|---:|")

for name, wf_path in scenarios:
    if not os.path.exists(wf_path):
        print(f"Missing workflow file: {wf_path}", file=sys.stderr)
        sys.exit(1)

    for _ in range(warmup):
        res = subprocess.run([bin_path, "run", wf_path], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        if res.returncode != 0:
            print(f"Warmup failed for {name}: {res.stderr.decode(errors='replace')}", file=sys.stderr)
            sys.exit(res.returncode)

    times_ms = []
    rss_mib = []

    for _ in range(runs):
        with tempfile.TemporaryFile() as err_file:
            t0 = time.perf_counter()
            proc = subprocess.Popen([bin_path, "run", wf_path], stdout=subprocess.DEVNULL, stderr=err_file)
            _, status, rusage = os.wait4(proc.pid, 0)
            elapsed_ms = (time.perf_counter() - t0) * 1000.0
            code = os.waitstatus_to_exitcode(status)
            proc.returncode = code
            if code != 0:
                err_file.seek(0)
                print(f"Run failed for {name} (exit {code}): {err_file.read().decode(errors='replace')}", file=sys.stderr)
                sys.exit(code)

        times_ms.append(elapsed_ms)
        rss_mib.append(rusage.ru_maxrss / 1024.0)

    print(
        f"| `{name}` | {statistics.median(times_ms):.2f} | {statistics.mean(times_ms):.2f} | "
        f"{min(times_ms):.2f} | {max(times_ms):.2f} | {statistics.median(rss_mib):.2f} | {max(rss_mib):.2f} |"
    )
PY
