//! Recessed glazing and optical surfaces. Keep the color in the cavity
//! so the reflection on the polished outer face stays neutral.
use super::*;
use props::{Colors, Seed};

pub(super) fn glass(s: &mut Scene, kind: &str, lit: bool) -> String {
    let pane = matches!(
        kind,
        "porthole" | "window" | "hatch" | "door" | "lamp" | "lantern"
    ) && !lit;
    let name = if pane { "kit_seaglass" } else { "kit_optical" };
    Arc::make_mut(&mut s.materials)
        .entry(name.into())
        .or_insert_with(|| Material {
            name: Some(Arc::from(name)),
            roughness: 0.026,
            color: if pane {
                [0.32, 0.69, 0.73]
            } else {
                [0.96, 0.99, 1.]
            },
            finish: Some(Arc::new(crate::Finish {
                transmission: if pane { 0.94 } else { 1. },
                ior: 1.47,
                thickness: 0.0008,
                ..Default::default()
            })),
            ..Default::default()
        });
    name.into()
}
pub(super) fn mirror(s: &mut Scene) -> String {
    let name = "kit_silvered";
    Arc::make_mut(&mut s.materials)
        .entry(name.into())
        .or_insert_with(|| Material {
            name: Some(Arc::from(name)),
            metallic: 1.,
            roughness: 0.042,
            color: [0.54, 0.65, 0.74],
            ..Default::default()
        });
    name.into()
}

pub(super) fn port(b: &mut Part, phase: f32, small: bool) {
    let n = if small {
        b.quality(12, 8)
    } else {
        b.quality(28, 14)
    };
    b.spin(Dark, n, &[(0.474, 0.), (0.496, 0.023), (0.484, 0.054)]);
    b.spin(
        Metal,
        n,
        &[
            (0.49, 0.031),
            (0.5, 0.073),
            (0.479, 0.108),
            (0.375, 0.119),
            (0.351, 0.098),
            (0.351, 0.03),
            (0.49, 0.031),
        ],
    );
    b.disc(
        if b.light { Accent } else { Main },
        z(0.047),
        0.36,
        0.019,
        n,
    );
    b.ring(Dark, 0.347, 0.024, 0.083, n);
    b.spin(
        Glass,
        n,
        &[
            (0.337, 0.067),
            (0.341, 0.073),
            (0.303, 0.088),
            (0.14, 0.106),
        ],
    );
    if !small {
        b.ring(Metal, 0.363, 0.012, 0.113, n);
        for u in circle(b.quality(10, 6), 0.426) {
            b.at(u.extend(0.109), rz(phase), |b| {
                b.spin(Metal, 6, &[(0.027, 0.), (0.028, 0.023), (0.02, 0.031)])
            })
        }
    }
}

pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options, seed: u32) -> Res<Colors> {
    let mut rng = Seed(seed);
    let n = b.quality(32, 14);
    if kind == "porthole" {
        b.light = flag(o, "lit", false)?;
        port(b, rng.jitter(30.), false);
    } else {
        let dome = kind == "dome";
        let silver = kind == "mirror";
        let h = b.height(o, if dome { 0.51 } else { 0.141 }, 0.093, 1.2)?;
        b.spin(Dark, n, &[(0.457, 0.), (0.493, 0.017), (0.486, 0.057)]);
        b.spin(
            Metal,
            n,
            &[
                (0.496, 0.018),
                (0.5, 0.059),
                (0.483, 0.084),
                (0.433, 0.084),
                (0.419, 0.046),
                (0.496, 0.018),
            ],
        );
        if silver {
            b.spin(
                Glass,
                n,
                &[
                    (0.438, 0.049),
                    (0.439, h),
                    (0.386, h * 0.942),
                    (0.286, h * 0.832),
                    (0.122, h * 0.75),
                ],
            );
            b.ring(Metal, 0.449, 0.019, h, n);
            b.spin(
                Main,
                n,
                &[
                    (0.47, 0.038),
                    (0.464, h),
                    (0.431, h),
                    (0.432, 0.041),
                    (0.47, 0.038),
                ],
            );
        } else {
            // A thin hollow return leaves the space under a dome clear.
            let steps = b.quality(8, 5);
            let mut shell = vec![];
            for i in (0..=steps).rev() {
                let a = 1.443 * i as f32 / steps as f32;
                shell.push((0.422 * a.cos(), 0.064 + (h - 0.071) * a.sin()));
            }
            for i in 0..=steps {
                let a = 1.443 * i as f32 / steps as f32;
                shell.push((0.436 * a.cos(), 0.063 + (h - 0.063) * a.sin()));
            }
            b.spin(Glass, n, &shell);
            b.disc(Main, z(0.052), 0.438, 0.008, n);
            b.ring(Metal, 0.398, 0.009, 0.067, n);
            if dome {
                for u in circle(b.quality(12, 6), 0.457) {
                    b.disc(Metal, u.extend(0.078), 0.015, 0.021, 6);
                }
            }
        }
    }
    Ok(["103D49", "CC9440", "101D26", "FFC272"])
}
