//! Preserve disconnected layouts and unknown upstream JSON while replacing live entries.
use lively_models::{DisplayMonitor, WallpaperLayoutModel};
pub fn merge(
    desired: &[WallpaperLayoutModel],
    mut running: Vec<WallpaperLayoutModel>,
    displays: &[DisplayMonitor],
) -> Vec<WallpaperLayoutModel> {
    for next in &mut running {
        if let Some(previous) = desired.iter().find(|previous| {
            previous.display.as_ref().and_then(|d| d.device_id.as_ref())
                == next.display.as_ref().and_then(|d| d.device_id.as_ref())
        }) {
            next.extra = previous.extra.clone();
            if let (Some(next), Some(previous)) = (next.display.as_mut(), previous.display.as_ref())
            {
                next.extra = previous.extra.clone();
                next.h_monitor.extra = previous.h_monitor.extra.clone();
            }
        }
    }
    running.extend(
        desired
            .iter()
            .filter(|row| {
                row.display.as_ref().is_some_and(|display| {
                    !displays
                        .iter()
                        .any(|current| current.device_id == display.device_id)
                })
            })
            .cloned(),
    );
    running
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    // DISP-16/17, START-17: upstream layout schema, disconnected entries and unknown JSON survive.
    fn disconnected_layout_and_future_fields_survive_live_save() {
        let upstream=br#"[{"LivelyScreen":{"DeviceId":"left","Bounds":"0, 0, 1920, 1080","FutureDisplay":true},"LivelyInfoPath":"C:\\Library\\left","FutureLayout":{"enabled":true}},{"LivelyScreen":{"DeviceId":"unplugged"},"LivelyInfoPath":"C:\\Library\\right"}]"#;
        let desired: Vec<WallpaperLayoutModel> = lively_models::from_slice(upstream).unwrap();
        let display = DisplayMonitor {
            device_id: Some("left".into()),
            ..Default::default()
        };
        let running = vec![WallpaperLayoutModel {
            display: Some(display.clone()),
            lively_info_path: Some("new".into()),
            ..Default::default()
        }];
        let merged = merge(&desired, running, &[display]);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[1], desired[1]);
        assert_eq!(merged[0].extra["FutureLayout"]["enabled"], true);
        assert_eq!(
            merged[0].display.as_ref().unwrap().extra["FutureDisplay"],
            true
        );
    }
}
