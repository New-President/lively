import ctypes,hashlib,importlib.util,json,lzma,os,re,shutil,struct,subprocess,tempfile,unittest,zlib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
SCRIPT=ROOT/'scripts/package.ps1'
class Packaging(unittest.TestCase):
 def invoke(self,*args):
  return subprocess.run(['pwsh','-NoProfile','-File',str(SCRIPT),*map(str,args)],capture_output=True,text=True)
 def test_languages(self):
  def languages(p):
   s=p.read_text(encoding='utf-8-sig').split('[Languages]')[1].split('[Tasks]')[0]
   return re.findall(r'Name: "([^"]+)"; MessagesFile: "([^"]+)"',s)
  current=languages(ROOT/'installer/lively.iss');upstream=languages(ROOT/'installer/tests/upstream/Script_x64.iss')
  self.assertEqual(len(current),30)
  self.assertEqual([name for name,_ in current],[name for name,_ in upstream])
  for (name,message),(_,original) in zip(current,upstream):
   with self.subTest(language=name):
    if original.startswith('compiler:'):
     self.assertEqual(message,original)
    else:
     # Translations of upstream's own, in installer/assets/languages.
     self.assertEqual(message,'assets\\languages\\'+original.rsplit('\\',1)[1])
     self.assertTrue((ROOT/'installer'/message.replace('\\','/')).is_file())
 def test_core_layout(self):
  script=SCRIPT.read_text()
  for source,name in [('runner.rs','Lively.UI.exe'),('host.rs','Lively.Player.Web.exe'),('watchdog.rs','Lively.Watchdog.exe')]:
   self.assertIn(name,(ROOT/'crates/lively-core/src'/source).read_text());self.assertIn("Name = '"+name+"'",script)
  factory=(ROOT/'crates/lively-core/src/native_factory.rs').read_text()
  for path in ['plugins/vlc/vlc.exe','plugins/vlc']:
   self.assertIn(path,factory);self.assertIn(path,script)
  download=(ROOT/'crates/lively-core/src/mpv_download.rs').read_text()
  for path in ['plugins/mpv/mpv.exe','plugins/mpv/download.json']:
   self.assertIn(path,download);self.assertIn(path,script)
  self.assertIn('lively-ffmpeg.dll',(ROOT/'crates/lively-player-media/src/native/foreign.rs').read_text())
  mpv=json.loads((ROOT/'installer/mpv-download.json').read_text())
  for source in [mpv,mpv['runtime']]:
   self.assertTrue(source['url'].startswith('https://'));self.assertRegex(source['sha256'],'^[0-9a-f]{64}$');self.assertGreater(source['size'],0)
  self.assertEqual([Path(f).name for f in mpv['runtime']['files']],['msvcp140.dll','vcruntime140.dll','vcruntime140_1.dll'])
  self.assertIn('shipped.join("libvlc.dll").is_file()',factory)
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
   self.assertCountEqual([item['source'] for item in m['binaryInputs']],names)
   expected={p.relative_to(out).as_posix() for p in out.rglob('*') if p.is_file() and p.name!='package.json'}
   self.assertEqual({f['path'] for f in m['files']},expected)
   for f in m['files']:
    b=(out/f['path']).read_bytes();self.assertEqual(f['bytes'],len(b));self.assertEqual(f['sha256'],hashlib.sha256(b).hexdigest())
   before=(out/'package.json').read_bytes();r=self.invoke(*args)
   self.assertNotEqual(r.returncode,0);self.assertIn('Output already exists',r.stderr);self.assertEqual(before,(out/'package.json').read_bytes())
   r=self.invoke('-TargetDirectory',target,'-OutputDirectory',t/'release')
   self.assertNotEqual(r.returncode,0);self.assertIn('release',r.stderr);self.assertIn('lively-ffmpeg.dll',r.stderr);self.assertFalse((t/'release').exists())
 def test_identity_marker_in_packages(self):
  src=identity_source()
  self.assertIn('pub const MARKER_FILE: &str = "Lively.identity";',src)
  self.assertIn('pub const MARKER_UPSTREAM: &str = "upstream";',src)
  self.assertIn("Lively.identity",SCRIPT.read_text())
  with tempfile.TemporaryDirectory(prefix='lively-installer-test-') as temp:
   t=Path(temp);target=t/'target';(target/'debug').mkdir(parents=True)
   for n in ['Lively.exe','lively-ui.exe','lively-player-web.exe','Lively_Player_Media.exe','Livelycu.exe','lively-watchdog.exe','lively-screensaver.exe']:(target/'debug'/n).write_bytes(b'x')
   base=['-Profile','debug','-TargetDirectory',target]
   plan=self.invoke(*base,'-OutputDirectory',t/'plan','-Plan').stdout
   self.assertRegex(plan,r'debug\s+Rust\s');self.assertFalse((t/'plan').exists())
   r=self.invoke(*base,'-OutputDirectory',t/'rust');self.assertEqual(r.returncode,0,r.stderr)
   self.assertFalse((t/'rust/Lively.identity').exists())
   m=json.loads((t/'rust/package.json').read_text(encoding='utf-8-sig'));self.assertEqual(m['identity'],'Rust')
   r=self.invoke(*base,'-OutputDirectory',t/'up','-Identity','Upstream');self.assertEqual(r.returncode,0,r.stderr)
   marker=(t/'up/Lively.identity').read_bytes();self.assertEqual(marker.strip(),b'upstream')
   m=json.loads((t/'up/package.json').read_text(encoding='utf-8-sig'));self.assertEqual(m['identity'],'Upstream')
   entry=[f for f in m['files'] if f['path']=='Lively.identity'];self.assertEqual(len(entry),1)
   self.assertEqual(entry[0]['sha256'],hashlib.sha256(marker).hexdigest())
   r=self.invoke(*base,'-OutputDirectory',t/'bad','-Identity','Replacement')
   self.assertNotEqual(r.returncode,0);self.assertFalse((t/'bad').exists())
 def test_assets(self):
  s=(ROOT/'installer/lively.iss').read_text(encoding='utf-8-sig')
  paths=re.findall(r'((?:assets|\.\.)\\[^";\n]+)',s);self.assertEqual(len(paths),14)
  for path in paths:
   self.assertTrue((ROOT/'installer'/path.replace('\\','/')).is_file(),path)
 def test_release_bundle(self):
  self.assertIn('join("bundle").join(kind)',(ROOT/'crates/lively-core/src/initializer.rs').read_text())
  with tempfile.TemporaryDirectory(prefix='lively-installer-test-') as temp:
   t=Path(temp);target=t/'target';(target/'release').mkdir(parents=True);runtime=t/'runtime'
   fixture=Path(os.environ['SystemRoot'])/'System32/where.exe'
   for n in ['Lively.exe','lively-ui.exe','lively-player-web.exe','Lively_Player_Media.exe','Livelycu.exe','lively-watchdog.exe','lively-screensaver.exe']:shutil.copyfile(fixture,target/'release'/n)
   for n in ['lively-ffmpeg.dll','plugins/mpv/mpv.exe','plugins/vlc/vlc.exe','libvlc/win-x64/libvlc.dll','libvlc/win-x64/libvlccore.dll','libvlc/win-x64/plugins/p.dll','THIRD_PARTY_NOTICES.txt']:
    (runtime/n).parent.mkdir(parents=True,exist_ok=True)
    if n.endswith('.txt'):(runtime/n).write_bytes(b'fixture')
    else:shutil.copyfile(fixture,runtime/n)
   args=['-TargetDirectory',target,'-RuntimeDirectory',runtime,'-OutputDirectory',t/'out']
   r=self.invoke(*args);self.assertNotEqual(r.returncode,0)
   for n in ['wallpapers','themes']:self.assertIn(n,r.stderr)
   self.assertFalse((t/'out').exists())
   for n in ['bundle/wallpapers/1.zip','bundle/themes/1.zip']:
    (runtime/n).parent.mkdir(parents=True,exist_ok=True);(runtime/n).write_bytes(b'z')
   vswhere=Path(os.environ['ProgramFiles(x86)'])/'Microsoft Visual Studio/Installer/vswhere.exe'
   vc=Path(subprocess.check_output([str(vswhere),'-latest','-products','*','-requires',
    'Microsoft.VisualStudio.Component.VC.Tools.x86.x64','-property','installationPath'],text=True).strip())
   redist=max((vc/'VC/Redist/MSVC').glob('*/x64/Microsoft.VC*.CRT'),
    key=lambda p:tuple(map(int,p.parent.parent.name.split('.'))))
   # The 140_1 DLL imports msvcp140.dll, which in turn imports vcruntime140_1.dll.
   shutil.copyfile(redist/'msvcp140_1.dll',runtime/'plugins/mpv/mpv.exe')
   # A plain Cargo build carries the paths of the downloaded crates.
   with open(target/'release/Livelycu.exe','ab') as f:f.write(str(Path.home()/'.cargo').encode())
   # The app fetches mpv, and what it needs from Microsoft.
   r=self.invoke(*args);self.assertEqual(r.returncode,0,r.stderr)
   warnings=[l for l in r.stdout.splitlines() if 'WARNING' in l];self.assertEqual(len(warnings),1,r.stdout);self.assertIn('Livelycu.exe',warnings[0])
   self.assertEqual([p.name for p in (t/'out/plugins/mpv').iterdir()],['download.json'])
   self.assertEqual((t/'out/plugins/mpv/download.json').read_bytes(),(ROOT/'installer/mpv-download.json').read_bytes())
   args=['-IncludeMpv',*args[:-1],t/'offline'];r=self.invoke(*args);self.assertEqual(r.returncode,0,r.stderr)
   for n in ['bundle/wallpapers/1.zip','bundle/themes/1.zip']:self.assertEqual((t/'out'/n).read_bytes(),b'z')
   for n in ['msvcp140.dll','vcruntime140.dll','vcruntime140_1.dll']:
    self.assertEqual((t/'offline/plugins/mpv'/n).read_bytes(),(redist/n).read_bytes())
    self.assertFalse((t/'offline'/n).exists())
   self.assertFalse((t/'offline/plugins/mpv/msvcp140_1.dll').exists())
   self.assertTrue((t/'offline/plugins/mpv/mpv.exe').is_file())
   self.assertTrue((t/'out/lively-ffmpeg.dll').is_file())
   self.assertFalse((t/'out/plugins/vlc/vcruntime140.dll').exists())
   self.assertTrue(json.loads((t/'out/package.json').read_text(encoding='utf-8-sig'))['appLocalCrt'])
 def test_vlc_and_mpv_are_optional(self):
  with tempfile.TemporaryDirectory(prefix='lively-installer-test-') as temp:
   t=Path(temp);target=t/'target';(target/'debug').mkdir(parents=True);runtime=t/'runtime'
   for n in ['Lively.exe','lively-ui.exe','lively-player-web.exe','Lively_Player_Media.exe','Livelycu.exe','lively-watchdog.exe','lively-screensaver.exe']:(target/'debug'/n).write_bytes(b'x')
   for n in ['lively-ffmpeg.dll','plugins/mpv/mpv.exe','plugins/vlc/vlc.exe','THIRD_PARTY_NOTICES.txt','libvlc/NOTICE.txt','licenses/mpv-LICENSE.txt','licenses/VLC-COPYING.txt','licenses/ffmpeg-COPYING.txt']:
    (runtime/n).parent.mkdir(parents=True,exist_ok=True);(runtime/n).write_bytes(n.encode())
   for root in ['plugins/vlc','libvlc/win-x64']:
    for n in ['libvlc.dll','libvlccore.dll','plugins/p.dll']:
     p=runtime/root/n;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(n.encode())
   unique=runtime/'libvlc/win-x64/plugins/unique.dll';unique.write_bytes(b'only in libvlc')
   args=['-Profile','debug','-TargetDirectory',target,'-RuntimeDirectory',runtime]
   r=self.invoke('-Profile','debug','-TargetDirectory',target,'-IncludeVlc','-OutputDirectory',t/'no-runtime')
   self.assertNotEqual(r.returncode,0);self.assertIn('-IncludeVlc requires -RuntimeDirectory',r.stderr)
   # By default nothing of VLC is packaged, and the rest is.
   r=self.invoke(*args,'-OutputDirectory',t/'plain');self.assertEqual(r.returncode,0,r.stderr)
   self.assertEqual([p for p in (t/'plain').rglob('*vlc*')],[])
   self.assertEqual([p.name for p in (t/'plain/plugins/mpv').iterdir()],['download.json'])
   self.assertEqual([p.name for p in (t/'plain/licenses').iterdir()],['ffmpeg-COPYING.txt'])
   r=self.invoke(*args,'-IncludeMpv','-OutputDirectory',t/'offline');self.assertEqual(r.returncode,0,r.stderr)
   self.assertEqual([p.name for p in (t/'offline/plugins/mpv').iterdir()],['mpv.exe'])
   self.assertTrue((t/'offline/licenses/mpv-LICENSE.txt').is_file())
   self.assertFalse(json.loads((t/'plain/package.json').read_text(encoding='utf-8-sig'))['vlc'])
   args.append('-IncludeVlc')
   # VLC and libVLC share one copy under plugins/vlc.
   r=self.invoke(*args,'-OutputDirectory',t/'shared');self.assertEqual(r.returncode,0,r.stderr)
   out=t/'shared';self.assertEqual(list(out.rglob('libvlc.dll')),[out/'plugins/vlc/libvlc.dll'])
   self.assertFalse((out/'libvlc').exists());self.assertTrue((out/'plugins/vlc/vlc.exe').is_file())
   self.assertEqual((out/'plugins/vlc/plugins/unique.dll').read_bytes(),b'only in libvlc')
   self.assertEqual((out/'licenses/libvlc/NOTICE.txt').read_bytes(),b'libvlc/NOTICE.txt')
   manifest=json.loads((out/'package.json').read_text(encoding='utf-8-sig'));self.assertTrue(manifest['vlc'])
   self.assertEqual(sum(f['path'].endswith('/libvlc.dll') for f in manifest['files']),1)
   (runtime/'libvlc/win-x64/libvlc.dll').write_bytes(b'different version')
   r=self.invoke(*args,'-OutputDirectory',t/'conflict')
   self.assertNotEqual(r.returncode,0);self.assertIn('VLC distributions differ',r.stderr);self.assertFalse((t/'conflict').exists())
   self.assertEqual(len(list(runtime.rglob('libvlc.dll'))),2)

