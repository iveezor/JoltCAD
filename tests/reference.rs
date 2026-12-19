#![cfg(feature = "reference")]
use joltcad::session::{Request, Session};
use serde_json::Value;
use std::{fs, path::PathBuf};
struct Project {
    path: PathBuf,
    s: Session,
}
const BASE: &str = "mat N D1A470 .96 .35;finish N anisotropy=.7 angle=30 coat=.5;mat R 1A3344;emission R 55DDFF 10;box floor 4 3 .15 @0,0,-.65;sphere face .55 24 :N;box rune .10 .1 .5 @0,-.6,0 :R;camera front 0 -3 .35 0 0 0 44 36 48 36";
impl Project {
    fn new(code: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "JoltRef {} {:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&path).unwrap();
        let file = path.join("master.forge");
        fs::write(&file, code).unwrap();
        Self {
            path,
            s: Session::open(&file).unwrap(),
        }
    }
    fn run(&mut self, code: &str) -> Result<(), String> {
        let rev = self.s.revision().to_owned();
        let r = self.s.apply(Request {
            code,
            ..Request::default()
        })?;
        assert!(!r.saved);
        assert_eq!(self.s.revision(), rev);
        Ok(())
    }
    fn file(&self, rel: &str) -> Vec<u8> {
        fs::read(self.path.join(rel)).unwrap()
    }
    fn hdr(&self, folder: &str) -> Vec<f32> {
        let b = self.file(&format!("{folder}/linear.pfm"));
        let mut fields = b.splitn(4, |b| *b == b'\n');
        assert_eq!(fields.next().unwrap(), b"PF");
        let dims = std::str::from_utf8(fields.next().unwrap())
            .unwrap()
            .split_whitespace()
            .map(|s| s.parse::<usize>().unwrap())
            .product::<usize>();
        assert_eq!(fields.next().unwrap(), b"-1.0");
        let pixels: Vec<_> = fields
            .next()
            .unwrap()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        assert!(pixels.iter().all(|x| x.is_finite() && *x >= 0.));
        assert_eq!(pixels.len(), 3 * dims);
        pixels
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
#[test]
fn progressive_deterministic_hdr_matches_cropped_film_and_never_touches_master() {
    let mut p = Project::new(&format!("{BASE};lockview cut front detail crop=7,5,32,24"));
    for (workers, cmd) in [
        (1, "reference front A 8 71 every=2 denoise=on"),
        (3, "reference front B 8 71 denoise=off"),
        (2, "reference @cut C 8 71"),
    ] {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| p.run(cmd))
            .unwrap();
    }
    let a = p.hdr("A");
    assert!(a.iter().any(|v| *v > 5.));
    assert_eq!(a, p.hdr("B"));
    assert_eq!(p.file("A/raw.png"), p.file("B/beauty.png"));
    assert_ne!(p.file("A/raw.png"), p.file("A/beauty.png"));
    assert_eq!(p.file("A/raw.png"), p.file("A/pass-0008.png"));
    assert_ne!(p.file("A/pass-0002.png"), p.file("A/pass-0004.png"));
    let c = p.hdr("C");
    for y in 0..24 {
        let start = ((36 - 5 - 24 + y) * 48 + 7) * 3;
        assert_eq!(&c[96 * y..96 * (y + 1)], &a[start..start + 96]);
    }
    let r: Value = serde_json::from_slice(&p.file("A/manifest.json")).unwrap();
    assert_eq!(r["samples"], 8);
    assert_eq!(r["passes"].as_array().unwrap().len(), 4);
    assert!(p.run("reference front A 1 0").is_err());
    assert_eq!(p.hdr("A"), a);
}
#[test]
fn mixed_transparent_media_receive_environment_and_absorption() {
    let mut p = Project::new(
        "mat Window FFFFFF 0 .1;finish Window transmission=1 ior=1.44 thickness=.08 attenuation=33EE77 distance=.08;mat Glow FFFFFF;emission Glow FFFFFF 3;box cards 2 .12 2 :Glow @0,.2,0;box pane 1.6 .08 1.5 :Window @0,-.1,0;box pane2 1.6 .08 1.5 :Window @0,-.3,0;camera c 0 -3 0 0 0 0 44 36 32 32",
    );
    p.run("reference c Layered 16 7 bounces=10").unwrap();
    let pixels = p.hdr("Layered");
    let mut rgb = [0.; 3];
    for y in 13..19 {
        for x in 13..19 {
            for i in 0..3 {
                rgb[i] += pixels[(y * 32 + x) * 3 + i] / 36.;
            }
        }
    }
    assert!(
        rgb[1] > 1. && rgb[1] > rgb[0] * 3. && rgb[1] > rgb[2] * 2.,
        "{rgb:?}"
    );
}
#[test]
fn bounded_walk_and_shutter_output_include_fx_and_fail_atomically() {
    let mut p = Project::new(
        "mat Wax DAB588;subsurface Wax .83 .055 FFE0B3;finish Wax scatter=.085,.043,.02 membrane=.04;box wing .9 .13 .8 :Wax;light key 0 1 0 FFFFFF 4 3;beam halo -.5 -.4 .1 .5 -.4 .1 .05 10BBEE .04 99EEFF .10 1 .8;camera c 0 -3 0 0 0 0 40 36 32 24;lockview sweep c turntable frames=4 duration=1 temporal=2 shutter=.6",
    );
    p.run("reference @sweep Walk 6 9 frame=1 scatter=walk")
        .unwrap();
    p.run("reference @sweep Single 6 9 frame=1 scatter=single")
        .unwrap();
    assert_ne!(p.hdr("Walk"), p.hdr("Single"));
    let r: Value = serde_json::from_slice(&p.file("Walk/manifest.json")).unwrap();
    assert_eq!(r["times"].as_array().unwrap().len(), 2);
    for code in [
        "trial reference c Bad 2 3",
        "reference c ../Bad 1 0",
        "reference @sweep Bad 3 7 frame=4",
        "reference @sweep Bad 4 5 time=0",
        "reference c Bad 0 7",
        "reference c Bad 2 7 bounces=0",
        "reference c Bad 5 7 radius=NaN",
        "reference c Bad 2 7 every=0",
        "reference c Bad 1 0 seed=9",
        "reference c Bad 1 0 denoise=on denoise=on",
    ] {
        assert!(p.run(code).is_err(), "{code}");
    }
    assert!(!p.path.join("Bad").exists());
    assert!(fs::read_dir(&p.path).unwrap().all(|d| {
        !d.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".forge-bundle")
    }));
}
