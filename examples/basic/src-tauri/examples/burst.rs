// Stress test and benchmark for the one-window-per-app pattern.
//
// Each burst closes the windows of the burst before and, without waiting, opens
// the next set. That is what switching a workspace does, and it is the pattern
// that hangs in Tauri issue #16609. The pages come from ten different sites, as
// apps in a bank would.
//
//   pnpm apps                       (serves the pages)
//   cargo run --release -p example-basic --example burst -- <windows> <bursts> <hold seconds>
//
// Prints one line per burst, then "BURST OK", and keeps the last set open for
// <hold seconds> so that memory can be measured. Exits with code 2 on a hang.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::{WebviewUrl, WebviewWindowBuilder};

fn main() {
    let mut args = std::env::args().skip(1).map(|arg| arg.parse::<usize>().expect("a number"));
    let windows = args.next().unwrap_or(20);
    let bursts = args.next().unwrap_or(50);
    let hold = args.next().unwrap_or(0);

    tauri::Builder::default()
        .setup(move |app| {
            let handle = app.handle().clone();
            let done = Arc::new(AtomicUsize::new(0));

            let progress = done.clone();
            std::thread::spawn(move || {
                let mut open: Vec<tauri::WebviewWindow> = Vec::new();
                let mut times = Vec::new();
                for burst in 1..=bursts {
                    let started = Instant::now();
                    for window in open.drain(..) {
                        let _ = window.close(); // queued, not awaited
                    }
                    for i in 0..windows {
                        let url = format!("http://app{}.localhost:4801/?role=bench", i % 10);
                        let window = WebviewWindowBuilder::new(
                            &handle,
                            format!("b{burst}-{i}"),
                            WebviewUrl::External(url.parse().unwrap()),
                        )
                        .inner_size(480.0, 320.0)
                        .focused(false) // do not take the keyboard from whoever is working
                        .build()
                        .expect("window");
                        open.push(window);
                    }
                    let ms = started.elapsed().as_millis();
                    println!("burst {burst}/{bursts}: {windows} windows in {ms} ms");
                    times.push(ms);
                    progress.store(burst, Ordering::Relaxed);
                }
                times.sort();
                println!("BURST OK, median {} ms per burst", times[times.len() / 2]);
                std::thread::sleep(Duration::from_secs(hold as u64));
                handle.exit(0);
            });

            // A deadlock blocks the main thread, so the thread above stops making progress.
            std::thread::spawn(move || {
                let mut seen = 0;
                loop {
                    std::thread::sleep(Duration::from_secs(60));
                    let now = done.load(Ordering::Relaxed);
                    if now == bursts {
                        return;
                    }
                    if now == seen {
                        println!("HANG: no progress for 60 seconds after burst {now}");
                        std::process::exit(2);
                    }
                    seen = now;
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to start");
}
