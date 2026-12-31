use super::*;

pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options) -> Res<()> {
    match kind {
        "knob" => knob(b, o),
        "dial" => dial(b, o),
        "button" => button(b, o),
        "keypad" => keypad(b, o),
        "switch" => toggle(b, o),
        "lever" => lever(b, o),
        _ => gauge(b, o),
    }
}
fn knob(b: &mut Part, o: &mut Options) -> Res<()> {
    let style = choice(o, "style", "skirted|drum|chickenhead")?;
    let a = angle(o, 35.)?;
    let ribs: usize = choice(o, "ribs", "16|12|0")?.parse().unwrap();
    let cap = if choice(o, "cap", "metal|dark")? == "metal" {
        Metal
    } else {
        Dark
    };
    let n = b.quality(18, 10);
    b.disc(Metal, O, 0.28, 0.082, b.quality(10, 6));
    b.spin(Dark, n, &[(0.5, 0.05), (0.5, 0.13), (0.45, 0.20)]);
    b.at(O, rz(a), |b| {
        if style == "chickenhead" {
            b.plate(
                Dark,
                &[
                    vec2(-0.17, -0.35),
                    vec2(0.17, -0.35),
                    vec2(0.09, 0.47),
                    vec2(-0.09, 0.47),
                ],
                &[],
                0.18,
                0.59,
            );
            b.block(cap, v(0., -0.04, 0.59), v(0.19, 0.45, 0.035), 0.03);
            b.block(Accent, v(0., 0.33, 0.59), v(0.049, 0.26, 0.041), 0.);
            return;
        }
        let r = if style == "drum" { 0.455 } else { 0.38 };
        let ribs = if b.low { ribs / 2 } else { ribs };
        let mut points = circle(if ribs == 0 { n } else { ribs * 2 }, r);
        if ribs > 0 {
            for p in points.iter_mut().step_by(2) {
                *p *= 1.055
            }
        }
        b.profile(Dark, &points, &[(1., 0.19), (1., 0.62), (0.89, 0.68)]);
        b.disc(cap, z(0.668), r * 0.77, 0.028, b.quality(18, 10));
        b.block(Accent, v(0., 0.15, 0.697), v(0.055, 0.249, 0.025), 0.);
        b.block(Accent, v(0., 0.435, 0.18), v(0.065, 0.129, 0.066), 0.);
    });
    Ok(())
}
fn dial(b: &mut Part, o: &mut Options) -> Res<()> {
    let a = angle(o, 0.)?;
    let flat = choice(o, "style", "bevel|flat")? == "flat";
    b.disc(Dark, O, 0.50, 0.06, b.quality(20, 12));
    b.spin(
        Metal,
        b.quality(22, 14),
        &[
            (0.462, 0.05),
            (0.462, 0.109),
            (0.334, if flat { 0.11 } else { 0.18 }),
        ],
    );
    let mut flute = circle(b.quality(40, 20), 0.32);
    for p in flute.iter_mut().step_by(2) {
        *p *= 1.041
    }
    b.at(O, rz(a), |b| {
        b.profile(Main, &flute, &[(1., 0.09), (1., 0.23), (0.88, 0.26)])
    });
    b.block(Accent, v(0., 0.475, 0.067), v(0.04, 0.055, 0.035), 0.);
    print::scale(b, o, false, a)
}
fn button(b: &mut Part, o: &mut Options) -> Res<()> {
    let style = choice(o, "style", "flush|projecting|guarded|estop")?;
    let round = choice(o, "shape", "round|square")? == "round";
    let n = b.quality(12, 7);
    let shape = if round {
        circle(n, 1.)
    } else {
        rect(2., 2., 0.22)
    };
    b.light = flag(o, "lit", false)?;
    let pushed = flag(o, "pressed", false)?;
    let h = match style {
        "projecting" => 0.48,
        "estop" => 0.56,
        _ => 0.33,
    } - if pushed { 0.08 } else { 0. };
    b.profile(
        Metal,
        &shape,
        &[
            (0.5, 0.),
            (0.5, 0.16),
            (0.45, 0.24),
            (0.38, 0.24),
            (0.38, 0.),
            (0.5, 0.),
        ],
    );
    b.profile(Dark, &shape, &[(0.392, 0.005), (0.392, 0.14)]);
    if style == "guarded" {
        b.profile(
            Main,
            &shape,
            &[
                (0.49, 0.17),
                (0.5, 0.40),
                (0.44, 0.42),
                (0.44, 0.17),
                (0.49, 0.17),
            ],
        );
    }
    if style == "estop" {
        b.disc(Dark, z(0.12), 0.225, h - 0.23, n);
        b.spin(Accent, n, &[(0.46, h - 0.16), (0.56, h - 0.10), (0.49, h)]);
    } else {
        b.profile(
            Accent,
            &shape,
            &[
                (0.35, 0.106),
                (0.35, h - 0.04),
                (0.31, h),
                (0.125, h - 0.028),
            ],
        );
    }
    Ok(())
}
fn keypad(b: &mut Part, o: &mut Options) -> Res<()> {
    let h = b.height(o, 86. / 72., 0.45, 3.)?;
    let rows = o.count("rows", 2, 6)?.unwrap_or(4);
    let cols = o.count("cols", 2, 5)?.unwrap_or(3);
    let lip = if choice(o, "style", "bezel|flush")? == "bezel" {
        0.14
    } else {
        0.097
    };
    b.frame(Main, 1., h, 0.082, 0., lip);
    b.block(Dark, z(0.049), v(0.85, h - 0.15, 0.091), 0.022);
    b.screws(0.455, h * 0.5 - 0.045, lip, 0.024);
    print::keypad(b, o, h, rows, cols)
}
fn toggle(b: &mut Part, o: &mut Options) -> Res<()> {
    let a = match choice(o, "state", "up|mid|down")? {
        "up" => -24.,
        "down" => 24.,
        _ => 0.,
    };
    let style = choice(o, "style", "bat|flat|paddle")?;
    let n = b.quality(10, 6);
    b.disc(Metal, O, 0.50, 0.08, n);
    b.disc(Metal, z(0.07), 0.52, 0.22, 6);
    b.disc(Metal, z(0.27), 0.28, 0.27, n);
    b.disc(Dark, z(0.51), 0.19, 0.06, n);
    if flag(o, "boot", false)? {
        b.spin(
            Dark,
            n,
            &[
                (0.35, 0.285),
                (0.32, 0.51),
                (0.21, 0.55),
                (0.25, 0.61),
                (0.16, 0.72),
            ],
        );
    }
    b.at(z(0.48), rx(a), |b| {
        if style == "bat" {
            b.spin(
                Metal,
                n,
                &[
                    (0.09, 0.),
                    (0.09, 0.18),
                    (0.16, 0.84),
                    (0.12, 0.94),
                    (0.045, 0.98),
                ],
            );
        } else {
            b.disc(Metal, O, 0.095, 0.58, n);
            let w = if style == "flat" { 0.25 } else { 0.49 };
            b.block(Accent, z(0.76), v(w, 0.13, 0.48), 0.046);
        }
    });
    if flag(o, "guard", false)? {
        for x in [-0.52, 0.52] {
            b.block(Accent, v(x, 0.17, 0.81), v(0.09, 1.65, 1.62), 0.)
        }
        b.block(Accent, v(0., 0.95, 0.8), v(1.08, 0.11, 1.6), 0.);
        b.block(Accent, v(0., 0.63, 1.59), v(1.11, 0.72, 0.106), 0.05);
    }
    Ok(())
}
fn lever(b: &mut Part, o: &mut Options) -> Res<()> {
    let h = b.height(o, 140. / 32., 1.25, 16.)?;
    let a = o.number("angle", -35., 35.)?.unwrap_or(22.);
    let style = choice(o, "style", "ball|tbar|paddle")?;
    let gate = choice(o, "gate", "slot|boot|bare")?;
    let n = b.quality(10, 6);
    if gate == "slot" {
        b.plate(
            Main,
            &rect(1.5, 2.8, 0.12),
            &[rect(0.46, 2., 0.18)],
            0.,
            0.18,
        );
        b.block(Dark, z(0.05), v(0.48, 2.02, 0.09), 0.18);
        b.screws(0.55, 1.15, 0.18, 0.08);
    } else {
        b.disc(Metal, O, 0.47, 0.10, n);
        if gate == "boot" {
            b.spin(
                Dark,
                n,
                &[
                    (0.48, 0.09),
                    (0.51, 0.21),
                    (0.38, 0.28),
                    (0.42, 0.37),
                    (0.26, 0.53),
                ],
            )
        }
    }
    b.at(z(0.085), rx(-a), |b| {
        b.spin(Dark, n, &[(0.217, 0.04), (0.217, 0.23), (0.16, 0.38)]);
        b.disc(Metal, O, 0.14, h - 0.11, n);
        match style {
            "ball" => b.spin(
                Accent,
                n,
                &[
                    (0.17, h - 0.47),
                    (0.405, h - 0.3),
                    (0.50, h),
                    (0.405, h + 0.3),
                    (0.17, h + 0.47),
                ],
            ),
            "tbar" => b.rod(Accent, v(-0.84, 0., h), v(0.84, 0., h), 0.27, n),
            _ => b.block(Accent, z(h), v(1., 0.39, 0.91), 0.16),
        }
    });
    Ok(())
}
fn gauge(b: &mut Part, o: &mut Options) -> Res<()> {
    let bottom = choice(o, "mount", "panel|bottom")? == "bottom";
    let value = o.number("value", 0., 1.)?.unwrap_or(0.62);
    let extra = if bottom { 0.24 } else { 0. };
    let n = b.quality(18, 10);
    b.disc(Main, O, 0.465, 0.2 + extra, n);
    if bottom {
        b.rod(Metal, v(0., -0.43, 0.16), v(0., -0.68, 0.16), 0.11, 6)
    }
    b.at(z(extra), Quat::IDENTITY, |b| {
        b.spin(
            Metal,
            n,
            &[
                (0.50, 0.152),
                (0.50, 0.228),
                (0.47, 0.26),
                (0.415, 0.26),
                (0.415, 0.152),
                (0.50, 0.152),
            ],
        );
        b.disc(Dark, z(0.196), 0.055, 0.034, b.quality(10, 6));
        b.at(O, rz(135. - 270. * value), |b| {
            b.plate(
                Accent,
                &[
                    vec2(-0.028, -0.12),
                    vec2(0.028, -0.12),
                    vec2(0.007, 0.36),
                    vec2(-0.007, 0.36),
                ],
                &[],
                0.208,
                0.22,
            )
        });
        b.disc(Glass, z(0.235), 0.43, 0.015, n);
    });
    print::scale(b, o, true, 0.)
}
