//! Bounded, read-only initializer/lifecycle probe. This does not measure an app
//! or wallpaper and does not create an audio/now-playing subscription.
use lively_sysinfo::{HardwareSampler, NetworkSelection, hardware::process_cpu_seconds};
use std::time::{Duration, Instant};

fn main() -> Result<(), String> {
    for (label, selection) in [
        ("UpstreamFirst", NetworkSelection::UpstreamFirst),
        ("DefaultRoute", NetworkSelection::DefaultRoute),
    ] {
        let before_cpu = process_cpu_seconds()?;
        let start = Instant::now();
        let mut sampler = HardwareSampler::new(selection)?;
        let wall_ms = start.elapsed().as_secs_f64() * 1000.;
        let process_cpu_ms = (process_cpu_seconds()? - before_cpu) * 1000.;
        std::thread::sleep(Duration::from_secs(1));
        let sample = sampler.sample()?;
        println!(
            "{}",
            serde_json::json!({
                "selection": label,
                "initialization_wall_ms": wall_ms,
                "initialization_parent_cpu_ms": process_cpu_ms,
                "sample": sample,
            })
        );
    }
    let source = HardwareSampler::source(NetworkSelection::DefaultRoute);
    let sub = source.subscribe();
    for generation in 1..=2 {
        let result = sub
            .receiver
            .recv_timeout(Duration::from_secs(30))
            .map_err(|e| format!("Hardware generation {generation}: {e}"))??;
        assert!(result.name_cpu.is_some());
        assert!(result.name_gpu.is_some());
        assert!(result.current_cpu.is_finite());
        println!("native source generation {generation}: received hardware sample");
        source.pause();
        if generation == 1 {
            source.resume();
        }
    }
    drop(sub);
    println!("native source paused, restarted and joined on last unsubscribe");
    Ok(())
}
