use juling_engine::Engine;
use std::{hint::black_box, io, time::Instant};

fn main() {
    let dir = std::env::temp_dir().join(format!("juling-replay-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut engine = Engine::new(dir.clone());
    let mut latency = Vec::new();
    let mut final_key = Vec::new();
    let measure = std::env::args().len() > 1;
    for line in io::stdin().lines() {
        let line = line.unwrap();
        engine.clear();
        for key in line.bytes() {
            let vk = match key {
                b';' => 0xBA,
                b',' => 0xBC,
                b'-' => 0xBD,
                b'.' => 0xBE,
                b'/' => 0xBF,
                _ => u16::from(key.to_ascii_uppercase()),
            };
            let start = Instant::now();
            assert!(engine.wants(vk, false, false));
            assert!(engine.press(vk, false, false).is_none());
            if measure {
                black_box(engine.preedit());
                black_box(engine.inline_popup());
                latency.push(start.elapsed());
            }
        }
        println!("{}", engine.view());
        if let Some(&last) = latency.last() {
            final_key.push(last);
        }
    }
    for (name, mut samples) in [("全部按鍵", latency), ("句末按鍵", final_key)] {
        if samples.is_empty() {
            continue;
        }
        samples.sort();
        eprintln!("{name} {} 筆", samples.len());
        for p in [50, 95, 99, 100] {
            eprintln!("p{p} {:?}", samples[(samples.len() * p).div_ceil(100) - 1]);
        }
    }
    std::fs::remove_dir(dir).unwrap();
}
