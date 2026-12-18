use lively_player_web::browser_arguments;

#[test]
fn default_flags_retain_only_the_existing_wallpaper_requirements() {
    assert_eq!(
        browser_arguments("").trim_end(),
        "--autoplay-policy=no-user-gesture-required --process-per-site --disable-features=HardwareMediaKeyHandling"
    );
    assert_eq!(
        browser_arguments("--process-per-site")
            .matches("--process-per-site")
            .count(),
        1
    );
}

#[test]
fn supplied_background_flags_preserve_rendering_and_audio_defaults() {
    let flags = browser_arguments(
        "--disable-background-networking --disable-component-update --disable-sync \
         --disable-default-apps --disable-extensions --no-first-run \
         --disable-domain-reliability --metrics-recording-only",
    );
    for flag in [
        "--disable-background-networking",
        "--disable-component-update",
        "--disable-sync",
        "--disable-default-apps",
        "--disable-extensions",
        "--no-first-run",
        "--disable-domain-reliability",
        "--metrics-recording-only",
        "--autoplay-policy=no-user-gesture-required",
    ] {
        assert!(
            flags.split_whitespace().any(|token| token == flag),
            "{flags}"
        );
    }
    for flag in [
        "--disable-gpu",
        "--disable-software-rasterizer",
        "--mute-audio",
        "--single-process",
        "--renderer-process-limit",
        "--disable-site-isolation-trials",
    ] {
        assert!(!flags.contains(flag), "{flags}");
    }
}

#[test]
fn extra_arguments_keep_quotes_and_merge_all_disabled_features() {
    let flags = browser_arguments(
        r#"--disable-features=One,,Two --log-file="D:\wallpaper logs\two  spaces.log" --disable-features="Three,HardwareMediaKeyHandling" --enable-features=Four --remote-debugging-port=9222 --renderer-process-limit=2"#,
    );
    assert_eq!(flags.matches("--disable-features=").count(), 1);
    assert!(flags.contains("--disable-features=HardwareMediaKeyHandling,One,Two,Three"));
    for extra in [
        r#"--log-file="D:\wallpaper logs\two  spaces.log""#,
        "--enable-features=Four",
        "--remote-debugging-port=9222",
        "--renderer-process-limit=2",
    ] {
        assert!(flags.contains(extra), "{flags}");
    }
}

#[test]
fn escaped_quotes_do_not_consume_the_following_feature_switch() {
    let flags = browser_arguments(
        r#"--test="a\" b" --disable-features=One --test2="c\\" --disable-features=Two"#,
    );
    assert!(flags.contains(r#"--test="a\" b""#));
    assert!(flags.contains(r#"--test2="c\\""#));
    assert!(flags.contains("--disable-features=HardwareMediaKeyHandling,One,Two"));
}
