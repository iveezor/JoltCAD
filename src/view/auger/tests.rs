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

/// Color and coverage of one icon, from its PNG.
fn icon(scene: &Scene, options: &str) -> Option<(usize, Vec<[u8; 4]>)> {
    let words: Vec<_> = options.split(' ').collect();
    let (cells, size, note) = match icons(scene, Path::new("."), words[0], &words[1..], 64) {
        Err(e) if !options.contains("device=cpu") && e.contains("adapter") => return None,
        other => other.unwrap_or_else(|e| panic!("{options}: {e}")),
    };
    eprintln!("{options}\n  {note}");
    assert_eq!(cells.len(), 1);
    let png = cells[0].1.png(size).unwrap();
    let (w, h, color, data) = crate::media::decode_png(&png, 4096, 1 << 26).unwrap();
    assert_eq!((w as usize, h as usize), size);
    let pixels = data
        .chunks_exact(color.samples())
        .map(|p| [p[0], p[1], p[2], p.get(3).copied().unwrap_or(255)])
        .collect();
    Some((size.0, pixels))
}
const TOYS: &str = "mat r D02020 0 .5;mat g 20C040 0 .5;box red_body 1 1 1 :r;sphere red_knob .2 24 16 @0,0,.65 :r;box green 1 1 1 @4,0,0 :g;box floor 40 40 .1 @0,0,-.6";

#[test]
fn an_icon_is_one_subject_on_a_clear_background() {
    let s = scene(TOYS);
    let mut seen = Vec::new();
    for device in ["gpu", "compute", "cpu"] {
        let Some((w, p)) = icon(
            &s,
            &format!("red* samples=16 size=96x64 look=neutral device={device}"),
        ) else {
            continue;
        };
        let cover = |x: usize, y: usize| p[y * w + x][3];
        assert_eq!((w, p.len()), (96, 96 * 64));
        assert_eq!([cover(0, 0), cover(95, 63), cover(48, 32)], [0, 0, 255]);
        // Tall subjects reach the padding above and below.
        let rows: Vec<_> = (0..64)
            .filter(|&y| (0..w).any(|x| cover(x, y) > 127))
            .collect();
        assert!((2..7).contains(&rows[0]) && (57..62).contains(rows.last().unwrap()));
        // Red all the way into the clear pixels beside it, and no green box.
        for c in p.iter().filter(|c| c[3] > 0) {
            assert!(c[0] > c[1] && c[0] > c[2], "{device} {c:?}");
        }
        seen.push(p);
    }
    for other in &seen[1..] {
        let apart: u32 = seen[0]
            .iter()
            .zip(other)
            .map(|(a, b)| u32::from(a[3].abs_diff(b[3])))
            .sum();
        assert!(apart as f32 / (seen[0].len() as f32) < 2., "{apart}");
    }
}

#[test]
fn icon_trim_surrounds_the_subject() {
    let s = scene(TOYS);
    let count = |options: &str, test: &dyn Fn(&[u8; 4]) -> bool| {
        icon(&s, &format!("green samples=4 device=cpu {options}"))
            .unwrap()
            .1
            .iter()
            .filter(|c| test(c))
            .count()
    };
    let blue = |c: &[u8; 4]| c[2] > 200 && c[0] < 40 && c[3] == 255;
    assert_eq!(count("bg=none", &blue), 0);
    assert!(count("outline=4:0000FF", &blue) > 300);
    let soft = |c: &[u8; 4]| (1..255).contains(&c[3]);
    assert!(count("glow=8:0000FF", &soft) > count("bg=none", &soft) + 200);
    assert_eq!(count("bg=0000FF", &|c| c[3] < 255), 0);
    assert!(count("bg=0000FF", &blue) > 1000);
}

