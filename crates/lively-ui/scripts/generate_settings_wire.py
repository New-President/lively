from pathlib import Path
import re
root=Path(__file__).resolve().parents[3]
model=(root/'crates/lively-models/src/lib.rs').read_text().split('model! { SettingsModel {',1)[1].split('} }',1)[0]
fields=re.findall(r'(\w+): ([^\n]+?) => "([^"]+)"',model)
proto=(root/'crates/lively-ipc/proto/settings.proto').read_text().split('message SettingsDataModel {',1)[1].split('}',1)[0]
wire=re.findall(r'(\w+) (\w+) = \d+;',proto)
normalize=lambda s:re.sub('[^a-z0-9]','',s.lower())
alias={'lively_Gui_rendering':'UIMode','process_monitor_alogorithm':'ProcessMonitorAlgorithm','wallpaper_dirMove_existing_wallpaper_new_dir':'WallpaperDirMoveExistingWallpaperNewDir','updatedNotify':'IsUpdatedNotify','test_build':'IsTestBuild','screensaver_arrangement':'ScreensaverArragement','screensaver_idle_wait':'ScreensaverIdleDelay','screensaver_volume_global':'ScreensaverGlobalVolume','updated':'IsUpdated','screensaver_plugin_notify':'IsScreensaverPluginNotify','restart_after_lockscreen':'IsRestartAfterLockscreen'}
lookup={normalize(k):(f,t,k) for f,t,k in fields}
read=[];write=[]
for typ,name in wire:
 if typ=='GetScreensResponse':continue
 if normalize(alias.get(name,name)) not in lookup: print('Not in SettingsModel:',name); continue
 f,t,k=lookup[normalize(alias.get(name,name))]
 rust=re.sub('([a-z0-9])([A-Z])',r'\1_\2',name).lower()
 if t=='Option<String>':
  read.append(f'{f}: Some(wire.{rust}.clone()),');write.append(f'{rust}: value.{f}.clone().unwrap_or_default(),')
 elif t in ['bool','i32']:
  read.append(f'{f}: wire.{rust},');write.append(f'{rust}: value.{f},')
 else:
  read.append(f'{f}: lively_models::{t}(wire.{rust}),');write.append(f'{rust}: value.{f}.0,')
(root/'crates/lively-ui/src/settings_wire.rs').write_text('use lively_models::SettingsModel;\nuse lively_ipc::settings::SettingsDataModel;\npub fn from_wire(wire: &SettingsDataModel) -> SettingsModel {\n SettingsModel {\n'+ '\n'.join(read)+'\n..Default::default()\n}\n}\npub fn to_wire(value: &SettingsModel, previous: &SettingsDataModel) -> SettingsDataModel {\nSettingsDataModel {\n'+'\n'.join(write)+'\n..previous.clone()\n}\n}\n')


p=root/'crates/lively-ui/src/settings_wire.rs'
s=p.read_text().replace('lively_models::ScreensaverIdleTime(wire.screensaver_idle_wait)','lively_models::ScreensaverIdleTime(idle_minutes(wire.screensaver_idle_wait))').replace('screensaver_idle_wait: value.screensaver_idle_delay.0,','screensaver_idle_wait: idle_index(value.screensaver_idle_delay.0),')
s+='\nfn idle_minutes(index:i32)->i32 { [0,1,2,3,5,10,15,20,25,30,45,60,120].get(index as usize).copied().unwrap_or(index) }\nfn idle_index(minutes:i32)->i32 { [0,1,2,3,5,10,15,20,25,30,45,60,120].iter().position(|n|*n==minutes).map_or(minutes,|index|index as i32) }\n'
p.write_text(s)
