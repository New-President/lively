use lively_sysinfo::hardware::{D3dkmtProbe, Query, process_cpu_seconds};
use std::time::{Duration, Instant};
fn main() -> Result<(), String> {
    let mut native = D3dkmtProbe::new()?;
    let mut pdh = Query::new(None)?;
    let mut previous = native.ticks()?;
    let mut time = Instant::now();
    let mut native_cpu = 0.;
    let mut pdh_cpu = 0.;
    let mut rows = vec![];
    for _ in 0..60 {
        std::thread::sleep(Duration::from_secs(1));
        let cpu = process_cpu_seconds()?;
        let ticks = native.ticks()?;
        native_cpu += process_cpu_seconds()? - cpu;
        let elapsed = time.elapsed().as_secs_f64();
        time = Instant::now();
        let cpu = process_cpu_seconds()?;
        let (gpu, _, _) = pdh.collect()?;
        pdh_cpu += process_cpu_seconds()? - cpu;
        let value = (ticks - previous) as f64 / 1e7 / elapsed * 100.;
        previous = ticks;
        rows.push(serde_json::json!({"pdh":gpu,"d3dkmt_100ns":value,"d3dkmt_microseconds":value*10.,"difference":(gpu-value).abs()}));
    }
    println!(
        "{}",
        serde_json::json!({"samples":60,"native_cpu_ms_per_sample":native_cpu*1000./60.,"pdh_cpu_ms_per_sample":pdh_cpu*1000./60.,"rows":rows})
    );
    Ok(())
}