#[test]
fn a_contact_shadow_stays_near_the_subject() {
    let s = scene(TOYS);
    let options = "green samples=64 size=128 shadow=on device=gpu";
    let Some((w, p)) = icon(&s, options) else {
        return;
    };
    let dark = |c: &[u8; 4]| c[3] > 20 && c[3] < 250 && c[0].max(c[1]).max(c[2]) < 60;
    assert!(p.iter().filter(|c| dark(c)).count() > 100);
    let edge = (0..w).flat_map(|i| [i, (w - 1) * w + i, i * w, i * w + w - 1]);
    for i in edge {
        assert!(p[i][3] < 4, "{i} {:?}", p[i]);
    }
}

#[test]
fn icon_sets_name_their_files_and_keep_relative_size() {
    let dir = folder("icons");
    let s = scene(
        "box big_a 2 2 2;box big_b 1 1 3;box small 1 1 1 @5,0,0;box floor 40 40 .1 @0,0,-1.6",
    );
    let run = |words: &str| write(&s, &words.split(' ').collect::<Vec<_>>(), &dir);
    let fast = "samples=1 denoise=off device=cpu size=32";
    let report = run(&format!("icon each set {fast} fit=same")).unwrap();
    assert!(report.contains("2 icons: big small"), "{report}");
    let filled = |name: &str| {
        let file = std::fs::read(dir.join(name)).unwrap();
        let (_, _, color, data) = crate::media::decode_png(&file, 32, 1 << 20).unwrap();
        assert_eq!(color.samples(), 4);
        data.iter().skip(3).step_by(4).filter(|a| **a > 127).count()
    };
    assert!(filled("set/big.png") > 3 * filled("set/small.png"));
    run(&format!("icon big*,small sheet.png {fast}")).unwrap();
    let sheet = std::fs::read(dir.join("sheet.png")).unwrap();
    let (w, h, ..) = crate::media::decode_png(&sheet, 64, 1 << 20).unwrap();
    assert_eq!((w, h), (64, 32));
    for (words, reason) in [
        ("icon each set samples=1", "exists"),
        ("icon tiny tiny.png samples=1", "unknown object"),
        ("icon small ../a.png samples=1", "sibling"),
        ("icon small a.png bg=red", "bg"),
        ("film orbit a.mp4 1 bg=none", "transparency"),
    ] {
        let e = run(words).unwrap_err();
        assert!(e.contains(reason), "{words}: {e}");
    }
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The window saves what it shows, under the next free name.
#[test]
fn a_window_view_becomes_a_numbered_picture() {
    let dir = folder("window");
    let s = scene("box a 1 1 1");
    let view = framing::Framing::new([30., 20.], (64, 48))
        .portrait(&s.display(0.).unwrap())
        .unwrap();
    let held = Saved::held(view.frame(64, 48), (64, 48));
    assert_eq!(held.size(), (1920, 1440));
    let held = held.resized(64, 48);
    let options = ["samples=2", "device=cpu", "denoise=off"];
    let shot = |view| {
        let settings = Settings::parse(&options).unwrap();
        let (file, ..) = capture(&s, &dir, view, settings).unwrap();
        crate::media::decode_png(&file, 64, 1 << 20).unwrap().3
    };
    let apart = shot(view)
        .iter()
        .zip(&shot(held))
        .filter(|(a, b)| a.abs_diff(**b) > 8)
        .count();
    assert!(apart < 64 * 48 / 20, "{apart}");
    let doc = dir.join("toy.forge");
    for name in ["toy-1.png", "toy-2.png"] {
        assert_eq!(snapshot(&s, &doc, held, 0., true).unwrap(), name);
        assert!(dir.join(name).exists());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_slow_card_gives_up_on_previews() {
    let s = scene("box a 1 1 1");
    let settings = |patience: f32| {
        let mut out = Settings::parse(&["quality=draft", "size=64x48", "device=gpu"]).unwrap();
        out.patience = patience;
        out
    };
    // Another reason means that this machine has no usable card.
    if still(&s, Path::new("."), "auto", settings(1e4)).is_err() {
        return;
    }
    let error = still(&s, Path::new("."), "auto", settings(1e-9)).unwrap_err();
    assert_eq!(error, TOO_SLOW);
    // The next picture works as before.
    still(&s, Path::new("."), "auto", settings(0.)).unwrap();
}
