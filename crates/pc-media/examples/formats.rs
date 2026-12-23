//! Opens files and says what PlayCraft makes of them:
//! `cargo run -p pc-media --example formats -- <file>...`

use pc_media::engine::{Engine, Status};
use pc_media::tags;
use std::path::Path;
use std::time::Duration;

fn main() {
    tags::init_thread();
    for a in std::env::args().skip(1) {
        let p = Path::new(&a);
        let e = Engine::open(p, true, || {});
        e.set_volume(0.0);
        while matches!(e.status(), Status::Loading) {
            std::thread::sleep(Duration::from_millis(5));
        }
        e.play();
        std::thread::sleep(Duration::from_millis(700));
        println!("{a}\n  {:?}\n  at {:.2} s", e.status(), e.position());
        println!(
            "  {:?}, cover {:?}",
            tags::read(p).map_err(|e| e.to_string()),
            tags::cover(p, 256)
                .map(|c| (c.width, c.height))
                .map_err(|e| e.to_string())
        );
        e.close(Duration::from_secs(5));
    }
}