def identity_source():
 return (ROOT/'crates/lively-common/src/identity.rs').read_text(encoding='utf-8')

def preprocess(path,defines):
 """The #define/#ifdef subset of Inno's preprocessor that the installer scripts use."""
 values={};keep=[True];out=[]
 for line in path.read_text(encoding='utf-8-sig').splitlines():
  word=line.split(None,2)
  head=word[0] if word else ''
  if head in ('#ifdef','#ifndef'):keep.append(keep[-1] and ((word[1] in defines or word[1] in values)==(head=='#ifdef')))
  elif head=='#else':keep[-1]=keep[-2] and not keep[-1]
  elif head=='#endif':keep.pop()
  elif head=='#if':keep.append(False)
  elif not keep[-1]:continue
  elif head=='#define' and len(word)==3:values[word[1]]=word[2].strip('"')
  elif not head.startswith('#') and not line.lstrip().startswith(';'):
   out.append(re.sub(r'\{#(\w+)\}',lambda m:values.get(m[1],m[0]),line))
 return out

class Installer(unittest.TestCase):
 upstream=preprocess(ROOT/'installer/tests/upstream/Script_x64.iss',[])
 release=preprocess(ROOT/'installer/lively.iss',['Release','PackageDir'])
 side=preprocess(ROOT/'installer/lively.iss',['SideBySide','PackageDir'])
 def setting(self,lines,name):
  return [l.split('=',1)[1] for l in lines if l.startswith(name+'=')]
 def rows(self,lines,start):
  return [l.strip().rstrip(';') for l in lines if l.startswith(start)]
 def test_one_identity_must_be_chosen(self):
  s=(ROOT/'installer/lively.iss').read_text(encoding='utf-8-sig')
  self.assertIn('#if Defined(Release) == Defined(SideBySide)\n  #error',s)
 def test_release_matches_upstream(self):
  for name in ['AppId','AppMutex','PrivilegesRequired','PrivilegesRequiredOverridesAllowed','OutputBaseFilename','MinVersion','DisableProgramGroupPage','DisableWelcomePage','UninstallDisplayIcon']:
   self.assertEqual(self.setting(self.release,name),self.setting(self.upstream,name),name)
   self.assertTrue(self.setting(self.release,name),name)
  # The app has its own name; everything an upgrade needs is upstream's.
  self.assertEqual(self.setting(self.release,'AppName'),['Rustly Wallpaper'])
  self.assertEqual(self.setting(self.release,'DefaultDirName'),['{autopf}\\Rustly Wallpaper'])
  for start in ['Root: HKCU','Name: "{autoprograms}','Name: "{autodesktop}','Name: "desktopicon"']:
   self.assertEqual(self.rows(self.release,start),[row.replace('Lively Wallpaper','Rustly Wallpaper') for row in self.rows(self.upstream,start)],start)
  self.assertFalse(any('--data-dir' in l for l in self.release))
  delete=lambda lines:[l.strip() for l in lines if 'DelTree(' in l]
  self.assertEqual(delete(self.release),delete(self.upstream))
  messages=lambda lines:[l for l in lines if '.DeleteEverythigMsgBox=' in l]
  self.assertEqual(messages(self.release),messages(self.upstream))
  launch=[l for l in self.release if l.startswith('Filename: "{app}')]
  self.assertEqual(len(launch),1);self.assertIn('postinstall; Check: AutoLaunch',launch[0])
  self.assertIn("'/NOAUTOLAUNCH'",'\n'.join(self.release))
 def test_package_identity_checks(self):
  s=(ROOT/'installer/lively.iss').read_text(encoding='utf-8-sig')
  self.assertIn('#if !FileExists(PackageDir + "\\Lively.identity")',s)
  self.assertIn('#if FileExists(PackageDir + "\\Lively.identity")',s)
  self.assertLess(s.index('#if !FileExists'),s.index('#ifndef AppVersion'))
 def test_compile_release_code(self):
  compiler=shutil.which('ISCC.exe')
  if not compiler and os.environ.get('LOCALAPPDATA'):
   candidate=Path(os.environ['LOCALAPPDATA'])/'Programs/Inno Setup 6/ISCC.exe'
   if candidate.is_file():compiler=str(candidate)
  if not compiler:self.skipTest('Inno Setup compiler is unavailable')
  with tempfile.TemporaryDirectory(prefix='lively-inno-test-') as temp:
   stage=Path(temp)
   (stage/'Lively.identity').write_text('upstream',encoding='ascii')
   result=subprocess.run([compiler,'/Q','/O-','/O'+temp,'/DRelease',
    '/DPackageDir='+temp,str(ROOT/'installer/lively.iss')],
    capture_output=True,text=True,timeout=60)
   self.assertEqual(result.returncode,0,result.stdout+result.stderr)
 def _iscc(self):
  compiler=shutil.which('ISCC.exe')
  if not compiler and os.environ.get('LOCALAPPDATA'):
   candidate=Path(os.environ['LOCALAPPDATA'])/'Programs/Inno Setup 6/ISCC.exe'
   if candidate.is_file():compiler=str(candidate)
  return compiler
 def _decompress_inno_setup_header(self,exe_bytes):
  idx=exe_bytes.rfind(b'Inno Setup Setup Data (')
  self.assertNotEqual(idx,-1,'compiled setup header banner missing')
  # Inno Setup 6.7 header block: CRC32 + 4096-byte chunks starting at +130, carrying LZMA1.
  p=idx+130;raw=bytearray()
  while p+4<len(exe_bytes):
   want=struct.unpack_from('<I',exe_bytes,p)[0]
   chunk=exe_bytes[p+4:p+4+4096]
   if (zlib.crc32(chunk)&0xffffffff)==want:
    raw.extend(chunk);p+=4+len(chunk)
   else:
    for rem in range(1,min(4096,len(exe_bytes)-p-4)+1):
     if (zlib.crc32(exe_bytes[p+4:p+4+rem])&0xffffffff)==want:
      raw.extend(exe_bytes[p+4:p+4+rem]);p+=4+rem;break
    break
  self.assertGreater(len(raw),5,'empty Inno Setup header stream')
  dec=lzma.LZMADecompressor(format=lzma.FORMAT_RAW,filters=[lzma._decode_filter_properties(lzma.FILTER_LZMA1,bytes(raw[:5]))])
  return dec.decompress(bytes(raw[5:]))
 def test_compiled_min_version_enforces_10_0_18362(self):
  """INST-02: compiled setup metadata encodes MinVersion=10.0.18362."""
  compiler=self._iscc()
  if not compiler:self.skipTest('Inno Setup compiler is unavailable')
  with tempfile.TemporaryDirectory(prefix='lively-inno-minver-') as temp:
   t=Path(temp);stage=t/'stage';out=t/'out';out2=t/'out2'
   for d in [stage,out,out2]:d.mkdir()
   (stage/'Lively.identity').write_text('upstream',encoding='ascii')
   r=subprocess.run([compiler,'/Q','/O'+str(out),'/DRelease',
    '/DPackageDir='+str(stage),str(ROOT/'installer/lively.iss')],
    capture_output=True,text=True,timeout=60)
   self.assertEqual(r.returncode,0,r.stdout+r.stderr)
   exe=out/'lively_installer.exe';self.assertTrue(exe.is_file())
   hdr=self._decompress_inno_setup_header(exe.read_bytes())
   self.assertIn('Rustly Wallpaper'.encode('utf-16-le'),hdr)
   packed_18362=struct.pack('<I',(10<<24)|(0<<16)|18362)
   offset=hdr.find(packed_18362)
   self.assertNotEqual(offset,-1,'packed MinVersion 10.0.18362 missing from compiled header')
   # Prove this exact offset is TSetupHeader.MinVersion by compiling a temporary copy with 10.0.19041.
   mutated=(ROOT/'installer/lively.iss').read_text(encoding='utf-8-sig').replace('MinVersion=10.0.18362','MinVersion=10.0.19041')
   tmp_iss=t/'mutated.iss'
   tmp_iss.write_text(mutated.replace('assets\\',str(ROOT/'installer/assets')+'\\').replace('..\\LICENSE',str(ROOT/'LICENSE')),encoding='utf-8-sig')
   r2=subprocess.run([compiler,'/Q','/O'+str(out2),'/DRelease',
    '/DPackageDir='+str(stage),str(tmp_iss)],
    capture_output=True,text=True,timeout=60)
   self.assertEqual(r2.returncode,0,r2.stdout+r2.stderr)
   hdr2=self._decompress_inno_setup_header((out2/'lively_installer.exe').read_bytes())
   packed_19041=struct.pack('<I',(10<<24)|(0<<16)|19041)
   self.assertEqual(hdr2[offset:offset+4],packed_19041)
 def test_compiled_output_filename_matches_core_updater(self):
  """INST-12: ISCC produces exactly the updater's supported installer filename."""
  compiler=self._iscc()
  if not compiler:self.skipTest('Inno Setup compiler is unavailable')
  with tempfile.TemporaryDirectory(prefix='lively-inno-name-') as temp:
   t=Path(temp);stage=t/'stage';out=t/'out'
   stage.mkdir();out.mkdir()
   (stage/'Lively.identity').write_text('upstream',encoding='ascii')
   r=subprocess.run([compiler,'/Q','/O'+str(out),'/DRelease',
    '/DPackageDir='+str(stage),str(ROOT/'installer/lively.iss')],
    capture_output=True,text=True,timeout=60)
   self.assertEqual(r.returncode,0,r.stdout+r.stderr)
   produced=[p.name for p in out.iterdir() if p.is_file()]
   self.assertEqual(produced,['lively_installer.exe'])
 def test_webview_bootstrapper_only_when_missing(self):
  s=(ROOT/'installer/lively.iss').read_text(encoding='utf-8-sig')
  files=s.split('[Files]')[1].split('[Icons]')[0]
  self.assertNotIn('MicrosoftEdgeWebView2RuntimeInstallerX64.exe',s)
  self.assertNotIn('Webview2Setup',files,'it is downloaded where it is needed')
  run=s.split('[Run]')[1].split('[Code]')[0];self.assertNotIn('Webview2Setup.exe',run)
  ensure=s.split('function EnsureWebView2(): String;')[1].split('// event fired')[0]
  self.assertRegex(ensure,r'if not WebView2NeedsInstall\(\) then\s+Exit;')
  self.assertLess(ensure.index('Exit;'),ensure.index('DownloadTemporaryFile('))
  self.assertLess(ensure.index('Exit;'),ensure.index('if not Exec('))
  # The address the interface uses too, Microsoft's own.
  address=re.search(r'DOWNLOAD_URL: &str = "([^"]+)"',(ROOT/'crates/lively-ui/src/webview.rs').read_text(encoding='utf-8'))[1]
  self.assertTrue(address.startswith('https://go.microsoft.com/'));self.assertIn("'"+address+"'",ensure)
  self.assertIn("'/silent /install'",ensure);self.assertIn('ewWaitUntilTerminated',ensure)
  self.assertIn('else if WebView2NeedsInstall() then',ensure)
  detect=s.split('function WebView2NeedsInstall(): Boolean;')[1].split('function EnsureWebView2')[0]
  for view in ['HKLM32','HKCU32','HKLM64','HKCU64']:self.assertIn('WebView2VersionPresent('+view+')',detect)
  self.assertIn('F3017226-FE2A-4295-8BDF-00C3A9A7E4C5',s)
  self.assertIn("(Trim(Version) <> '') and (Trim(Version) <> '0.0.0.0')",s)
  prepare=s.split('function PrepareToInstall(')[1].split('function CmdLineParamNotExists')[0]
  self.assertLess(prepare.index('EnsureWebView2()'),prepare.index('GetUninstallString()'))
  self.assertRegex(prepare,r"if Result <> '' then\s+Exit;")
 def test_setup_uses_app_local_crt(self):
  s=(ROOT/'installer/lively.iss').read_text(encoding='utf-8-sig')
  self.assertNotIn('VC_redist.x64.exe',s)
  self.assertNotIn('VCRedistNeedsInstall',s)
 def test_solid_lzma2_compression(self):
  for name,value in [('Compression','lzma2/ultra64'),('LZMADictionarySize','65536'),('LZMANumFastBytes','273'),('LZMANumBlockThreads','1'),('SolidCompression','yes')]:
   self.assertEqual(self.setting(self.release,name),[value])
 def test_installer_names_match_the_apps_identity(self):
  """Data folder and Run value written by Setup are what the app itself uses."""
  src=identity_source()
  for lines,shown,name,run in [(self.side,'Rustly Wallpaper Dev','Lively Wallpaper Rust','LivelyRust'),(self.release,'Rustly Wallpaper','Lively Wallpaper','Lively')]:
   self.assertEqual(self.setting(lines,'AppName'),[shown])
   self.assertNotIn('{localappdata}\\'+shown,'\n'.join(lines))
   self.assertIn('"'+name+'"',src);self.assertIn('"'+run+'"',src)
   self.assertIn('ValueName: "'+run+'"',self.rows(lines,'Root: HKCU')[0])
   self.assertIn('{localappdata}\\'+name+"'",'\n'.join(lines))
  self.assertIn('Identity::Rust => "LivelyRust"',src);self.assertIn('Identity::Upstream => "Lively"',src)
  self.assertIn('Identity::Rust => "Lively Wallpaper Rust"',src);self.assertIn('Identity::Upstream => "Lively Wallpaper"',src)
 def test_side_by_side_touches_nothing_of_upstream(self):
  self.assertNotEqual(self.setting(self.side,'AppId'),self.setting(self.upstream,'AppId'))
  self.assertEqual(self.setting(self.side,'AppName'),['Rustly Wallpaper Dev'])
  self.assertEqual(self.setting(self.side,'AppMutex'),[])
  self.assertIn('ValueName: "LivelyRust"',self.rows(self.side,'Root: HKCU')[0])
  # Its own identity keeps it away from upstream's data, so it needs no --data-dir, which
  # would also make the core treat it as a private test profile with no tray or first run.
  starts=[l for l in self.side if 'Filename: "{app}\\Lively.exe"' in l or l.startswith('Root: HKCU') or l.startswith('Name: "{auto')]
  self.assertEqual(len(starts),4)
  self.assertNotIn('--data-dir','\n'.join(self.side))
  self.assertEqual([l for l in self.side if 'Lively.exe' in l and 'Parameters' in l],[])
  self.assertNotIn('{localappdata}\\Lively Wallpaper\'','\n'.join(self.side))
 def test_running_app_names_match_the_core(self):
  s='\n'.join(self.release)
  window=(ROOT/'crates/lively-core/src/message_window.rs').read_text()
  self.assertIn("CoreWindowClass = 'LivelyRust.Core.MessageWindow';",s)
  self.assertIn('w!("LivelyRust.Core.MessageWindow")',window)
  self.assertIn("CorePipePrefix = 'Grpc_LIVELY-RS:';",s)
  self.assertIn(r'\\.\pipe\Grpc_LIVELY-RS:{sid}:{session}',(ROOT/'crates/lively-ipc/src/pipe.rs').read_text())
  self.assertIn('function InitializeSetup',s);self.assertIn('function InitializeUninstall',s)
 def test_pipe_patterns_find_a_running_core(self):
  """The wildcard search Setup uses, against a real named pipe."""
  from ctypes import wintypes
  k=ctypes.WinDLL('kernel32',use_last_error=True)
  k.CreateNamedPipeW.restype=k.FindFirstFileW.restype=wintypes.HANDLE
  k.FindClose.argtypes=k.CloseHandle.argtypes=[wintypes.HANDLE]
  invalid=wintypes.HANDLE(-1).value
  def found(pattern):
   data=ctypes.create_string_buffer(592)
   h=k.FindFirstFileW(pattern,data)
   if h==invalid:return False
   k.FindClose(h);return True
  session=987000+os.getpid()%1000
  prefix='\\\\.\\pipe\\Grpc_LIVELY-RS:'
  self.assertFalse(found(prefix+'*:'+str(session)))
  pipe=k.CreateNamedPipeW(f'{prefix}S-1-5-21-test:{session}',3,0,1,0,0,0,None)
  self.assertNotEqual(pipe,invalid)
  try:
   self.assertTrue(found(prefix+'*'))
   self.assertTrue(found(prefix+'*:'+str(session)))
   self.assertFalse(found(prefix+'*:'+str(session+1)))
  finally:k.CloseHandle(pipe)
 def test_screensaver_stub_looks_for_the_key_setup_writes(self):
  """SCR2-07, INST-04: Inno names the uninstall key after the AppId, unescaping only the opening brace pair."""
  src=(ROOT/'crates/lively-screensaver/src/lib.rs').read_text(encoding='utf-8')
  for lines,const in [(self.release,'APP_ID'),(self.side,'RUST_APP_ID')]:
   app_id=self.setting(lines,'AppId')[0]
   self.assertTrue(app_id.startswith('{{') and app_id.endswith('}}'),app_id)
   guid='{'+app_id[2:-2]+'}'
   self.assertRegex(src,const+r': &str = "'+re.escape(guid)+'"')
   # The one that upstream's Lively.Utility.Screensaver/Program.cs looks for.
   if const=='APP_ID':self.assertEqual(guid,'{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}')
  self.assertIn('"SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\"',src)
  self.assertIn('key.push("_is1")',src)
  self.assertIn('(RUST_APP_ID, "}"),',src);self.assertIn('(APP_ID, "}"),',src)
 def test_the_licence_of_every_library_is_shipped(self):
  spec=importlib.util.spec_from_file_location('licences',ROOT/'scripts/third-party-licenses.py')
  script=importlib.util.module_from_spec(spec);spec.loader.exec_module(script)
  linked={' '.join(key) for key in script.linked()}
  heads=script.OUTPUT.read_text(encoding='utf-8').split(script.RULE+'\n')[1::2]
  listed={line for head in heads for line in head.splitlines()}
  self.assertGreater(len(linked),100)
  self.assertEqual(sorted(linked^listed),[],'run scripts/third-party-licenses.py')
if __name__=='__main__':unittest.main(verbosity=2)
