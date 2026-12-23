"""Small client for the multi-instance player protocol, for probes outside the benchmark."""
import json
import pathlib
import queue
import shutil
import subprocess
import tempfile
import threading
import time
import os

# A folder of unpacked wallpapers; by default those of an installed Lively, which are only copied.
LIBRARY = pathlib.Path(os.environ.get('LIVELY_LIBRARY') or pathlib.Path(os.environ['LOCALAPPDATA']) / 'Lively Wallpaper/Library/wallpapers')


class Host:
    def __init__(self, exe):
        self.process = subprocess.Popen([str(exe), '--multi'], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        text=True, encoding='utf-8')
        self.replies = queue.Queue()
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in self.process.stdout:
            self.replies.put(json.loads(line))

    def send(self, **value):
        self.process.stdin.write(json.dumps(value) + '\n')
        self.process.stdin.flush()

    def receive(self, predicate, timeout=60):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            try:
                value = self.replies.get(timeout=.1)
            except queue.Empty:
                if self.process.poll() is not None:
                    raise RuntimeError('player exited')
                continue
            if value.get('msg', {}).get('Category') == 1:
                raise RuntimeError(value['msg'].get('Message'))
            if predicate(value):
                return value
        raise TimeoutError('player reply')

    def wait(self, kind, id='a'):
        reply = self.receive(lambda v: v.get('id') == id and v.get('msg', {}).get('Type') == kind)
        if kind == 2 and not reply['msg']['Success']:
            raise RuntimeError('load failed')
        return reply['msg']

    def cdp(self, method, params=None, id='a'):
        self.send(id=id, devtools=method, params=params or {})
        return self.receive(lambda v: v.get('id') == id and v.get('msg', {}).get('devtools') == method)['msg']['result']

    def evaluate(self, expression, id='a', wait=False):
        result = self.cdp('Runtime.evaluate', {'expression': expression, 'returnByValue': True, 'awaitPromise': wait}, id)
        if result.get('exceptionDetails'):
            raise RuntimeError(json.dumps(result['exceptionDetails'])[:800])
        return result['result'].get('value')

    def close(self):
        try:
            self.process.stdin.close()
            self.process.wait(timeout=20)
        except (OSError, subprocess.TimeoutExpired):
            subprocess.run(['taskkill', '/PID', str(self.process.pid), '/T', '/F'], capture_output=True)


class Wallpaper:
    """A player showing a disposable copy of one wallpaper in a bottom-of-z-order window."""

    def __init__(self, exe, folder, flags='', size=(1920, 1080), x=0, fps=None):
        self.temp = pathlib.Path(tempfile.mkdtemp(prefix='lively-web-probe-'))
        copy = self.temp / 'wallpaper'
        shutil.copytree(folder, copy)
        self.info = json.loads((copy / 'LivelyInfo.json').read_text(encoding='utf-8-sig'))
        properties = copy / 'LivelyProperties.json'
        self.host = Host(exe)
        try:
            self.host.send(id='a', create=dict(
                wallpaper_url=str(copy / self.info['FileName']), wallpaper_type='local',
                wallpaper_geometry=f'{size[0]}x{size[1]}', wallpaper_user_data=str(self.temp / 'profile'),
                wallpaper_volume=0, wallpaper_property=str(properties) if properties.exists() else None,
                show=True, window_x=x, fps=fps,
                browser_flags='--disable-features=CalculateNativeWinOcclusion ' + flags))
            self.hwnd = self.host.wait(0)['Hwnd']
            self.host.wait(2)
        except BaseException:
            self.close()
            raise

    @property
    def arguments(self):
        return (self.info.get('Arguments') or '').split()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def close(self):
        self.host.close()
        assert self.temp.name.startswith('lively-web-probe-')
        for _ in range(30):
            try:
                shutil.rmtree(self.temp)
                return
            except OSError:
                time.sleep(.5)
        print(f'Temporary profile still locked: {self.temp}')
