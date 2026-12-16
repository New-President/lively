"""Checkpoint inventory. A counterpart listed as partial is not a parity claim."""
from pathlib import Path
import re
root=Path(__file__).resolve().parents[3]
source=root/'src/Lively/Lively'
files={source/name for name in ['App.xaml.cs','AppInitializer.cs','Core/WinDesktopCore.cs','Commandline/CommandHandler.cs','Helpers/WindowsStartup.cs','Helpers/SystemIdleUtil.cs']}
for folder in ['Core/Wallpapers','Core/Watchdog','Factories','RPC','Services','Themes','Views']:
    files.update((source/folder).glob('*.cs'))
mapping={
 'App.xaml.cs':'host::run, message_window, state; partial startup/exit, crash logging and first-run UI open',
 'AppInitializer.cs':'initializer::seed_player_defaults, State::open; bundles, migration, splash and cleanup open',
 'Core/WinDesktopCore.cs':'wallpapers::Wallpapers, host pending replies, playback/input and layouts; web path only, additional coverage open',
 'Commandline/CommandHandler.cs':'commandline::execute with lively-cli grammar; web verbs partial, random/import/startup/icons/screensaver open',
 'Core/Watchdog/WatchdogProcess.cs':'watchdog::Watchdog/Worker; acknowledged lazy actor, no helper job, crash fixture passes',
 'Core/Watchdog/IWatchdogService.cs':'watchdog::Watchdog public command facade',
 'Services/UserSettingsService.cs':'state::State, settings_generated, resolve_display; persistence/mapping, incomplete OS side effects and migration',
 'Services/ResourceService.cs':'resources::Resources and convert_resources.py; active table only, original keys retained',
 'Services/RunnerService.cs':'runner::Runner; owned UI job/stdin, show/close/restart/rectangle, watchdog PID tracking',
 'Services/Systray.cs':'OPEN: tray icon/menu/balloons',
 'Services/ScreensaverService.cs':'OPEN: fade/preview/idle/lock and screensaver lifecycle',
 'Services/TranslucentTBService.cs':'OPEN: taskbar theme integration',
 'Services/WindowService.cs':'message_window handles broadcasts only; diagnostic/debug/preview windows OPEN',
 'Helpers/WindowsStartup.cs':'OPEN: identity constants only; no Run-key writes performed',
 'Helpers/SystemIdleUtil.cs':'lively-desktop session/playback provide lock/power snapshots; screensaver idle/audio checks OPEN',
 'Factories/LivelyPropertyFactory.cs':'wallpapers::set property-copy path and persist_property; web-tested, other player routing open',
 'Factories/ILivelyPropertyFactory.cs':'wallpapers::set property-copy orchestration',
 'Factories/WallpaperPluginFactory.cs':'wallpapers::set; typed shared web player only; media/program/picture routing OPEN',
 'Factories/IWallpaperPluginFactory.cs':'wallpapers::set; partial web implementation',
 'Core/Wallpapers/WebWebView2.cs':'player_host::WebHost + wallpapers::Wallpapers; actual browser implementation lively-player-web',
 'Core/Wallpapers/WebCefSharpProcess.cs':'same shared WebView2 backend; CEF-specific implementation intentionally not duplicated',
 'Core/Wallpapers/VideoMpvPlayer.cs':'lively-player-media::mpv backend exists; core routing OPEN',
 'Core/Wallpapers/VideoVlcPlayer.cs':'lively-player-media::launch::vlc_exe_args exists; core routing OPEN',
 'Core/Wallpapers/VideoWmfProcess.cs':'lively-player-media::launch WMF process contract exists; core routing OPEN',
 'Core/Wallpapers/VideoLibVlcPlayer.cs':'lively-player-media::launch libVLC process contract exists; core routing OPEN',
 'Core/Wallpapers/ExtPrograms.cs':'OPEN: application wallpaper launcher/window readiness/controls',
 'Core/Wallpapers/PictureWinAPI.cs':'lively-desktop::picture backend exists; core routing/automatic pictures OPEN',
 'Core/Wallpapers/DwmThumbnailPlayer.cs':'lively-desktop::thumbnail backend exists; core preview window orchestration OPEN',
 'RPC/CommandsServer.cs':'rpc::Bridge + host::handle; UI/automation/shutdown implemented, debugger/screensaver OPEN',
 'RPC/DisplayManagerServer.cs':'rpc::Bridge, physical/virtual display queries and broadcast subscriptions; sequence coverage incomplete',
 'RPC/UserSettingsServer.cs':'settings_generated + host::handle; preserved hand edits, partial immediate side effects',
 'RPC/WinDesktopCoreServer.cs':'host pending load/screenshot replies and web lifecycle; preview/create/edit explicitly Unimplemented',
 'RPC/AppUpdateServer.cs':'updater::Updater + host; fork-only repo config and SHA-256 gate, scheduling/channel-install/UI failure flow OPEN',
}
rows=['# Upstream class inventory at the core checkpoint','',
      'This includes backend classes owned by other crates to make the boundary visible. Partial/open rows are not completed parity. No commits were made.','',
      '| Source | Class or interface | Rust counterpart / remaining work |','|---|---|---|']
for path in sorted(files):
    if not path.is_file():continue
    relative=path.relative_to(source).as_posix()
    classes=re.findall(r'^\s*(?:(?:public|internal|private|protected|sealed|abstract|static|partial|new)\s+)*(?:class|interface|enum)\s+(\w+)',path.read_text(encoding='utf-8-sig'),re.M)
    counterpart=mapping.get(relative,'OPEN: native tray renderer' if relative.startswith('Themes/') else 'OPEN: core window or helper/factory integration')
    if relative.endswith('TransparentWindow.xaml.cs'):counterpart='Unused upstream window; no runtime behavior to reproduce (see PARITY unused section)'
    for name in classes:rows.append(f'| [{relative}]({path.as_posix()}) | `{name}` | {counterpart} |')
(root/'crates/lively-core/CLASS_MAP.md').write_text('\n'.join(rows)+'\n',encoding='utf-8')

groups={}
for line in (root/'docs/PARITY.md').read_text(encoding='utf-8').splitlines():
    parts=re.split(r'(?<!\\)\|',line)
    if len(parts)>6 and re.fullmatch(r'[A-Z]+\d*-\d+',parts[1].strip()) and 'lively-core' in parts[4]:
        groups.setdefault(parts[1].strip().split('-')[0],[]).append(parts[1].strip())
coverage=['# Core checkpoint parity evidence','',
 'The orchestrator owns authoritative statuses in docs/PARITY.md. This file does not mark rows verified.','',
 'Specific completed evidence: FIRST-04 profile defaults; RPC-10 real-pipe preservation of fields absent from protobuf; WDOG-04 acknowledged helper/parked non-job child after actual parent crash.','',
 'Additional partial-row evidence: START-01/02/17, RPC-07/11/12/13/15/18/19, UPD-03/05/06, DISP-16/17, HW-01/02, AV-01, NP-01. Tests contain row comments. Partial evidence does not close those rows.','',
 'All core-assigned IDs below remain open for complete parity review; implementation and native-integration gaps are detailed in PROGRESS.md and CLASS_MAP.md.','']
for prefix,ids in groups.items():coverage.append(f'**{prefix}:** '+', '.join(ids)+'\n')
(root/'crates/lively-core/COVERAGE.md').write_text('\n'.join(coverage)+'\n',encoding='utf-8')
