//! A single invitation per sampled desktop window. Never part of a scene.
use super::{DIM, HOVER, Hit, LIME, Paint, Rect, WHITE};
use glam::Vec2;
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

const DISABLED: &str = "hide-github-prompt";

pub(super) enum Prompt {
    Off,
    Waiting(Instant),
    Visible(Instant),
}

impl Prompt {
    pub fn new() -> Self {
        let mut roll = [0];
        if SystemRandom::new().fill(&mut roll).is_ok()
            && roll[0] < 51
            && let Ok(dir) = crate::update::data_dir()
        {
            Self::schedule(&dir)
        } else {
            Self::Off
        }
    }

    fn schedule(dir: &Path) -> Self {
        if matches!(dir.join(DISABLED).try_exists(), Ok(false)) {
            Self::Waiting(Instant::now() + Duration::from_secs(30))
        } else {
            Self::Off
        }
    }

    pub fn visible(&self) -> bool {
        matches!(self, Self::Visible(_))
    }

    pub fn tick(&mut self, now: Instant, available: bool, busy: bool) -> bool {
        match *self {
            Self::Waiting(at) if now >= at && available && !busy => {
                *self = Self::Visible(now + Duration::from_secs(20));
                true
            }
            Self::Visible(until) if !available || (now >= until && !busy) => {
                *self = Self::Off;
                true
            }
            _ => false,
        }
    }
}

pub(super) fn disable(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir)
        .and_then(|_| fs::File::create_new(dir.join(DISABLED)))
        .map(|_| ())
        .or_else(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => Ok(()),
            _ => Err("Could not save the reminder preference".into()),
        })
}

pub(super) fn bounds(w: f32, bar: Rect) -> Rect {
    let x = w - 324.;
    let y = if x < bar.0 + bar.2 + 14. { 84. } else { 24. };
    Rect(x, y, 300., 96.)
}

fn buttons(r: Rect) -> [(Hit, Rect); 3] {
    [
        (Hit::GitHub, Rect(r.0 + 14., r.1 + 46., 144., 36.)),
        (Hit::NeverAsk, Rect(r.0 + 164., r.1 + 46., 122., 36.)),
        (Hit::Dismiss, Rect(r.0 + 258., r.1 + 6., 36., 36.)),
    ]
}

pub(super) fn hit(r: Rect, pos: Vec2) -> Hit {
    buttons(r)
        .into_iter()
        .find(|(_, b)| b.contains(pos))
        .map_or(Hit::Surface, |(id, _)| id)
}

pub(super) fn draw(p: &mut Paint<'_>, r: Rect, hover: Hit) {
    p.panel(r, 12.);
    p.icon("star", r.0 + 26., r.1 + 24., 0xffcf59);
    p.text("Enjoying JoltCAD?", r.0 + 46., r.1 + 24., 18., WHITE);
    for (id, b) in buttons(r) {
        let y = b.1 + 18.;
        if id == Hit::GitHub {
            p.rect(b, 8., if hover == id { 0xceff8d } else { LIME });
            p.text("Star on GitHub", b.0 + 11., y, 16., 0x16171c);
            p.icon("external", b.0 + 125., y, 0x16171c);
        } else {
            if hover == id {
                p.rect(b, 8., HOVER);
            }
            let color = if hover == id { WHITE } else { DIM };
            if id == Hit::Dismiss {
                p.icon("close", b.0 + 18., y, color);
            } else {
                p.text("Don’t ask again", b.0 + 10., y, 15., color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Layout, Panel};
    use super::*;
    use glam::vec2;

    #[test]
    fn waits_for_idle_and_never_repeats_in_one_window() {
        let t = Instant::now();
        let mut prompt = Prompt::Waiting(t + Duration::from_secs(30));
        assert!(!prompt.tick(t, true, false));
        let ready = t + Duration::from_secs(31);
        assert!(!prompt.tick(ready, false, false));
        assert!(!prompt.tick(ready, true, true));
        assert!(prompt.tick(ready, true, false));
        assert!(prompt.visible());
        let end = ready + Duration::from_secs(20);
        assert!(!prompt.tick(end, true, true));
        assert!(prompt.tick(end, true, false));
        assert!(!prompt.visible());
        assert!(!prompt.tick(end + Duration::from_secs(60), true, false));
    }

    #[test]
    fn preference_survives_reopening() {
        let dir = crate::parse::temp_path(&std::env::temp_dir(), "jolt-prompt", "");
        assert!(matches!(Prompt::schedule(&dir), Prompt::Waiting(_)));
        disable(&dir).unwrap();
        disable(&dir).unwrap();
        assert!(matches!(Prompt::schedule(&dir), Prompt::Off));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_the_visible_github_button_opens_a_link() {
        for (w, h) in [(430, 360), (1120, 800), (3840, 2160)] {
            let l = Layout::new(
                w,
                h,
                Path::new("very-long-filename-for-a-test-project.forge"),
            );
            let r = l.invitation;
            assert!(r.0 >= l.bar.0 + l.bar.2 || r.1 >= l.bar.1 + l.bar.3);
            assert!(r.1 + r.3 < l.pill.1);
            for (x, y, id) in [
                (70., 64., Hit::GitHub),
                (218., 64., Hit::NeverAsk),
                (276., 24., Hit::Dismiss),
                (24., 24., Hit::Surface),
            ] {
                let p = vec2(r.0 + x, r.1 + y);
                assert!(l.hit(p, Panel::None, true) == id);
                assert!(l.hit(p, Panel::None, false) == Hit::None);
                assert!(l.hit(p, Panel::File, true) != Hit::GitHub);
            }
        }
    }
}
