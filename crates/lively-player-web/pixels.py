"""Does a browser flag change the picture? Same page, same virtual time, same inputs.

Each capture starts a fresh player, reloads the page with clocks, randomness, timers
and animation frames replaced by a script, steps a fixed number of frames and takes a
screenshot. Two captures without the flag give the noise floor; a flag counts as
changing pixels only when it differs by more than that. Only copies of installed
wallpapers are opened. `draw-rate` counts how often each canvas really redraws.

  python pixels.py compare --exe PLAYER --flag=--disable-gpu-rasterization [--only Rain]
  python pixels.py draw-rate --exe PLAYER [--fps native,30,15] [--only "Simple System"]
  python pixels.py video --exe PLAYER        (writes the synthetic video wallpaper)
"""
import argparse
import base64
import io
import json
import pathlib
import time

from player_client import LIBRARY, Wallpaper

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
VIDEO = ROOT / 'bench/fixtures/video-wallpaper'

# Everything that varies between two loads is replaced before page scripts run.
DETERMINISTIC = r'''(()=>{
let seed=12345; Math.random=()=>{seed=(seed+0x6D2B79F5)|0;let t=Math.imul(seed^(seed>>>15),1|seed);
t^=t+Math.imul(t^(t>>>7),61|t);return((t^(t>>>14))>>>0)/4294967296};
const start=1800000000000; let now=0;
const RealDate=Date; const realTimeout=window.setTimeout.bind(window);
class FakeDate extends RealDate{constructor(...a){if(a.length)super(...a);else super(start+Math.floor(now))}
static now(){return start+Math.floor(now)}}
window.Date=FakeDate; performance.now=()=>now;
let ids=0; const timers=new Map(); let frames=new Map();
const timer=(f,ms,every,args)=>{const id=++ids;timers.set(id,{f,at:now+Math.max(0,+ms||0),every:every?Math.max(1,+ms||1):0,args});return id};
window.setTimeout=(f,ms,...args)=>timer(f,ms,false,args);
window.setInterval=(f,ms,...args)=>timer(f,ms,true,args);
window.clearTimeout=window.clearInterval=id=>{timers.delete(id)};
window.requestAnimationFrame=f=>{const id=++ids;frames.set(id,f);return id};
window.cancelAnimationFrame=id=>{frames.delete(id)};
const call=(f,args)=>{try{typeof f==='function'?f(...args):eval(f)}catch(e){console.error(e)}};
window.__det={
 step(count,feed){for(let i=0;i<count;i++){now+=1000/60;
   if(feed&&i%60===0&&typeof window.livelySystemInformation==='function')window.livelySystemInformation(JSON.stringify({
     NameCpu:'Synthetic CPU',NameGpu:'Synthetic GPU',NameNetCard:'Synthetic Network',CurrentCpu:10+(i/60*7)%65,
     CurrentGpu3D:5+(i/60*3)%55,CurrentRamAvail:8192+(i/60*137)%4096,TotalRam:32768,
     CurrentNetDown:100000+(i/60*120001)%5000000,CurrentNetUp:50000+(i/60*70001)%1000000}));
   for(const [id,t] of [...timers].sort((a,b)=>a[1].at-b[1].at||a[0]-b[0])){if(t.at>now||!timers.has(id))continue;
     if(t.every)t.at+=t.every;else timers.delete(id);call(t.f,t.args)}
   const due=frames;frames=new Map();for(const f of due.values())call(f,[now])}
  for(const a of document.getAnimations()){a.pause();a.currentTime=now}
  return true},
 async settle(){for(const v of document.querySelectorAll('video')){v.pause();
   await new Promise(r=>{v.onseeked=r;v.currentTime=1;realTimeout(r,3000)})}
  await new Promise(r=>realTimeout(r,500));return true}
};})()'''

