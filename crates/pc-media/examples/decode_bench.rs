//! Measures raw decoding: `decode_bench <file>...` (use a release build).

use pc_media::reader::VideoReader;
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    println!("file | path | open ms | decode fps | decode+copy fps | seek ms p50 / max");
    for f in std::env::args().skip(1) {
        let path = std::path::Path::new(&f);
        for hw in [false, true] {
            let t = Instant::now();
            let mut v = match VideoReader::open(path, hw) {
                Ok(v) => v,
                Err(e) => {
                    println!("{f} | hw={hw} | {e:#}");
                    continue;
                }
            };
            let first = v.next_sample()?.map(|s| v.copy(&s)).transpose()?;
            let open = t.elapsed().as_secs_f64() * 1e3;
            let mut rate = [0.0; 2];
            for (i, r) in rate.iter_mut().enumerate() {
                v.seek(0)?;
                let t = Instant::now();
                let mut n = 0;
                while let Some(s) = v.next_sample()? {
                    if i == 1 {
                        std::hint::black_box(v.copy(&s)?);
                    }
                    n += 1;
                    if n == 150 {
                        break;
                    }
                }
                *r = n as f64 / t.elapsed().as_secs_f64();
            }
            let mut ms: Vec<f64> = Vec::new();
            for k in 0..10i64 {
                let target = v.duration / 10 * ((k * 7) % 10);
                let t = Instant::now();
                v.seek(target)?;
                while let Some(s) = v.next_sample()? {
                    if s.time + s.duration > target {
                        v.copy(&s)?;
                        break;
                    }
                }
                ms.push(t.elapsed().as_secs_f64() * 1e3);
            }
            ms.sort_by(f64::total_cmp);
            println!(
                "{} | {} {} {}x{}{} | {open:.0} | {:.0} | {:.0} | {:.0} / {:.0}",
                path.file_name().unwrap_or_default().to_string_lossy(),
                if v.is_hardware() { "gpu" } else { "cpu" },
                v.codec,
                v.format().width,
                v.format().height,
                if v.format().ten_bit { " 10 bit" } else { "" },
                rate[0],
                rate[1],
                ms[5],
                ms[9]
            );
            drop(first);
        }
    }
    Ok(())
}
