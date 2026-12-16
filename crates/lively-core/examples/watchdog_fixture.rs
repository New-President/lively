//! Inert crash fixture. Never attaches to or refreshes the desktop.
use std::io::{Read, Write};
fn main() -> anyhow::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("child") {
        loop {
            std::thread::park();
        }
    }
    let mut child = std::process::Command::new(std::env::current_exe()?)
        .arg("child")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .spawn()?;
    lively_ipc::runtime()?.block_on(async move {
        let (mut watchdog, worker) = lively_core::watchdog::Watchdog::pair(true, |_| {})?;
        let parent = async move {
            let helper = watchdog.add_confirmed(child.id()).await?;
            println!("{} {}", child.id(), helper);
            std::io::stdout().flush()?;
            let mut byte = [0];
            let _ = std::io::stdin().read_exact(&mut byte);
            let _ = child.kill();
            let _ = child.wait();
            drop(watchdog);
            Ok::<_, anyhow::Error>(())
        };
        tokio::try_join!(worker.run(), parent)?;
        Ok::<_, anyhow::Error>(())
    })?;
    Ok(())
}
