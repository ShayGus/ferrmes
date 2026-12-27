#!/usr/bin/env python3
"""Record what the commands of Hermes v1.0.8 that check, repair and shrink state.db do with the files of the cases.

Each case makes a home of its own in a temporary folder and runs the real command line there. tests/cli_sessions.rs does the
same with ferrmes.
"""
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import json
import os
from pathlib import Path
import re
import select
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time

# Seconds for one command.
TIME_LIMIT = 120
TABLES = Path(__file__).parent.parent / 'crates/storage/tests/hermes/tables.sql'
# A new home of Hermes gets tools and plugins from the network first, and `doctor` looks at much more than the store.
ENTRY = '''
from hermes_cli import boot_bootstrap, doctor, main
boot_bootstrap.maybe_run_boot_bootstrap = lambda *_: None
main._recover_update_debts_on_startup = lambda: None
doctor.DOCTOR_CHECKS = ((None, doctor._check_state_db),)
main.main()
'''
MOVING = [
    (r'\d{8}[_-]\d{6}([_-]\d+)?', '<time>'),
    (r'\d{8}T\d{6}(\.\d+)?Z?', '<time>'),
    (r'\d{4}-\d\d-\d\dT[\d:.]+(\+00:00|Z)?', '<time>'),
    (r'Free disk: \d+ MB', 'Free disk: <free> MB'),
    (r'\d+m \d\ds elapsed', '<elapsed>'),
    (r'(PID|pid) \d+ (\(|— ).*?(\)|)(: |$|\)?,)', r'\1 <pid>\4'),
    (r'/tmp/[A-Za-z0-9_.-]+', '<temp>'),
    (r'"mtime_ns": \d+', '"mtime_ns": "<time>"'),
    (r'_free_bytes": \d+', '_free_bytes": "<free>"'),
    (r'\(pid \d+\)', '(pid <pid>)'),
    (r'(total_size"|\.db"): \d+', r'\1: <size>'),
    # After the first step, the time of a step decides the size of the next one, and so the numbers in these lines.
    (r'\r  Reclaiming old index: [^\r\n]* ( [1-9]|[1-9]\d)% [^\r\n]*', ''),
    (r'\r  Rebuilding index:  [5-9]\d% [^\r\n]*', ''),
    # One line for each second.
    (r'(\r  Compacting database [^\r\n]*)+', r'\1'),
    # The second snapshot of one second has a number.
    (r'-repair-profiles-\d+', '-repair-profiles'),
]


def make(home, step):
    (name, value), = step.items()
    if name == 'tables':
        with closing(sqlite3.connect(home / value)) as db:
            db.executescript(TABLES.read_text())
    elif name == 'sql':
        with closing(sqlite3.connect(home / value[0])) as db:
            db.executescript(value[1])
    elif name == 'old':
        with closing(sqlite3.connect(home / 'state.db')) as db:
            for part in value:
                db.executescript((TABLES.parent / 'old_files' / f'{part}.sql').read_text())
    elif name == 'link':
        (home / value[0]).symlink_to(value[1])
    elif name == 'write':
        path = home / value[0]
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(value[1])
    elif name == 'bytes':
        with open(home / value[0], 'r+b') as file:
            file.seek(value[1])
            file.write(bytes.fromhex(value[2]) * (value[3] if len(value) > 3 else 1))
    elif name == 'log':
        with tempfile.TemporaryDirectory() as folder, closing(sqlite3.connect(Path(folder) / 'log.db')) as db:
            db.execute('PRAGMA journal_mode = WAL')
            db.executescript(value[1])
            for suffix in ['', '-wal']:
                shutil.copy(f'{folder}/log.db{suffix}', home / (value[0] + suffix))
    elif name == 'page':
        path, table, leaf, place, new = value
        with closing(sqlite3.connect(home / path)) as db:
            page, = db.execute('SELECT rootpage FROM sqlite_schema WHERE name = ?', [table]).fetchone()
        with open(home / path, 'r+b') as file:
            size = int.from_bytes(file.read(18)[16:], 'big')
            if leaf is not None:
                file.seek((page - 1) * size)
                page = leaves(file.read(size))[leaf]
            file.seek((page - 1) * size + place)
            file.write(bytes.fromhex(new))
    elif name == 'folder':
        (home / value).mkdir(parents=True)
    elif name == 'mode':
        (home / value[0]).chmod(int(value[1], 8))
    else:
        raise ValueError(name)


