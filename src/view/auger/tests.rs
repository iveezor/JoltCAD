use super::*;

/// Linear pixels, or None when this machine has no usable GPU.
fn linear(scene: &Scene, dir: &Path, options: &str) -> Option<Vec<Vec3>> {
    let words: Vec<_> = options.split_whitespace().chain(["hdr=on"]).collect();
    let settings = Settings::parse(&words).unwrap();
    let device = settings.runner;
    match still(scene, dir, "c", settings) {
        Ok((_, note, file)) => {
            eprintln!("{options}\n  {note}");
            Some(floats(&file.unwrap()))
        }
        Err(e) if device != Runner::Cpu && e.contains("adapter") => {
            eprintln!("skipped: {e}");
            None
        }
        Err(e) => panic!("{options}: {e}"),
    }
}
/// Read back the bottom-up float map.
fn floats(file: &[u8]) -> Vec<Vec3> {
    let head: Vec<_> = file.splitn(4, |&b| b == b'\n').collect();
    let width: usize = std::str::from_utf8(head[1])
        .unwrap()
        .split(' ')
        .next()
        .and_then(|w| w.parse().ok())
        .unwrap();
    let pixels: Vec<Vec3> = head[3]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect::<Vec<_>>()
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&c| c.into())
        .collect();
    pixels.rchunks_exact(width).flatten().copied().collect()
}
fn scene(code: &str) -> Scene {
    let (scene, ..) = Scene::default().batch(code, Path::new(".")).unwrap();
    scene.unwrap()
}
/// Relative difference after averaging blocks, so noise mostly cancels.
fn apart(a: &[Vec3], b: &[Vec3], size: (usize, usize), block: usize) -> (f32, f32) {
    let shrink = |p: &[Vec3]| -> Vec<Vec3> {
        (0..size.1 / block)
            .flat_map(|y| (0..size.0 / block).map(move |x| (x, y)))
            .map(|(x, y)| {
                (0..block * block)
                    .map(|i| p[(y * block + i / block) * size.0 + x * block + i % block])
                    .sum::<Vec3>()
                    / (block * block) as f32
            })
            .collect()
    };
    let (a, b) = (shrink(a), shrink(b));
    let level = b.iter().map(|c| c.element_sum()).sum::<f32>() / b.len() as f32;
    let each = a
        .iter()
        .zip(&b)
        .map(|(a, b)| (*a - *b).abs().element_sum() / level);
    let worst = each.clone().fold(0., f32::max);
    (each.sum::<f32>() / a.len() as f32, worst)
}
/// A flat panorama of one color.
fn flat_sky(dir: &Path) {
    let mut bytes = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 8 +X 16\n".to_vec();
    for _ in 0..8 * 16 {
        bytes.extend([128, 128, 128, 129]);
    }
    std::fs::write(dir.join("flat.hdr"), bytes).unwrap();
}
fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("jolt-photo-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn options_reject_what_they_cannot_honor() {
    let s = Settings::parse(&["quality=final", "size=640x480", "look=neutral"]).unwrap();
    assert_eq!((s.samples, s.bounces, s.size), (512, 8, Some((640, 480))));
    for bad in [
        "quality=ultra",
        "size=9x9",
        "size=4096x4096",
        "samples=0",
        "noise=x",
        "device=tpu",
        "glow=1",
        "seed",
        "fog=0",
        "fog=20:red",
        "shutter=2",
    ] {
        assert!(Settings::parse(&[bad]).is_err(), "{bad}");
    }
    assert!(Settings::parse(&["ev=1", "ev=2"]).is_err());
    let s = Settings::parse(&["fog=20:FF0000", "shutter=.5"]).unwrap();
    assert_eq!((s.fog, s.shutter), (Some((20., Vec3::X)), 0.5));
}

