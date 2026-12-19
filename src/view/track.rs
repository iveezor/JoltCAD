//! Bounded, deterministic keyframed perspective shots.
use super::{Camera, Draw, Scene, check_size, encode_png, frame, vec2};
pub(crate) struct Track(Vec<(f32, Camera)>);
impl Track {
    pub(crate) fn parse(args: &[&str]) -> Result<Self, String> {
        if !(2..=128).contains(&args.len()) {
            return Err("expected 2..128 camera keys".into());
        }
        let mut keys = Vec::with_capacity(args.len());
        let mut last = 0.;
        for &arg in args {
            let v = arg
                .split(',')
                .map(|s| s.parse::<f32>())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| "invalid camera number")?;
            if !matches!(v.len(), 4 | 6) || !v.iter().all(|x| x.is_finite() && x.abs() <= 1e6) {
                return Err("camera key is time,azimuth,elevation,zoom[,panX,panY]".into());
            }
            let pan = if v.len() == 6 {
                vec2(v[4], v[5])
            } else {
                glam::Vec2::ZERO
            };
            if (keys.is_empty() && v[0] != 0.)
                || v[0] < last
                || v[0] > 600.
                || v[2].abs() > 90.
                || !(0.05..=40.).contains(&v[3])
                || pan.abs().max_element() > 40.
            {
                return Err(
                    "start at 0, times in order through 600s, elevation ±90, zoom .05..40, pan ±40"
                        .into(),
                );
            }
            last = v[0];
            keys.push((
                last,
                Camera {
                    azimuth: v[1],
                    elevation: v[2],
                    zoom: v[3],
                    pan,
                    ..Camera::viewport()
                },
            ));
        }
        Ok(Self(keys))
    }
    pub(crate) fn count(&self, fps: u32) -> Result<u32, String> {
        let count = (self.0.last().unwrap().0 * fps as f32).ceil() as u32;
        if !(1..=600).contains(&count) {
            return Err("shots needs 1..600 frames".into());
        }
        Ok(count)
    }
    fn camera(&self, time: f32) -> Camera {
        // The last key at an instant wins, enabling hard cuts without a
        // zero-duration interpolation or resetting animation time.
        if !time.is_finite() || time <= self.0[0].0 {
            return self.0[0].1;
        }
        let i = self.0.partition_point(|(t, _)| *t <= time);
        if i == 0 {
            return self.0[0].1;
        }
        let (a, start) = self.0[i - 1];
        let Some(&(b, end)) = self.0.get(i) else {
            return start;
        };
        let u = (time - a) / (b - a);
        let mix = |x: f32, y: f32| x + (y - x) * u;
        Camera {
            azimuth: mix(start.azimuth, end.azimuth),
            elevation: mix(start.elevation, end.elevation),
            zoom: mix(start.zoom, end.zoom),
            pan: start.pan.lerp(end.pan, u),
            ..start
        }
    }
    pub(crate) fn render(
        &self,
        scene: &Scene,
        time: f32,
        (w, h): (u32, u32),
        reference: &[Draw],
    ) -> Result<Vec<u8>, String> {
        check_size(w, h)?;
        if !time.is_finite() || time < 0. {
            return Err("shot time must be finite and nonnegative".into());
        }
        let items = scene.display(time)?;
        let timed = scene.fx_frame(time, None)?;
        let base = frame(
            &items,
            (w as usize, h as usize),
            self.camera(time),
            None,
            reference,
            Some(timed.as_ref()),
            scene.effects.mode,
        );
        encode_png(base.flatten(time), w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_time_and_explicit_cuts() {
        let track =
            Track::parse(&["0,0,0,1", "1,90,20,2,.4,0", "1,240,-20,3", "2,360,0,1"]).unwrap();
        assert_eq!(track.count(24).unwrap(), 48);
        let mid = track.camera(0.5);
        assert_eq!(
            (mid.azimuth, mid.elevation, mid.zoom, mid.pan.x),
            (45., 10., 1.5, 0.2)
        );
        assert_eq!(track.camera(1.).azimuth, 240.);
        assert_eq!(track.camera(1.5).azimuth, 300.);
        assert_eq!(track.camera(-1.).azimuth, 0.);
        assert_eq!(track.camera(f32::NAN).azimuth, 0.);
        for invalid in ["-1,0,0,1", "1,nan,0,1", "1,0,91,1", "1,0,0,0", "1,0,0,1,0"] {
            assert!(Track::parse(&["0,0,0,1", invalid]).is_err());
        }
        assert!(
            Track::parse(&["0,0,0,1", "12,0,0,1"])
                .unwrap()
                .count(60)
                .is_err()
        );
    }
}
