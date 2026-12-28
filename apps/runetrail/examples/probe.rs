//! cargo run --release -p runetrail --example probe -- files...
use runetrail::{find::*, format::Level, log::Log, stamp};
fn main() {
    for p in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        let mut l = match Log::open(p.as_ref()) { Ok(l) => l, Err(e) => { println!("{p}: {e}"); continue } };
        while l.index_more().unwrap() {}
        let took = t.elapsed();
        let n = |v| (0..l.len()).filter(|&i| l.level(i) == v).count();
        println!("\n{} [{}] {:.1} MB, {} entries in {:.2}s ({:.0} MB/s)  errors {} warnings {} none {}", l.name, l.format.name(), l.size as f64 / 1e6, l.len(), took.as_secs_f64(), l.size as f64 / 1e6 / took.as_secs_f64(), n(Level::Error) + n(Level::Fatal), n(Level::Warn), n(Level::None));
        println!("  no time: {}  shared time: {}  stated zone: {}", (0..l.len()).filter(|&i| l.utc(i).is_none()).count(), (0..l.len()).filter(|&i| !l.own_time(i)).count(), !l.unstated());
        for (text, regex) in [("error", false), (r"0x8[0-9a-f]{7}", true), ("zzqqy", false)] { let q = Query { text: text.into(), regex, ..Default::default() }; let t = std::time::Instant::now(); let r = search(&l, &q, q.pattern().unwrap().as_ref(), 0, |_| true); println!("  search {text:?}: {} in {:.2}s", r.len(), t.elapsed().as_secs_f64()); }
        let mut show: Vec<usize> = vec![0, l.len() / 2];
        show.extend((0..l.len()).filter(|&i| l.level(i) >= Level::Error).step_by((n(Level::Error) / 3).max(1)).take(3));
        for i in show { if i < l.len() { let parts = l.format.parts(&l.read(i, 4000), &l.header); let u = l.utc(i).unwrap_or(0); let (y, m, d) = stamp::civil(u.div_euclid(86_400_000)); println!("  {y}-{m:02}-{d:02} {:02}h  {:<8} {:<20} {}", u.rem_euclid(86_400_000) / 3_600_000, l.level(i).label(), parts.component.chars().take(20).collect::<String>(), parts.message.replace('\n', " / ").chars().take(130).collect::<String>()); } }
    }
}