/// Nothing absorbs, so the ball should nearly vanish, rough metal and white
/// fog included.
#[test]
fn white_furnace_keeps_all_energy() {
    let dir = folder("furnace");
    flat_sky(&dir);
    for ((finish, fog), device) in [
        ("0 1", "off"),
        ("1 1", "off"),
        ("1 .3", "off"),
        ("0 1", "20"),
    ]
    .into_iter()
    .flat_map(|f| ["gpu", "compute", "cpu"].map(|d| (f, d)))
    {
        let s = scene(&format!(
            "mat w FFFFFF {finish};sphere a .8 48 32 :w;camera c 0 -4 0 0 0 0 45 36 64 64"
        ));
        let Some(p) = linear(
            &s,
            &dir,
            &format!(
                "sky=flat.hdr floor=off denoise=off samples=256 noise=0 bounces=24 clamp=0 fog={fog} device={device}"
            ),
        ) else {
            continue;
        };
        let middle = p[32 * 64 + 32];
        let mean = p.iter().sum::<Vec3>() / p.len() as f32;
        for v in [mean, middle] {
            assert!(
                v.min_element() > 0.88 && v.max_element() < 1.04,
                "{finish} fog={fog} {device} {v}"
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// Three implementations of the same light transport must agree.
#[test]
fn devices_agree_with_the_offline_integrator() {
    let dir = Path::new(".");
    let cases = [
        (
            "opaque",
            "mat red C03020 0 .5;mat steel C8C8D0 1 .3;mat floor 808080 0 .9;box g 8 8 .1 :floor;at g 0 0 -.05;sphere a .5 32 20 :red;at a -.6 0 .5;sphere b .5 32 20 :steel;at b .6 0 .5",
        ),
        (
            "coated",
            "mat a 204080 0 .6;finish a coat=1 coat_rough=.1;mat b 803030 0 .8;finish b sheen=C0C0FF sheen_rough=.4;mat floor 808080 0 .9;box g 8 8 .1 :floor;at g 0 0 -.05;sphere a .5 32 20 :a;at a -.6 0 .5;sphere b .5 32 20 :b;at b .6 0 .5",
        ),
        (
            "glowing",
            "mat lamp FFFFFF 0 1;emission lamp FFC080 6;mat floor 808080 0 .9;box g 8 8 .1 :floor;at g 0 0 -.05;box l .3 .3 .3 :lamp;at l 0 0 1.2;sphere a .5 32 20 :floor;at a 0 .4 .5",
        ),
    ];
    for (name, code) in cases {
        let s = scene(&format!(
            "{code};lighting studio 14;camera c 0 -4 1.6 0 0 .5 40 36 96 72"
        ));
        let run = |device: &str, samples: u32| {
            linear(
                &s,
                dir,
                &format!(
                    "sky=scene floor=off denoise=off noise=0 clamp=0 filter=0 bounces=5 samples={samples} device={device}"
                ),
            )
        };
        let truth = run("cpu", 512).unwrap();
        for device in ["gpu", "compute"] {
            let Some(p) = run(device, 1024) else { continue };
            let (mean, worst) = apart(&p, &truth, (96, 72), 8);
            eprintln!("{name} {device}: mean {mean:.4} worst {worst:.4}");
            assert!(mean < 0.03 && worst < 0.2, "{name} {device} {mean} {worst}");
        }
    }
}

#[test]
fn style_picks_the_picture_and_large_pixels_stay_whole() {
    let dir = folder("style");
    let s = scene("style psx;box a 1 1 1;camera c 2 -4 2 0 0 0 45 36 640 480");
    let words = ["device=cpu", "samples=2", "denoise=off"];
    let (file, ..) = still(&s, &dir, "c", Settings::parse(&words).unwrap()).unwrap();
    let (w, h, color, data) = crate::media::decode_png(&file, 640, 1 << 20).unwrap();
    assert_eq!((w, h), (640, 480));
    let at = |x: usize, y: usize| &data[(y * 640 + x) * color.samples()..][..3];
    for y in (0..480).step_by(2) {
        for x in (0..640).step_by(2) {
            assert!(at(x, y) == at(x + 1, y) && at(x, y) == at(x + 1, y + 1));
            assert!(at(x, y).iter().all(|v| (v >> 3) << 3 | v >> 5 == *v));
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// A long exposure is the average of the moments it spans.
#[test]
fn shutter_averages_the_moments_it_sees() {
    let dir = Path::new(".");
    let s = scene(
        "mat r C02010 0 .6;box bar 1.6 .3 .3 :r;joint root - 0 0 0;joint hub root 0 0 0;bind bar hub;clip spin 1 loop;key spin hub 0 0 0 0;key spin hub 1 0 90 0;camera c 0 -4 0 0 0 0 45 36 64 64",
    );
    let run = |options: &str| {
        let fixed = "sky=studio floor=off denoise=off filter=0 clip=spin fps=1 device=gpu";
        linear(&s, dir, &format!("{fixed} {options}"))
    };
    let Some(long) = run("time=.5 shutter=1 samples=256") else {
        return;
    };
    let mut sum = vec![Vec3::ZERO; long.len()];
    for i in 0..32 {
        let time = (i as f32 + 0.5) / 32.;
        for (a, b) in sum
            .iter_mut()
            .zip(run(&format!("time={time} samples=32")).unwrap())
        {
            *a += b / 32.;
        }
    }
    let (mean, worst) = apart(&long, &sum, (64, 64), 8);
    assert!(mean < 0.02 && worst < 0.08, "{mean} {worst}");
}

#[test]
fn film_writes_a_video_or_leaves_nothing_behind() {
    let dir = folder("film");
    let s = scene("box a 1 1 1");
    let words = "film orbit a.mp4 .1 fps=20 size=65x48 samples=1 denoise=off device=cpu";
    let words: Vec<_> = words.split(' ').collect();
    let listing = || std::fs::read_dir(&dir).unwrap().count();
    match write(&s, &words, &dir) {
        Ok(report) => {
            assert!(report.contains("2 frames 65x48 at 20 fps"), "{report}");
            let file = std::fs::read(dir.join("a.mp4")).unwrap();
            assert_eq!(&file[4..8], b"ftyp");
            assert!(write(&s, &words, &dir).unwrap_err().contains("exists"));
            assert_eq!(listing(), 1);
        }
        Err(e) => {
            assert!(e.contains("ffmpeg"), "{e}");
            assert_eq!(listing(), 0);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
