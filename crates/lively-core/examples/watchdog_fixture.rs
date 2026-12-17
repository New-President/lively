//! Inert crash fixture. Never attaches to or refreshes the desktop.
use std::io::{BufRead, Read, Write};
fn main() -> anyhow::Result<()> {
    if let Some(record_path) = std::env::var_os("LIVELY_WATCHDOG_RECORD") {
        let append = |line: &str| -> anyhow::Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&record_path)?;
            writeln!(file, "{line}")?;
            file.flush()?;
            Ok(())
        };
        let args: Vec<String> = std::env::args().skip(1).collect();
        append(&format!("START {}", args.join(" ")))?;
        let mut out = std::io::stdout().lock();
        writeln!(out, "READY")?;
        out.flush()?;
        for line in std::io::stdin().lock().lines() {
            let line = line?;
            append(&line)?;
            writeln!(out, "OK {line}")?;
            out.flush()?;
        }
        return Ok(());
    }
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
