//! Lazy acknowledged helper actor, polled by the existing IPC runtime.
use crate::child::Windowless;
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::PathBuf, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout},
    sync::{mpsc, oneshot},
    time::Instant,
};
type Receipt = oneshot::Sender<Result<u32, String>>;
pub enum Command {
    Add(u32, Option<Receipt>),
    Remove(u32),
    Clear,
    Stop,
}
pub struct Watchdog {
    sender: mpsc::UnboundedSender<Command>,
}
impl Watchdog {
    pub fn new(sender: mpsc::UnboundedSender<Command>) -> Self {
        Self { sender }
    }
    pub fn pair(
        no_desktop: bool,
        emit: impl Fn(Value) + 'static,
    ) -> anyhow::Result<(Self, Worker)> {
        let (sender, receiver) = mpsc::unbounded_channel();
        Ok((Self::new(sender), Worker::new(no_desktop, receiver, emit)?))
    }
    pub fn add(&mut self, pid: u32) -> anyhow::Result<()> {
        self.send(Command::Add(pid, None))
    }
    pub async fn add_confirmed(&mut self, pid: u32) -> anyhow::Result<u32> {
        let (sender, receipt) = oneshot::channel();
        self.send(Command::Add(pid, Some(sender)))?;
        receipt
            .await
            .map_err(|_| anyhow::anyhow!("watchdog actor stopped"))?
            .map_err(anyhow::Error::msg)
    }
    pub fn remove(&mut self, pid: u32) -> anyhow::Result<()> {
        self.send(Command::Remove(pid))
    }
    pub fn clear(&mut self) -> anyhow::Result<()> {
        self.send(Command::Clear)
    }
    fn send(&self, command: Command) -> anyhow::Result<()> {
        self.sender
            .send(command)
            .map_err(|_| anyhow::anyhow!("watchdog actor stopped"))
    }
}
impl Drop for Watchdog {
    fn drop(&mut self) {
        let _ = self.sender.send(Command::Stop);
    }
}
struct Connection {
    child: Child,
    input: ChildStdin,
    output: Lines<BufReader<ChildStdout>>,
}
impl Connection {
    async fn request(&mut self, line: &str) -> anyhow::Result<()> {
        tokio::time::timeout(Duration::from_secs(5), async {
            self.input.write_all(format!("{line}\n").as_bytes()).await?;
            self.input.flush().await?;
            let response = self
                .output
                .next_line()
                .await?
                .ok_or_else(|| anyhow::anyhow!("watchdog closed stdout"))?;
            anyhow::ensure!(
                response == format!("OK {line}"),
                "watchdog rejected {line}: {response}"
            );
            Ok::<_, anyhow::Error>(())
        })
        .await
        .map_err(|_| anyhow::anyhow!("watchdog receipt timed out"))?
    }
    async fn kill(mut self) {
        let _ = self.child.start_kill();
        let _ = self.child.wait().await;
    }
}
pub struct Worker {
    path: PathBuf,
    no_desktop: bool,
    commands: mpsc::UnboundedReceiver<Command>,
    emit: Box<dyn Fn(Value)>,
}
impl Worker {
    pub fn new(
        no_desktop: bool,
        commands: mpsc::UnboundedReceiver<Command>,
        emit: impl Fn(Value) + 'static,
    ) -> anyhow::Result<Self> {
        let path = std::env::var_os("LIVELY_WATCHDOG")
            .map(PathBuf::from)
            .unwrap_or(std::env::current_exe()?.with_file_name("Lively.Watchdog.exe"));
        Ok(Self {
            path,
            no_desktop,
            commands,
            emit: Box::new(emit),
        })
    }
    fn command(&self) -> tokio::process::Command {
        let mut command = tokio::process::Command::new(&self.path);
        command
            .arg(std::process::id().to_string())
            .env("LIVELY_WATCHDOG_ACK", "1");
        if self.no_desktop {
            command.arg("--no-desktop");
        }
        command.windowless();
        command
    }
    async fn start(&self) -> anyhow::Result<Connection> {
        let mut child = self
            .command()
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .kill_on_drop(false)
            .spawn()?;
        let input = child
            .stdin
            .take()
            .ok_or_else(|| anyhow::anyhow!("watchdog stdin missing"))?;
        let output = BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| anyhow::anyhow!("watchdog stdout missing"))?,
        )
        .lines();
        let mut connection = Connection {
            child,
            input,
            output,
        };
        let ready =
            tokio::time::timeout(Duration::from_secs(5), connection.output.next_line()).await;
        match ready {
            Ok(Ok(Some(line))) if line == "READY" => Ok(connection),
            other => {
                connection.kill().await;
                anyhow::bail!("watchdog readiness failed: {other:?}")
            }
        }
    }
    async fn restore(&self, tracked: &mut BTreeSet<u32>) -> anyhow::Result<Connection> {
        let mut connection = self.start().await?;
        for pid in tracked.clone() {
            match connection.request(&format!("ADD {pid}")).await {
                Ok(()) => (self.emit)(json!({"watchdog_added":pid})),
                Err(error) => {
                    tracked.remove(&pid);
                    (self.emit)(json!({"watchdog_error":error.to_string(),"pid":pid}));
                }
            }
        }
        Ok(connection)
    }
    pub async fn run(mut self) -> anyhow::Result<()> {
        let mut connection: Option<Connection> = None;
        let mut tracked = BTreeSet::new();
        let mut retry = None;
        let mut attempts = 0u32;
        loop {
            tokio::select! {
                command=self.commands.recv()=> {
                    let Some(command)=command else {break;};
                    if matches!(command,Command::Stop) {if let Some(mut connection)=connection.take() {let _=connection.request("CLR").await;drop(connection);}break;}
                    if connection.is_none() && matches!(command,Command::Add(..)) {
                        match self.restore(&mut tracked).await {Ok(next)=>{connection=Some(next);retry=None;attempts=0;},Err(error)=>{
                            (self.emit)(json!({"watchdog_error":error.to_string()}));
                            if let Command::Add(_,Some(reply))=command {let _=reply.send(Err(error.to_string()));}continue;
                        }}
                    }
                    let (line,receipt)=match command {Command::Add(pid,receipt)=>(format!("ADD {pid}"),receipt),Command::Remove(pid)=>(format!("RMV {pid}"),None),Command::Clear=>("CLR".into(),None),Command::Stop=>unreachable!()};
                    let Some(active)=connection.as_mut() else {if line=="CLR" {tracked.clear();}continue;};
                    match active.request(&line).await {
                        Ok(())=>{
                            if let Some(pid)=line.strip_prefix("ADD ") {let pid=pid.parse::<u32>()?;tracked.insert(pid);(self.emit)(json!({"watchdog_added":pid}));}
                            else if let Some(pid)=line.strip_prefix("RMV ") {tracked.remove(&pid.parse::<u32>()?);} else {tracked.clear();}
                            if let Some(receipt)=receipt {let _=receipt.send(Ok(active.child.id().unwrap_or_default()));}
                        }
                        Err(error)=>{
                            if let Some(receipt)=receipt {let _=receipt.send(Err(error.to_string()));}
                            (self.emit)(json!({"watchdog_error":error.to_string()}));
                            if let Some(active)=connection.take() {active.kill().await;}
                            if !tracked.is_empty() {retry=Some(Instant::now()+Duration::from_secs(1));attempts=0;}
                        }
                    }
                }
                line=async {match connection.as_mut() {Some(active)=>active.output.next_line().await,None=>std::future::pending().await}}=> {
                    (self.emit)(json!({"watchdog_error":format!("unexpected watchdog output/exit: {line:?}")}));
                    if let Some(active)=connection.take() {active.kill().await;}
                    if !tracked.is_empty() {retry=Some(Instant::now()+Duration::from_secs(1));attempts=0;}
                }
                ()=async {match retry {Some(deadline)=>tokio::time::sleep_until(deadline).await,None=>std::future::pending().await}}=> {
                    retry=None;attempts+=1;
                    match self.restore(&mut tracked).await {Ok(active)=>{connection=Some(active);attempts=0;},Err(error)=>{(self.emit)(json!({"watchdog_error":error.to_string()}));if attempts<3 {retry=Some(Instant::now()+Duration::from_secs(1<<attempts));}}}
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // The watchdog starts without a console window, with its acknowledgement switch and, in a
    // windowed run, `--no-desktop`.
    fn the_watchdog_starts_without_a_console_window() {
        for no_desktop in [false, true] {
            let (_sender, receiver) = mpsc::unbounded_channel();
            let worker = Worker::new(no_desktop, receiver, |_| {}).unwrap();
            let before = crate::child::tests::applied();
            let command = worker.command();
            assert_eq!(crate::child::tests::applied() - before, 1);
            let std = command.as_std();
            assert_eq!(std.get_args().any(|arg| arg == "--no-desktop"), no_desktop);
            assert!(std.get_envs().any(|(key, _)| key == "LIVELY_WATCHDOG_ACK"));
        }
    }
}
