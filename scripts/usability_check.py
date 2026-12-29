"""Exercise real terminal reviews, cancellation, resizing and a disposable sleep/restore."""
import codecs
import re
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
    # Ratatui paints changed cells, so a visible sentence need not occur as
    # contiguous bytes. Reconstruct the screen instead of grepping ANSI output.
    decoder = codecs.getincrementaldecoder('utf-8')('replace')
    screen = [[' '] * 240 for _ in range(80)]
    cursor = [0, 0]
    pending = ''

    def paint(data):
        global pending
        pending += decoder.decode(data)
        while pending:
            if pending.startswith('\x1b['):
                match = re.match(r'\x1b\[([0-?]*)([ -/]*)([@-~])', pending)
                if not match:
                    return
                parameters, _, command = match.groups()
                values = [int(n or '0') for n in parameters.lstrip('?').split(';')]
                if command in ('H', 'f'):
                    cursor[:] = [(values[0] or 1) - 1,
                                 (values[1] if len(values) > 1 and values[1] else 1) - 1]
                elif command in ('A', 'B', 'C', 'D', 'E', 'F'):
                    amount = values[0] or 1
                    if command in ('A', 'F'):
                        cursor[0] = max(0, cursor[0] - amount)
                    elif command in ('B', 'E'):
                        cursor[0] += amount
                    elif command == 'C':
                        cursor[1] += amount
                    else:
                        cursor[1] = max(0, cursor[1] - amount)
                    if command in ('E', 'F'):
                        cursor[1] = 0
                elif command in ('G', '`'):
                    cursor[1] = (values[0] or 1) - 1
                elif command == 'd':
                    cursor[0] = (values[0] or 1) - 1
                elif command == 'J' and values[0] in (2, 3):
                    for row in screen:
                        row[:] = [' '] * len(row)
                elif command == 'K':
                    row, col = cursor
                    if 0 <= row < len(screen):
                        start, end = (0, col + 1) if values[0] == 1 else (col, 240)
                        if values[0] == 2:
                            start, end = 0, 240
                        screen[row][max(0, start):min(240, end)] = [' '] * max(0, min(240, end) - max(0, start))
                pending = pending[match.end():]
                continue
            if pending.startswith('\x1b]'):
                end = pending.find('\x07')
                if end < 0:
                    return
                pending = pending[end + 1:]
                continue
            if pending == '\x1b':
                return
            character, pending = pending[0], pending[1:]
            if character == '\r':
                cursor[1] = 0
            elif character == '\n':
                cursor[0] += 1
            elif character >= ' ':
                row, col = cursor
                if 0 <= row < len(screen) and 0 <= col < 240:
                    screen[row][col] = character
                cursor[1] += 1

    def visible():
        return '\n'.join(''.join(row).rstrip() for row in screen)


    def wait_for(text):
        deadline = time.monotonic() + 8
        while text.decode() not in visible():
            if process.poll() is not None:
                raise RuntimeError('Terminal exited during the usability check')
            if time.monotonic() > deadline:
                raise RuntimeError(f'Terminal did not show {text!r}; screen={visible()!r}; first redraw={bytes(stream[:7000])!r}')
            if select.select([master], [], [], 0.05)[0]:
                data = os.read(master, 65536)
                stream.extend(data)
                paint(data)

    def send(keys):
        stream.clear()
        os.write(master, keys)

    try:
        wait_for(b'complete')
        send(b'\r')
        wait_for(b'WHAT WOULD YOU LIKE TO DO?')
        send(b'\x1b[200~sleep\x1b[201~')
        wait_for(b'sleep_')
        print('Filtered action screen:', repr(visible()), flush=True)
        send(b'\r')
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