PROBE = r'''(()=>{const counts=window.__draws={};
const note=c=>{const key=(c.id||'canvas')+':'+c.width+'x'+c.height;const e=counts[key]||(counts[key]={draws:0,last:-1});
const t=Math.round(performance.now()/4);if(t!==e.last){e.draws++;e.last=t}};
const wrap=(proto,names)=>{if(!proto)return;for(const n of names){const f=proto[n];if(f)proto[n]=function(...a){note(this.canvas);return f.apply(this,a)}}};
wrap(CanvasRenderingContext2D.prototype,['clearRect','fillRect','drawImage']);
for(const G of [window.WebGLRenderingContext,window.WebGL2RenderingContext])wrap(G&&G.prototype,['drawArrays','drawElements','drawArraysInstanced','drawElementsInstanced']);
return true})()'''


def wallpapers():
    found = {}
    for folder in sorted(LIBRARY.iterdir()) + ([VIDEO] if VIDEO.exists() else []):
        info = folder / 'LivelyInfo.json'
        if info.exists():
            data = json.loads(info.read_text(encoding='utf-8-sig'))
            if data.get('Type') == 1:
                found[data['Title']] = folder
    return {title: folder for title, folder in found.items() if not A.only or title in A.only.split(',')}


def screenshot(folder, flags):
    from PIL import Image  # only `compare` needs Pillow
    with Wallpaper(A.exe, folder, flags) as page:
        host = page.host
        host.cdp('Page.enable')
        host.cdp('Page.addScriptToEvaluateOnNewDocument', {'source': DETERMINISTIC})
        host.cdp('Page.reload', {'ignoreCache': True})
        host.wait(2)
        time.sleep(1.5)  # images and shaders load on real time
        feed = '--system-information' in page.arguments
        # Warm-up steps let pages that load assets from frame callbacks finish loading.
        for _ in range(3):
            host.evaluate('__det.step(2,false)')
            time.sleep(.5)
        host.evaluate(f'__det.step({A.frames},{json.dumps(feed)})')
        host.evaluate('__det.settle()', wait=True)
        data = host.cdp('Page.captureScreenshot', {'format': 'png'})['data']
    return Image.open(io.BytesIO(base64.b64decode(data))).convert('RGB')


def difference(a, b):
    from PIL import ImageChops
    if a.size != b.size:
        return {'sizeMismatch': [a.size, b.size]}
    delta = ImageChops.difference(a, b)
    r, g, bl = delta.split()
    worst = ImageChops.lighter(ImageChops.lighter(r, g), bl)
    histogram = worst.histogram()
    total = a.size[0] * a.size[1]
    return {'maxChannelDifference': max((i for i, n in enumerate(histogram) if n), default=0),
            'changedPixelPercent': round(100 * (total - histogram[0]) / total, 4),
            'over8Percent': round(100 * sum(histogram[9:]) / total, 4),
            'meanDifference': round(sum(i * n for i, n in enumerate(histogram)) / total, 4)}


def compare():
    A.out.mkdir(parents=True, exist_ok=True)
    stamp = time.strftime('%Y%m%d-%H%M%S')
    report = {'flag': A.flag, 'frames': A.frames, 'results': {}}
    for title, folder in wallpapers().items():
        slug = ''.join(c if c.isalnum() else '-' for c in title)
        try:
            images = {name: screenshot(folder, flags) for name, flags in
                      [('default', ''), ('control', ''), ('flag', A.flag)]}
            for name, image in images.items():
                image.save(A.out / f'{stamp}-{slug}-{name}.png')
            entry = {'noise': difference(images['default'], images['control']),
                     'flag': difference(images['default'], images['flag']),
                     'blank': len(images['default'].getcolors(1 << 24)) < 2}
        except Exception as error:
            entry = {'error': str(error)[:400]}
        report['results'][title] = entry
        print(f'{title:28} {json.dumps(entry)}', flush=True)
        (A.out / f'{stamp}-compare.json').write_text(json.dumps(report, indent=2), encoding='utf-8')