def leaves(page):
    """The pages under the root of a table, if there is no page between them."""
    assert page[0] == 5
    cells = [int.from_bytes(page[at:at + 2], 'big') for at in range(12, 12 + 2 * int.from_bytes(page[3:5], 'big'), 2)]
    return [int.from_bytes(page[at:at + 4], 'big') for at in [*cells, 8]]


def shown_errors(text, user):
    """An exception that Hermes does not catch ends it with code 1. Only the message can be the same in another language."""
    if text.startswith('Traceback (most recent call last):'):
        text = 'Error: ' + text.splitlines()[-1].split(': ', 1)[1] + '\n'
    return shown(text, user)


def shown(text, user):
    text = text.replace(str(user), '<user>')
    for pattern, new in MOVING:
        text = re.sub(pattern, new, text, flags=re.M)
    return text


def reads_input(process):
    """The file of the kernel has the number of the call, and then the file that the call reads: 0 is the input."""
    return Path(f'/proc/{process.pid}/syscall').read_text().split()[1:2] == ['0x0']


def run(hermes, user, home, step):
    arguments = [word.replace('<home>', str(home)) for word in step['args']]
    environment = {'HOME': str(user), 'HERMES_HOME': str(home), 'PATH': os.environ['PATH'], 'LANG': 'C.UTF-8',
                   'COLUMNS': '80', 'PYTHONPATH': str(hermes), **{name: value.replace('<home>', str(home)) for name, value in step.get('env', {}).items()}}
    keys, input_end = os.openpty() if step.get('terminal') else os.pipe()[::-1]
    screen, output_end = os.openpty() if step.get('screen') else os.pipe()
    problems, errors_end = os.pipe()
    process = subprocess.Popen(
        [sys.executable, '-c', ENTRY, *arguments], cwd=home, env=environment,
        stdin=input_end, stdout=output_end, stderr=errors_end)
    for end in [input_end, output_end, errors_end]:
        os.close(end)
    os.set_blocking(keys, False)
    text, interrupt = step.get('stdin', '').encode(), step.get('interrupt', '').encode()
    # The end of the input must not come before Ctrl-C.
    stays_open = step.get('terminal') or interrupt
    gives_input = bool(text or not stays_open)
    found = {screen: b'', problems: b''}
    still_open = {screen, problems}
    limit = time.monotonic() + TIME_LIMIT
    # All reads and writes are in one loop, because a program can wait for any of them.
    try:
        # A program can close its outputs and still read.
        while still_open or gives_input:
            if (left := limit - time.monotonic()) <= 0:
                raise subprocess.TimeoutExpired(process.args, TIME_LIMIT)
            readable, writable, _ = select.select(still_open, [keys] if gives_input else [], [], min(left, 0.01) if interrupt else left)
            for end in readable:
                try:
                    part = os.read(end, 4096)
                except OSError:
                    # Linux gives an error, and not an end, when nobody has the other side of a terminal.
                    part = b''
                found[end] += part
                if not part:
                    still_open.remove(end)
            if writable:
                try:
                    text = text[os.write(keys, text):]
                except OSError:
                    # A command that asks nothing can end before it reads.
                    text = b''
                if not text:
                    gives_input = False
                    if not stays_open:
                        os.close(keys)
                        keys = None
            # Python does not see a signal that comes just before it starts to read, so wait until it reads.
            if interrupt and interrupt in found[screen] and reads_input(process):
                process.send_signal(signal.SIGINT)
                interrupt = b''
        assert not interrupt, found
        process.wait(max(0, limit - time.monotonic()))
    finally:
        process.kill()
        process.wait()
        for end in filter(None, [keys, screen, problems]):
            os.close(end)
    return {'code': process.returncode, 'stdout': shown(found[screen].decode(), user).splitlines(),
            'stderr': shown_errors(found[problems].decode(), user).splitlines()}


