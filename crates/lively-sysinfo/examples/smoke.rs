use lively_sysinfo::{HardwareSampler, NetworkSelection, audio, now_playing};
use std::time::Duration;
fn main() -> Result<(), String> {
    let audio = audio::source(None);
    let a = audio.subscribe();
    let media = now_playing::source();
    let m = media.subscribe();
    println!(
        "audio initial: {:?}",
        a.receiver.recv_timeout(Duration::from_secs(10))
    );
    println!(
        "media initial: {:?}",
        m.receiver.recv_timeout(Duration::from_secs(10))
    );
    audio.pause();
    media.pause();
    audio.resume();
    media.resume();
    std::thread::sleep(Duration::from_millis(200));
    drop(a);
    drop(m);
    let mut h = HardwareSampler::with_gpu_name(
        NetworkSelection::DefaultRoute,
        lively_sysinfo::hardware::GpuNameSelection::MostActivePhysical,
    )?;
    std::thread::sleep(Duration::from_secs(1));
    println!("selected hardware: {:?}", h.sample()?);
    println!("all source workers joined");
    Ok(())
}
