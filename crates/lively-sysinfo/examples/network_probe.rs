use lively_sysinfo::{
    HardwareSampler, NetworkSelection,
    hardware::{NetworkProbe, process_cpu_seconds},
};
fn main() -> Result<(), String> {
    let h = HardwareSampler::new(NetworkSelection::UpstreamFirst)?;
    drop(h);
    let mut net = NetworkProbe::new("Killer E3000 2.5 Gigabit Ethernet Controller")?;
    let before = net.octets()?;
    let start = std::time::Instant::now();
    let cpu = process_cpu_seconds()?;
    for _ in 0..1000 {
        std::hint::black_box(net.octets()?);
    }
    println!(
        "{}",
        serde_json::json!({"calls":1000,"wall_ms_per_call":start.elapsed().as_secs_f64(),"cpu_ms_per_call":process_cpu_seconds()?-cpu,"before":before,"after":net.octets()?})
    );
    Ok(())
}
