//! Closing against the real shared web player, which acknowledges each teardown.
#![cfg(windows)]
mod support;

use std::path::PathBuf;
use support::{
    Pinned,
    harness::{Core, Data},
};

const WEB: i32 = 1;

#[test]
#[ignore = "requires LIVELY_WEB_PLAYER with close acknowledgements and the WebView2 runtime"]
// RPC-13: a close succeeds only on the player's acknowledgement, keeps the other instance, and
// the host leaves with the last one.
fn web_close_is_acknowledged_per_instance() {
    let player = PathBuf::from(
        std::env::var_os("LIVELY_WEB_PLAYER").expect("set LIVELY_WEB_PLAYER to the web player"),
    );
    let name = player.file_name().unwrap().to_string_lossy().into_owned();
    let data = Data::new(2, |_| {});
    let folders: Vec<_> = ["first", "second"]
        .iter()
        .map(|wallpaper| {
            let (folder, file) = data.wallpaper(wallpaper, WEB, "index.html");
            std::fs::write(file, "<html><body>fixture</body></html>").unwrap();
            folder
        })
        .collect();
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "WebClose", &[("LIVELY_WEB_PLAYER", &player)]).await;
        core.set(&folders[0], 1).await.unwrap();
        core.set(&folders[1], 2).await.unwrap();
        core.wait_running(2).await;
        // The host, and its WebView2 runtime under other names.
        let host = core.wait_players(&name, 1).await;

        core.close(1).await.unwrap();
        assert_eq!(core.running().await, ["virtual-2"]);
        assert!(!host[0].exited(0), "closing one instance ended the host");
        core.close(1).await.unwrap();

        // Replacing a wallpaper closes the old instance inside the same host.
        core.set(&folders[0], 2).await.unwrap();
        core.wait_running(1).await;
        assert!(!host[0].exited(0));

        core.close(2).await.unwrap();
        core.wait_running(0).await;
        assert!(host[0].exited(10000), "the empty host stayed");
        host.into_iter().for_each(Pinned::release);
        core.shut_down().await;
    });
}
