"""Measure the real terminal app in an isolated Linux PTY; never touch user projects."""
import argparse
import fcntl
import json
import os
import platform
import pty
import select
import struct
import subprocess
import tempfile
import termios
import time
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("binary")
parser.add_argument("--seconds", type=int, default=60)
parser.add_argument("--report", default="performance.json")
args = parser.parse_args()
binary = str(Path(args.binary).resolve())
with tempfile.TemporaryDirectory(prefix="dormant-terminal-") as scratch:
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 36, 120, 0, 0))
    original = termios.tcgetattr(slave)
    env = dict(os.environ, TERM="xterm-256color", COLORTERM="truecolor",
               DORMANT_DATA_DIR=str(Path(scratch) / "state"),
               DORMANT_CONFIG_DIR=str(Path(scratch) / "config"))
    proc = subprocess.Popen([binary, "--no-splash"], stdin=slave, stdout=slave,
                            stderr=slave, env=env, cwd=scratch, close_fds=True)
    stream = bytearray()

    def drain(seconds):
        stop = time.monotonic() + seconds
        while time.monotonic() < stop:
            ready, _, _ = select.select([master], [], [], min(0.02, max(0, stop-time.monotonic())))
            if ready:
                stream.extend(os.read(master, 65536))
            if proc.poll() is not None:
                raise RuntimeError("Terminal app exited before measurement")

    def cpu():
        fields = Path(f"/proc/{proc.pid}/stat").read_text().split(") ", 1)[1].split()
        return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")

    try:
        drain(1)
        initial_cpu, start = cpu(), time.monotonic()
        drain(max(1, args.seconds))
        cpu_percent = 100 * (cpu() - initial_cpu) / (time.monotonic() - start)
        latencies = []
        for _ in range(30):
            drain(0.05)
            stream.clear()
            start = time.monotonic()
            os.write(master, b"t")
            while b"APPEARANCE" not in stream:
                drain(0.002)
                if time.monotonic()-start > 1:
                    raise RuntimeError("Theme picker did not paint")
            latencies.append(1000 * (time.monotonic()-start))
            os.write(master, b"\x1b")
            drain(0.08)
        os.write(master, b"q")
        proc.wait(timeout=10)
        while select.select([master], [], [], 0)[0]:
            stream.extend(os.read(master, 65536))
        restored = termios.tcgetattr(slave) == original
        report = {"platform": platform.platform(), "terminal": "120x36 PTY, truecolor",
                  "idle_seconds": max(1, args.seconds), "idle_cpu_percent_one_core": round(cpu_percent, 3),
                  "input_to_picker_p95_ms": round(sorted(latencies)[28], 3),
                  "terminal_mode_restored": restored, "exit_code": proc.returncode}
        Path(args.report).write_text(json.dumps(report, indent=2) + "\n")
        print(json.dumps(report))
        assert restored and proc.returncode == 0
        assert cpu_percent < 5, "Lower decorative FPS before release"
        assert sorted(latencies)[28] < 100, "Input latency exceeded target"
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
        os.close(master)
        os.close(slave)
