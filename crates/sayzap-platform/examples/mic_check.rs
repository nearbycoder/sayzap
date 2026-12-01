//! Captures a few seconds from the default microphone and prints the level, 10× a second.
//! `cargo run -p sayzap-platform --example mic_check -- [seconds]`

fn main() {
    let secs: f32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(3.0);
    let peak = std::sync::Arc::new(std::sync::Mutex::new((0.0f32, 0usize)));
    let p = peak.clone();
    let cap = sayzap_platform::audio::Capture::start(None, move |samples, level| {
        let mut g = p.lock().unwrap();
        g.0 = g.0.max(level);
        g.1 += samples.len();
    })
    .expect("microphone");
    println!("capturing from {:?} at {} Hz", cap.device_name, cap.input_rate);
    let start = std::time::Instant::now();
    while start.elapsed().as_secs_f32() < secs {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let mut g = peak.lock().unwrap();
        let bar = "#".repeat((g.0 * 40.0) as usize);
        println!("{:>5.1}s level {:.2} {bar} ({} samples @16k)", start.elapsed().as_secs_f32(), g.0, g.1);
        g.0 = 0.0;
    }
}
