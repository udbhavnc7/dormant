"""Exercise real terminal reviews, cancellation, resizing and a disposable sleep/restore."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pty
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time

binary = str(Path(sys.argv[1]).resolve())
with tempfile.TemporaryDirectory(prefix='dormant-usability-') as scratch:
    env = dict(os.environ, TERM='xterm-256color', COLORTERM='truecolor',
               DORMANT_DATA_DIR=str(Path(scratch) / 'state'),
               DORMANT_CONFIG_DIR=str(Path(scratch) / 'config'))
    demo = subprocess.run([binary, 'demo', '--json'], env=env, capture_output=True, text=True, check=True)
    root = Path(json.loads(demo.stdout)['project']['root'])

    def fingerprint():
        return {str(p.relative_to(root)): hashlib.sha256(p.read_bytes()).hexdigest()
                for p in root.rglob('*') if p.is_file()}

    before = fingerprint()
    master, slave = pty.openpty()
    original = termios.tcgetattr(slave)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 36, 120, 0, 0))
    process = subprocess.Popen([binary, '--no-splash'], stdin=slave, stdout=slave,
                               stderr=slave, env=env, cwd=scratch, close_fds=True)
    stream = bytearray()

    def wait_for(text):
        deadline = time.monotonic() + 8
        while text not in stream:
            if process.poll() is not None:
                raise RuntimeError('Terminal exited during the usability check')
            if time.monotonic() > deadline:
                raise RuntimeError(f'Terminal did not show {text!r}; tail={bytes(stream[-1500:])!r}')
            if select.select([master], [], [], 0.05)[0]:
                stream.extend(os.read(master, 65536))

    def send(keys):
        stream.clear()
        os.write(master, keys)

    try:
        wait_for(b'complete')
        send(b'\r')
        wait_for(b'WHAT WOULD YOU LIKE TO DO?')
        send(b'\x1b[200~sleep\x1b[201~\r')
        wait_for(b'PUT DEPENDENCIES TO SLEEP')
        assert (root / 'node_modules').is_dir(), 'Opening a review moved files'
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 12, 40, 0, 0))
        os.kill(process.pid, signal.SIGWINCH)
        send(b'\r')
        wait_for(b'Enlarge')
        assert (root / 'node_modules').is_dir(), 'Small-terminal confirmation was accepted'
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 36, 120, 0, 0))
        os.kill(process.pid, signal.SIGWINCH)
        send(b'\x1b')
        time.sleep(0.1)
        assert (root / 'node_modules').is_dir(), 'Cancellation moved files'
        send(b's')
        wait_for(b'PUT DEPENDENCIES TO SLEEP')
        send(b'\r')
        wait_for(b'YOUR PROJECT IS RESTING')
        assert not (root / 'node_modules').exists()
        send(b'\r')
        wait_for(b'WHAT WOULD YOU LIKE TO DO?')
        send(b'\r')
        wait_for(b'RESTORE DEPENDENCIES')
        assert not (root / 'node_modules').exists(), 'Restore review skipped confirmation'
        send(b'\r')
        wait_for(b'READY TO WORK AGAIN')
        assert fingerprint() == before, 'Restored files differ'
        send(b'\x1b')
        time.sleep(0.1)
        send(b'q')
        process.wait(timeout=8)
        assert process.returncode == 0
        assert termios.tcgetattr(slave) == original, 'Terminal mode was not restored'
        report = {'review_without_mutation': True, 'small_terminal_confirmation_blocked': True,
                  'cancel_without_mutation': True, 'sleep_restore_identical': True,
                  'verified_files': len(before), 'terminal_restored': True, 'exit_code': 0}
        Path('usability.json').write_text(json.dumps(report, indent=2) + '\n')
        print(json.dumps(report))
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(slave)
