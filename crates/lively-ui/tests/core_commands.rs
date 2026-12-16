use lively_ui::core_commands::{CoreCommand, read_commands};
use std::io::Cursor;

#[test]
fn runner_protocol_is_case_insensitive_and_preserves_command_order() {
    let mut actual = Vec::new();
    read_commands(
        Cursor::new(
            b"WM SHOW\r\nLM SHOWBUSY\nLm hidebusy\nLM SHOWCUSTOMISEPANEL\nLM SHOWAPPUPDATEPAGE",
        ),
        |command| {
            actual.push(command);
            true
        },
    )
    .unwrap();
    assert_eq!(
        actual,
        [
            CoreCommand::Show,
            CoreCommand::Busy(true),
            CoreCommand::Busy(false),
            CoreCommand::ControlPanel,
            CoreCommand::Updates
        ]
    );
}

#[test]
fn invalid_records_do_not_break_the_next_valid_record() {
    let mut input = b"\nWM\nLM UNKNOWN\nWM SHOW extra\n\xff\n".to_vec();
    input.extend(vec![b'x'; 8192]);
    input.extend(b"\nWM SHOW\n");
    let mut actual = Vec::new();
    read_commands(Cursor::new(input), |command| {
        actual.push(command);
        true
    })
    .unwrap();
    assert_eq!(actual, [CoreCommand::Show]);
}

#[test]
fn listener_stops_after_event_loop_closes() {
    let mut calls = 0;
    read_commands(Cursor::new(b"WM SHOW\nWM SHOW\n"), |_| {
        calls += 1;
        false
    })
    .unwrap();
    assert_eq!(calls, 1);
}

#[test]
fn empty_closed_input_dispatches_nothing() {
    read_commands(Cursor::new(b""), |_| panic!("EOF is not a UI action")).unwrap();
}

#[test]
fn saved_rect_accepts_signed_physical_origins_and_positive_sizes() {
    assert_eq!(
        CoreCommand::parse("wM rEcT -1920 -20 1200 800\r\n"),
        Some(CoreCommand::Rect {
            x: -1920,
            y: -20,
            width: 1200,
            height: 800
        })
    );
    for invalid in [
        "WM RECT 0 0 0 800",
        "WM RECT 0 0 800 -1",
        "WM RECT 0 0 800",
        "WM RECT 0 0 800 600 extra",
        "WM RECT 2147483648 0 800 600",
        "WM RECT 0 0 4294967296 600",
        "WM RECT NaN 0 800 600",
    ] {
        assert_eq!(CoreCommand::parse(invalid), None, "{invalid}");
    }
}