def draw_rate():
    A.out.mkdir(parents=True, exist_ok=True)
    report = {}
    for title, folder in wallpapers().items():
        for cap in A.fps.split(','):
            try:
                with Wallpaper(A.exe, folder, fps=None if cap == 'native' else int(cap)) as page:
                    host = page.host
                    feed = '--system-information' in page.arguments
                    info = {'Type': 10, 'Info': {'NameCpu': 'C', 'NameGpu': 'G', 'NameNetCard': 'N', 'CurrentCpu': 20,
                                                 'CurrentGpu3D': 10, 'CurrentRamAvail': 8192, 'TotalRam': 32768,
                                                 'CurrentNetDown': 1000, 'CurrentNetUp': 1000}}
                    for _ in range(3):
                        if feed:
                            host.send(id='a', msg=info)
                        time.sleep(1)
                    host.evaluate(PROBE)
                    start = host.evaluate('performance.now()')
                    for _ in range(8):
                        if feed:
                            host.send(id='a', msg=info)
                        time.sleep(1)
                    counts, end = host.evaluate('[__draws,performance.now()]')
                    rates = {key: round(value['draws'] * 1000 / (end - start), 1) for key, value in counts.items()}
            except Exception as error:
                rates = {'error': str(error)[:300]}
            report[f'{title} @ {cap}'] = rates
            print(f'{title:28} {cap:7} redraws/s {rates}', flush=True)
    (A.out / f'{time.strftime("%Y%m%d-%H%M%S")}-draw-rate.json').write_text(json.dumps(report, indent=2), encoding='utf-8')


def video():
    """Record a moving 1080p clip inside the browser and wrap it as a video wallpaper."""
    VIDEO.mkdir(parents=True, exist_ok=True)
    (VIDEO / 'LivelyInfo.json').write_text(json.dumps(
        {'Title': 'Synthetic Video', 'Type': 1, 'FileName': 'index.html'}), encoding='utf-8')
    (VIDEO / 'index.html').write_text(
        '<!doctype html><meta charset="utf-8"><style>html,body{margin:0;height:100%;overflow:hidden}'
        'video{width:100%;height:100%;object-fit:cover}</style><video autoplay loop muted src="clip.webm"></video>',
        encoding='utf-8')
    record = r'''new Promise(done=>{const c=document.createElement('canvas');c.width=1920;c.height=1080;const x=c.getContext('2d');
let n=0;const draw=()=>{n++;const g=x.createLinearGradient(0,0,1920,1080);g.addColorStop(0,'hsl('+(n%360)+',60%,40%)');
g.addColorStop(1,'hsl('+((n+120)%360)+',60%,20%)');x.fillStyle=g;x.fillRect(0,0,1920,1080);
for(let i=0;i<40;i++){x.fillStyle='hsl('+(i*9)+',80%,60%)';x.beginPath();x.arc((i*197+n*(3+i%5))%1920,(i*131+n*2)%1080,30+i%50,0,7);x.fill()}};
draw();const t=setInterval(draw,1000/30);const r=new MediaRecorder(c.captureStream(30),{mimeType:'video/webm;codecs=vp9',videoBitsPerSecond:6000000});
const parts=[];r.ondataavailable=e=>parts.push(e.data);r.onstop=()=>{clearInterval(t);const f=new FileReader();
f.onload=()=>done(f.result.split(',')[1]);f.readAsDataURL(new Blob(parts))};r.start();setTimeout(()=>r.stop(),8000)})'''
    empty = VIDEO / 'clip.webm'
    empty.write_bytes(b'')
    with Wallpaper(A.exe, VIDEO) as page:
        empty.write_bytes(base64.b64decode(page.host.evaluate(record, wait=True)))
    print(f'{empty} {empty.stat().st_size} bytes')


if __name__ == '__main__':
    P = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    P.add_argument('command', choices=['compare', 'draw-rate', 'video'])
    P.add_argument('--exe', type=pathlib.Path, required=True)
    P.add_argument('--flag', default='--disable-gpu-rasterization')
    P.add_argument('--only', default='')
    P.add_argument('--frames', type=int, default=600)
    P.add_argument('--fps', default='native,30,15', help='draw-rate: caps to compare')
    P.add_argument('--out', type=pathlib.Path, default=ROOT / 'bench/results/pixels')
    A = P.parse_args()
    A.exe = A.exe.resolve()
    {'compare': compare, 'draw-rate': draw_rate, 'video': video}[A.command]()
