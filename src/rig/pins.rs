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

    pub(crate) fn pin(&mut self, r: &Region, d: &Draw, args: &[&str]) -> Res<()> {
        let mut weights = Weights::default();
        if args.len() > 4 {
            return Err("expected up to four joint=weight pairs".into());
        }
        for (i, token) in args.iter().enumerate() {
            let (name, value) = token.split_once('=').ok_or("expected joint=weight")?;
            let j = self.deform_joint(name)? as u8;
            let v = number(value)?;
            if v <= 0. || weights.ids[..i].contains(&j) {
                return Err("use distinct joints and positive weights".into());
            }
            weights.ids[i] = j;
            weights.values[i] = v;
        }
        if !args.is_empty() {
            let total = weights.values.iter().sum::<f32>();
            for v in &mut weights.values[..args.len()] {
                *v /= total;
                if *v == 0. {
                    return Err("weight too small after normalization".into());
                }
            }
        }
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
        let Some(b @ Binding::Smooth { .. }) = self.bindings.get(id) else {
            return;
        };
        let weights = self.paint(draw, b);
        self.offset_masks(id, draw, new, indices);
        if let Some(Binding::Smooth { pins, cache, .. }) = self.bindings.get_mut(id) {
            let pins = Arc::make_mut(pins);
            for &i in indices {
                pins.remove(&key(draw.mesh.positions[i]));
            }
            for &i in indices {
                pins.insert(key(new.positions[i]), weights[i]);
            }
            *cache = Arc::default();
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
