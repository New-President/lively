use lively_common::window::*;
use lively_models::Rectangle;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    hint::black_box,
    time::Instant,
};
thread_local! {static TRACK:Cell<bool>=const{Cell::new(false)};static ALLOCATIONS:Cell<usize>=const{Cell::new(0)};}
struct CountingAllocator;
// SAFETY: Every operation forwards the unchanged pointer/layout contract to System.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        TRACK.with(|t| {
            if t.get() {
                ALLOCATIONS.with(|c| c.set(c.get() + 1))
            }
        });
        // SAFETY: Forwards the caller's valid allocation layout unchanged.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        // SAFETY: p and layout come from the matching allocation, forwarded unchanged.
        unsafe { System.dealloc(p, layout) }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        TRACK.with(|t| {
            if t.get() {
                ALLOCATIONS.with(|c| c.set(c.get() + 1))
            }
        });
        // SAFETY: Forwards the allocator contract and unchanged live pointer to System.
        unsafe { System.realloc(p, layout, size) }
    }
}
#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;
fn brute(windows: &[WindowSnapshot], screen: Rectangle, tile: i32, threshold: f64) -> bool {
    if windows.is_empty() || screen.width <= 0 || screen.height <= 0 || tile <= 0 {
        return false;
    }
    if windows
        .iter()
        .any(|w| w.maximized || is_window_covering_target(w.bounds, screen, 0.95))
    {
        return true;
    }
    let (cols, rows) = (
        (screen.width + tile - 1) / tile,
        (screen.height + tile - 1) / tile,
    );
    let mut covered = 0;
    for y in 0..rows {
        for x in 0..cols {
            let left = screen.x + x * tile;
            let top = screen.y + y * tile;
            let right = (left + tile).min(screen.right() as i32);
            let bottom = (top + tile).min(screen.bottom() as i32);
            if windows.iter().any(|w| {
                w.bounds.width > 0
                    && w.bounds.height > 0
                    && i64::from(w.bounds.x) < i64::from(right)
                    && w.bounds.right() > i64::from(left)
                    && i64::from(w.bounds.y) < i64::from(bottom)
                    && w.bounds.bottom() > i64::from(top)
            }) {
                covered += 1;
            }
        }
    }
    covered > 0 && (cols * rows - covered) as f64 / f64::from(cols * rows) <= threshold
}
/// Direct C# algorithm, intentionally allocating/clearing a tile matrix each call.
fn direct(windows: &[WindowSnapshot], screen: Rectangle, tile: i32, threshold: f64) -> bool {
    if windows.is_empty() {
        return false;
    }
    if windows.iter().any(|w| w.maximized) {
        return true;
    }
    let cols = ((screen.width as f64) / (tile as f64)).ceil() as i32;
    let rows = ((screen.height as f64) / (tile as f64)).ceil() as i32;
    let total = rows * cols;
    let mut covered = vec![false; total as usize];
    let mut count = 0;
    for window in windows {
        let r = window.bounds;
        if r.width <= 0 || r.height <= 0 {
            continue;
        }
        if is_window_covering_target(r, screen, 0.95) {
            return true;
        }
        let xs = 0.max((r.x - screen.x) / tile);
        let xe = (cols - 1).min((r.right() as i32 - screen.x - 1) / tile);
        let ys = 0.max((r.y - screen.y) / tile);
        let ye = (rows - 1).min((r.bottom() as i32 - screen.y - 1) / tile);
        for y in ys..=ye {
            for x in xs..=xe {
                let mark = &mut covered[(y * cols + x) as usize];
                if !*mark {
                    *mark = true;
                    count += 1;
                    if (total - count) as f64 / total as f64 <= threshold {
                        return true;
                    }
                }
            }
        }
    }
    false
}
#[test]
// PARITY: PAUSE-18 PAUSE-19 (model/utility portion; consumers have separate integration tests).
fn grid_matches_brute_force_randomized_and_boundary_cases() {
    let screen = Rectangle::new(-1920, -30, 1919, 1079);
    let mut grid = CoverageGrid::default();
    let mut seed = 717u64;
    for _ in 0..5000 {
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 33) as i32
        };
        let count = (next() % 8) as usize;
        let windows: Vec<_> = (0..count)
            .map(|_| WindowSnapshot {
                bounds: Rectangle::new(
                    -2500 + next() % 3000,
                    -500 + next() % 2000,
                    next() % 2200,
                    next() % 1400,
                ),
                maximized: false,
            })
            .collect();
        let tile = 7 + next() % 154;
        let threshold = [0., 0.05, 0.1, 0.5][next() as usize % 4];
        assert_eq!(
            grid.is_display_covered_by_window_grid(&windows, screen, tile, threshold),
            brute(&windows, screen, tile, threshold),
            "screen {screen:?}, tile {tile}, windows {windows:?}"
        );
    }
    assert!(!grid.is_display_covered_by_window_grid(&[], screen, 50, 0.05));
    assert!(!grid.is_display_covered_by_window_grid(
        &[WindowSnapshot {
            bounds: screen,
            maximized: false
        }],
        screen,
        0,
        0.05
    ));
    let outside = WindowSnapshot {
        bounds: Rectangle::new(-1921, -30, 1, 1079),
        maximized: false,
    };
    assert!(!grid.is_display_covered_by_window_grid(&[outside], screen, 50, 0.95));
}
#[test]
// PARITY: PAUSE-18 (model/utility portion; consumers have separate integration tests).
fn grid_reuses_allocation_and_compares_with_direct_port() {
    let screen = Rectangle::new(0, 0, 3840, 2160);
    let windows = [
        WindowSnapshot {
            bounds: Rectangle::new(0, 0, 1920, 2160),
            maximized: false,
        },
        WindowSnapshot {
            bounds: Rectangle::new(1920, 0, 1920, 2160),
            maximized: false,
        },
    ];
    let mut grid = CoverageGrid::default();
    assert!(grid.is_display_covered_by_window_grid(&windows, screen, 50, 0.05));
    let capacity = grid.capacity();
    ALLOCATIONS.with(|c| c.set(0));
    TRACK.with(|t| t.set(true));
    for _ in 0..1000 {
        black_box(grid.is_display_covered_by_window_grid(
            black_box(&windows),
            black_box(screen),
            50,
            0.05,
        ));
    }
    TRACK.with(|t| t.set(false));
    let allocations = ALLOCATIONS.with(Cell::get);
    assert_eq!(allocations, 0);
    assert_eq!(grid.capacity(), capacity);
    assert_eq!(
        direct(&windows, screen, 50, 0.05),
        grid.is_display_covered_by_window_grid(&windows, screen, 50, 0.05)
    );
    let runs = 2000;
    let start = Instant::now();
    for _ in 0..runs {
        black_box(direct(black_box(&windows), black_box(screen), 50, 0.05));
    }
    let direct_time = start.elapsed();
    let start = Instant::now();
    for _ in 0..runs {
        black_box(grid.is_display_covered_by_window_grid(
            black_box(&windows),
            black_box(screen),
            50,
            0.05,
        ));
    }
    let reused_time = start.elapsed();
    eprintln!(
        "coverage timing ({runs} calls, profile={}): direct={direct_time:?}, reusable={reused_time:?}; reusable allocations over 1000 calls={allocations}",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
    );
}
