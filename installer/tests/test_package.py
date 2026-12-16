import hashlib,json,re,subprocess,tempfile,unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
SCRIPT=ROOT/'scripts/package.ps1'
class Packaging(unittest.TestCase):
 def invoke(self,*args):
  return subprocess.run(['pwsh','-NoProfile','-File',str(SCRIPT),*map(str,args)],capture_output=True,text=True)
 def test_languages(self):
  def names(p):
   s=p.read_text(encoding='utf-8-sig').split('[Languages]')[1].split('[Tasks]')[0]
   return re.findall(r'Name: "([^"]+)"',s)
  self.assertEqual(names(ROOT/'installer/lively.iss'),names(ROOT/'src/installer/Script_x64.iss'))
 def test_core_layout(self):
  script=SCRIPT.read_text()
  for source,name in [('runner.rs','Lively.UI.exe'),('host.rs','Lively.Player.Web.exe'),('watchdog.rs','Lively.Watchdog.exe')]:
   self.assertIn(name,(ROOT/'crates/lively-core/src'/source).read_text());self.assertIn("Name = '"+name+"'",script)
  factory=(ROOT/'crates/lively-core/src/native_factory.rs').read_text()
  for path in ['plugins/mpv/mpv.exe','plugins/vlc/vlc.exe']:
   self.assertIn(path,factory);self.assertIn(path,script)
  self.assertIn('Lively.Player.Media.exe',(ROOT/'crates/lively-player-media/src/launch.rs').read_text())
  self.assertIn("Name = 'Lively.Player.Media.exe'",script)
 def test_package_hashes_and_refusals(self):
  with tempfile.TemporaryDirectory(prefix='lively-installer-test-') as temp:
   t=Path(temp);target=t/'target';(target/'debug').mkdir(parents=True)
   names=['Lively.exe','lively-ui.exe','lively-player-web.exe','Lively_Player_Media.exe','Livelycu.exe','lively-watchdog.exe','lively-screensaver.exe']
   args=['-Profile','debug','-TargetDirectory',target,'-OutputDirectory',t/'out']
   r=self.invoke(*args);self.assertNotEqual(r.returncode,0)
   for n in names:self.assertIn(n,r.stderr)
   self.assertFalse((t/'out').exists())
   for n in names:(target/'debug'/n).write_bytes(n.encode())
   r=self.invoke(*args);self.assertEqual(r.returncode,0,r.stderr)
   out=t/'out';m=json.loads((out/'package.json').read_text(encoding='utf-8-sig'))
   expected={p.relative_to(out).as_posix() for p in out.rglob('*') if p.is_file() and p.name!='package.json'}
   self.assertEqual({f['path'] for f in m['files']},expected)
   for f in m['files']:
    b=(out/f['path']).read_bytes();self.assertEqual(f['bytes'],len(b));self.assertEqual(f['sha256'],hashlib.sha256(b).hexdigest())
   before=(out/'package.json').read_bytes();r=self.invoke(*args)
   self.assertNotEqual(r.returncode,0);self.assertIn('Output already exists',r.stderr);self.assertEqual(before,(out/'package.json').read_bytes())
   r=self.invoke('-TargetDirectory',target,'-OutputDirectory',t/'release')
   self.assertNotEqual(r.returncode,0);self.assertIn('release',r.stderr);self.assertIn('onnxruntime.dll',r.stderr);self.assertFalse((t/'release').exists())
 def test_assets(self):
  s=(ROOT/'installer/lively.iss').read_text(encoding='utf-8-sig')
  for path in re.findall(r'(\.\.\\src\\installer\\[^";\n]+)',s):
   self.assertTrue((ROOT/'installer'/path.replace('\\','/')).is_file(),path)
if __name__=='__main__':unittest.main(verbosity=2)
