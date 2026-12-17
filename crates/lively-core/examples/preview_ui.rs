//! Dialog transport observer. Tests supply decisions through the public RPC themselves.
use std::io::{BufRead, Write};
fn main() -> anyhow::Result<()> {
    let path = std::env::var_os("LIVELY_PREVIEW_RECORD")
        .ok_or_else(|| anyhow::anyhow!("record missing"))?;
    // One line per start, with the arguments this launch was given.
    let args: Vec<_> = std::env::args().skip(1).collect();
    writeln!(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?,
        "STARTED {}",
        args.join(" ")
    )?;
    for line in std::io::stdin().lock().lines() {
        let mut output = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        let line = line?;
        writeln!(output, "{line}")?;
        output.flush()?;
        // Stands in for a UI that dies with its dialog open.
        if std::env::var_os("LIVELY_PREVIEW_UI_EXITS").is_some()
            && line.starts_with("WM LIBRARY_PREVIEW ")
        {
            break;
        }
    }
    Ok(())
}
