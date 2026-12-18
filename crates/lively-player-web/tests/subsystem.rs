#![cfg(windows)]

#[test]
fn release_player_does_not_request_a_console() {
    let image = std::fs::read(env!("CARGO_BIN_EXE_lively-player-web")).unwrap();
    let pe = u32::from_le_bytes(image[60..64].try_into().unwrap()) as usize;
    assert_eq!(&image[pe..pe + 4], b"PE\0\0");
    let subsystem = pe + 24 + 68;
    let subsystem = u16::from_le_bytes(image[subsystem..subsystem + 2].try_into().unwrap());
    assert_eq!(subsystem, if cfg!(debug_assertions) { 3 } else { 2 });
}
