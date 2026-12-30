//! Draws the app icon: Redan's violet tile, with its three bars turned into faders.
use image::{Rgba, RgbaImage};

fn inside(x: f32, y: f32, b: [f32; 4], r: f32) -> bool {
    let dx = (b[0] + r - x).max(x - (b[2] - r)).max(0.);
    let dy = (b[1] + r - y).max(y - (b[3] - r)).max(0.);
    dx * dx + dy * dy <= r * r
}
fn color(x: f32, y: f32) -> Option<[f32; 3]> {
    if !inside(x, y, [2., 2., 126., 126.], 33.) {
        return None;
    }
    let (s, c) = 13f32.to_radians().sin_cos();
    let (dx, dy) = (x - 64., y - 64.);
    let (u, v) = (64. + dx * c - dy * s, 64. + dx * s + dy * c);
    let bars = [
        [30., 27., 47., 101.],
        [55.5, 45., 72.5, 101.],
        [81., 27., 98., 101.],
    ];
    if bars.iter().any(|b| inside(u, v, *b, 5.)) {
        return Some([255.; 3]);
    }
    let t = ((x * 0.8 + y) / (128. * 1.8)).clamp(0., 1.);
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Some([mix(153., 91.), mix(129., 54.), mix(255., 227.)])
}
fn draw(size: u32) -> RgbaImage {
    const N: u32 = 4;
    RgbaImage::from_fn(size, size, |px, py| {
        let (mut sum, mut hits) = ([0f32; 3], 0f32);
        for i in 0..N * N {
            let at = |p: u32, k: u32| {
                (p as f32 + (k as f32 + 0.5) / N as f32) * 128. / size as f32
            };
            if let Some(c) = color(at(px, i % N), at(py, i / N)) {
                hits += 1.;
                for k in 0..3 {
                    sum[k] += c[k]
                }
            }
        }
        let n = hits.max(1.);
        Rgba([
            (sum[0] / n) as u8,
            (sum[1] / n) as u8,
            (sum[2] / n) as u8,
            (255. * hits / (N * N) as f32) as u8,
        ])
    })
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    draw(32).save(out.join("tray.png")).unwrap();
    let frames: Vec<_> = [16, 24, 32, 48, 64, 256]
        .map(|n| {
            image::codecs::ico::IcoFrame::as_png(
                draw(n).as_raw(),
                n,
                n,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap()
        })
        .into();
    let ico = out.join("icon.ico");
    image::codecs::ico::IcoEncoder::new(std::fs::File::create(&ico).unwrap())
        .encode_images(&frames)
        .unwrap();
    tauri_winres::WindowsResource::new()
        .set_icon(ico.to_str().unwrap())
        .compile()
        .unwrap();
}
