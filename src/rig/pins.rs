//! Sparse, position-based skin overrides apply equally to every UV/normal split
//! and to the corresponding vertices in a partitioned Studio mesh.
use super::{Binding, Draw, Res, Rig, Weights, number};
use crate::{Mesh, region::Region, surface::key};
use std::{collections::BTreeSet, sync::Arc};

impl Rig {
    pub(crate) fn pins_covered(&self, id: &str, next: &Mesh) -> bool {
        let Some(Binding::Smooth { pins, .. }) = self.bindings.get(id) else {
            return true;
        };
        if pins.is_empty() {
            return true;
        }
        let available: std::collections::HashSet<_> =
            next.positions.iter().copied().map(key).collect();
        pins.keys().all(|k| available.contains(k))
    }

    pub(crate) fn has_pins(&self, id: &str) -> bool {
        matches!(self.bindings.get(id), Some(Binding::Smooth { pins, .. }) if !pins.is_empty())
    }

    /// A part got another shape. Every point takes the weights of the old
    /// points around it, and its own where it did not move.
    pub(crate) fn carry(&mut self, id: &str, old: &Mesh, new: &Mesh) {
        use rayon::prelude::*;
        let Some(Binding::Smooth { pins, cache, .. }) = self.bindings.get_mut(id) else {
            return;
        };
        *cache = Arc::default();
        let unique = |m: &Mesh| -> Vec<[f32; 3]> {
            let mut seen = std::collections::HashSet::new();
            let all = m.positions.iter().copied();
            all.filter(|p| seen.insert(key(*p))).collect()
        };
        let (old, new) = (unique(old), unique(new));
        let step = (old.len() * new.len()).div_ceil(600_000_000).max(1);
        let known: Vec<(glam::Vec3, Option<Weights>)> = (old.iter().step_by(step))
            .map(|p| ((*p).into(), pins.get(&key(*p)).copied()))
            .collect();
        let next = new.par_iter().filter_map(|&p| {
            if let Some(w) = pins.get(&key(p)) {
                return Some((key(p), *w));
            }
            let at = glam::Vec3::from(p);
            let mut near = [(f32::INFINITY, 0usize); 4];
            for (i, (q, _)) in known.iter().enumerate() {
                let d = q.distance_squared(at);
                if d < near[3].0 {
                    let k = near.partition_point(|n| n.0 <= d);
                    near[k..].rotate_right(1);
                    near[k] = (d, i);
                }
            }
            known.get(near[0].1)?.1?;
            let mut pairs: Vec<(u8, f64)> = vec![];
            for (d, i) in near.into_iter().filter(|n| n.0.is_finite()) {
                let Some(w) = known[i].1 else { continue };
                let share = f64::from((near[0].0 + 1e-12) / (d + 1e-12));
                for (j, v) in w.ids.into_iter().zip(w.values).filter(|w| w.1 > 0.) {
                    let v = share * f64::from(v);
                    match pairs.iter_mut().find(|p| p.0 == j) {
                        Some(p) => p.1 += v,
                        None => pairs.push((j, v)),
                    }
                }
            }
            Some((key(p), Weights::from_pairs(&mut pairs, false, "").ok()?))
        });
        *pins = Arc::new(next.collect());
    }
    /// Parts that follow a single joint, with its name.
    pub(crate) fn hung(&self) -> Vec<(String, String)> {
        let one = |(id, b): (&String, &Binding)| match b {
            Binding::Rigid(j) => Some((id.clone(), self.joints[*j].name.clone())),
            Binding::Smooth { .. } => None,
        };
        self.bindings.iter().filter_map(one).collect()
    }
    /// Joints added after these.
    pub(crate) fn extras(&self, names: &[String]) -> Vec<String> {
        let more = self.joints.iter().skip(names.len());
        more.map(|j| j.name.clone()).collect()
    }

    pub(crate) fn pin(&mut self, r: &Region, d: &Draw, args: &[&str]) -> Res<()> {
        if args.len() > 4 {
            return Err("expected up to four joint=weight pairs".into());
        }
        let mut pairs = [(0u8, 0f64); 4];
        for (i, token) in args.iter().enumerate() {
            let (name, value) = token.split_once('=').ok_or("expected joint=weight")?;
            let j = self.deform_joint(name)? as u8;
            let v = number(value)?;
            if v <= 0. || pairs[..i].iter().any(|&(id, _)| id == j) {
                return Err("use distinct joints and positive weights".into());
            }
            pairs[i] = (j, v as f64);
        }
        let weights = if args.is_empty() {
            Weights::default()
        } else {
            Weights::from_pairs(&mut pairs[..args.len()], true, "zero total weight")?
        };
        let Some(Binding::Smooth { pins, cache, .. }) = self.bindings.get_mut(&r.object) else {
            return Err(format!("skin {} before editing weights", r.object));
        };
        let pins = Arc::make_mut(pins);
        for &i in r.corners.iter() {
            let k = key(d.mesh.positions[i]);
            if args.is_empty() {
                pins.remove(&k);
            } else {
                pins.insert(k, weights);
            }
        }
        *cache = Arc::default();
        Ok(())
    }

    pub(crate) fn offset_weights(&mut self, id: &str, draw: &Draw, new: &Mesh, indices: &[usize]) {
        self.offset_masks(id, draw, new, indices);
        let Some(Binding::Smooth { pins, cache, .. }) = self.bindings.get_mut(id) else {
            return;
        };
        *cache = Arc::default();
        if pins.is_empty() {
            return;
        }
        let moved: Vec<_> = indices
            .iter()
            .filter_map(|&i| {
                let from = key(draw.mesh.positions[i]);
                pins.get(&from)
                    .copied()
                    .map(|w| (from, key(new.positions[i]), w))
            })
            .collect();
        if moved.is_empty() {
            return;
        }
        let pins = Arc::make_mut(pins);
        for &(from, _, _) in &moved {
            pins.remove(&from);
        }
        for (_, to, w) in moved {
            pins.entry(to).or_insert(w);
        }
    }

    pub(crate) fn weight_report(&self, r: &Region, draw: &Draw) -> Res<String> {
        let binding = self.bindings.get(&r.object).ok_or("region is not bound")?;
        let pins = match binding {
            Binding::Rigid(j) => {
                return Ok(format!("{} rigid {}=1", r.object, self.joints[*j].name));
            }
            Binding::Smooth { pins, .. } => pins,
        };
        let weights = self.paint(draw, binding);
        let mut seen = BTreeSet::new();
        let mut fixed = 0;
        let mut totals = vec![0f64; self.joints.len()];
        let mut error = 0f32;
        for &i in r.corners.iter() {
            let k = key(draw.mesh.positions[i]);
            if !seen.insert(k) {
                continue;
            }
            fixed += usize::from(pins.contains_key(&k));
            let w = weights[i];
            error = error.max((w.values.iter().sum::<f32>() - 1.).abs());
            for (joint, v) in w.ids.into_iter().zip(w.values) {
                totals[joint as usize] += f64::from(v)
            }
        }
        let mean = totals
            .into_iter()
            .enumerate()
            .filter(|(_, v)| *v > 0.)
            .map(|(i, v)| format!("{}={:.6}", self.joints[i].name, v / seen.len() as f64))
            .collect::<Vec<_>>()
            .join(" ");
        Ok(format!(
            "{} points={} pinned={fixed} max_sum_error={error:.8} mean {mean}",
            r.object,
            seen.len()
        ))
    }
}