def files(home, user):
    found = {}
    for path in sorted(home.rglob('*')):
        name = str(path.relative_to(home))
        if path.is_file() and any(part in name for part in ('.db', 'recovered', 'voice_mode', 'sessions.json')) and not name.startswith('logs/'):
            found[shown(name, user)] = oct(path.stat().st_mode & 0o777)[2:]
    return found


def gateway(home, name, state):
    """A process that looks like the gateway of the home in this folder, until its input ends."""
    program = home.parent / 'hermes'
    program.write_text('read -r end\nexit 0\n')
    words = [str(program), *(['--profile', Path(name).name] if name else []), 'gateway', 'run']
    process = subprocess.Popen(['sh', *words], stdin=subprocess.PIPE)
    start = Path(f'/proc/{process.pid}/stat').read_text().rpartition(')')[2].split()[19]
    record = {'pid': process.pid, 'start_time': int(start), 'kind': 'hermes-gateway', 'argv': words,
              'hermes_home': str(home / name), 'gateway_state': 'running'}
    (home / name / 'gateway_state.json').write_text(json.dumps(record | state))
    return process


def query(home, path, sql):
    found, = [path for path in home.glob(path)]
    with closing(sqlite3.connect(found)) as db:
        db.text_factory = lambda raw: raw.decode('utf-8', 'surrogateescape')
        try:
            rows = db.execute(sql).fetchall()
        except sqlite3.Error as error:
            return str(error)
        return [[cell.hex() if isinstance(cell, bytes) else cell for cell in row] for row in rows]


def answer(hermes, case):
    with tempfile.TemporaryDirectory(prefix='ferrmes-', dir=os.environ.get('ORACLE_TEMP')) as folder:
        user = Path(folder).resolve()
        home = user / '.hermes'
        home.mkdir()
        for step in case['setup']:
            make(home, step)
        lock = None
        if name := case.get('locked'):
            lock = sqlite3.connect(home / name, isolation_level=None)
            lock.execute('BEGIN EXCLUSIVE')
        gateways = [gateway(home, *item) for item in case.get('gateways', {}).items()]
        holder = None
        if name := case.get('held'):
            with open(home / name, 'rb') as file:
                holder = subprocess.Popen(['cat'], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=file)
            for name in case.get('removed', []):
                (home / name).unlink()
        try:
            runs = [run(hermes, user, home, step) for step in case['runs']]
        finally:
            for process in filter(None, [holder, *gateways]):
                process.communicate(b'')
            if lock:
                lock.close()
        texts = [[shown(path.read_text(), user) for path in sorted(home.glob(name))] for name in case.get('texts', [])]
        return {'name': case['name'], 'runs': runs, 'files': files(home, user), 'texts': texts,
                'rows': [query(home, *question) for question in case.get('queries', [])]}


def main():
    # The answers have the rights of new files. With this value they differ from the rights that Hermes sets itself.
    os.umask(0o002)
    hermes, cases = Path(sys.argv[1]).resolve(), json.loads(Path(sys.argv[2]).read_text())
    if len(sys.argv) > 3:
        cases = [case for case in cases if sys.argv[3] in case['name']]
    with ThreadPoolExecutor(8) as pool:
        answers = list(pool.map(lambda case: answer(hermes, case), cases))
    print('[\n' + ',\n'.join(json.dumps(answer, ensure_ascii=False) for answer in answers) + '\n]')


if __name__ == '__main__':
    main()
