//! Shared internal parsing, hashing, math, and staging helpers.
use glam::{EulerRot, Quat, Vec3};
use ring::digest::{Context, SHA256, digest};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

type Res<T> = Result<T, String>;

pub const M_PER_STUD: f32 = 0.28;

/// Documentation for optional positional args prints defaults as
/// `[metal=0 [rough=.48]]`, which reads like `key=value` even though the
/// parser historically accepted only bare positional values. Accept either:
/// a leading run of positional args, then any mix of the remaining named
/// args as `name=value`, in any order. A bad key still reports a clear error
/// instead of silently landing in the wrong slot.
pub fn slots<'a>(args: &[&'a str], names: &[&str]) -> Res<Vec<Option<&'a str>>> {
    let mut out = vec![None; names.len()];
    let mut next = 0;
    for &a in args {
        if let Some((k, v)) = a.split_once('=')
            && let Some(idx) = names.iter().position(|n| *n == k)
        {
            if out[idx].is_some() {
                return Err(format!("duplicate {k}"));
            }
            out[idx] = Some(v);
        } else if a.contains('=') {
            return Err(format!(
                "unknown option '{}', expected {}",
                a.split('=').next().unwrap_or(a),
                names.join(", ")
            ));
        } else {
            while next < out.len() && out[next].is_some() {
                next += 1;
            }
            if next >= out.len() {
                return Err(format!("expected at most {} optional values", names.len()));
            }
            out[next] = Some(a);
            next += 1;
        }
    }
    Ok(out)
}

#[derive(Clone, Debug, Default)]
pub struct Options<'a>(pub BTreeMap<&'a str, &'a str>);

impl<'a> Options<'a> {
    pub fn parse(tokens: &[&'a str], allowed: &[&str]) -> Res<Self> {
        let mut map = BTreeMap::new();
        for &tok in tokens {
            let (k, v) = tok
                .split_once('=')
                .ok_or_else(|| format!("expected key=value, got '{tok}'"))?;
            if !allowed.is_empty() && !allowed.contains(&k) {
                return Err(format!("unknown option '{k}'"));
            }
            if map.insert(k, v).is_some() {
                return Err(format!("duplicate option '{k}'"));
            }
        }
        Ok(Self(map))
    }

    pub fn take(&mut self, key: &str) -> Option<&'a str> {
        self.0.remove(key)
    }

    pub fn get(&self, key: &str) -> Option<&'a str> {
        self.0.get(key).copied()
    }

    pub fn number(&mut self, key: &str, lo: f32, hi: f32) -> Res<Option<f32>> {
        self.take(key).map(|v| bounded(v, lo, hi, key)).transpose()
    }

    pub fn count(&mut self, key: &str, lo: usize, hi: usize) -> Res<Option<usize>> {
        self.take(key).map(|v| count(v, lo, hi, key)).transpose()
    }

    pub fn toggle(&mut self, key: &str) -> Res<Option<bool>> {
        self.take(key).map(|v| toggle(v, key)).transpose()
    }

    pub fn finish(&self) -> Res<()> {
        if let Some(k) = self.0.keys().next() {
            return Err(format!("unknown option '{k}'"));
        }
        Ok(())
    }
}

pub fn number(raw: &str, label: &str) -> Res<f32> {
    raw.parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("invalid {label}: '{raw}'"))
}

pub fn bounded(raw: &str, lo: f32, hi: f32, label: &str) -> Res<f32> {
    let v = number(raw, label)?;
    if !(lo..=hi).contains(&v) {
        return Err(format!("{label} out of range ({lo}..={hi}): {raw}"));
    }
    Ok(v)
}

pub fn count(raw: &str, lo: usize, hi: usize, label: &str) -> Res<usize> {
    let v = raw
        .parse::<usize>()
        .map_err(|_| format!("invalid {label}: '{raw}'"))?;
    if !(lo..=hi).contains(&v) {
        return Err(format!("{label} out of range ({lo}..={hi}): {raw}"));
    }
    Ok(v)
}

pub fn toggle(raw: &str, label: &str) -> Res<bool> {
    match raw {
        "on" | "true" | "1" | "yes" => Ok(true),
        "off" | "false" | "0" | "no" => Ok(false),
        _ => Err(format!("invalid {label}: expected on|off, got '{raw}'")),
    }
}

pub fn split<const N: usize>(raw: &str, label: &str) -> Res<[f32; N]> {
    let parts: Vec<&str> = raw.split(',').collect();
    if parts.len() != N {
        return Err(format!("expected {N} comma-separated values for {label}"));
    }
    let mut out = [0.0; N];
    for (i, s) in parts.into_iter().enumerate() {
        out[i] = number(s, label)?;
    }
    Ok(out)
}

pub fn hex_rgb(raw: &str) -> Res<[u8; 3]> {
    let h = raw.strip_prefix('#').unwrap_or(raw);
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("expected RRGGBB hex color, got '{raw}'"));
    }
    Ok([0, 2, 4].map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()))
}

pub fn hex_linear(raw: &str) -> Res<[f32; 3]> {
    Ok(hex_rgb(raw)?.map(crate::media::srgb_to_linear_u8))
}

pub fn sha256_bytes_hex(bytes: &[u8]) -> String {
    let d = digest(&SHA256, bytes);
    encode_hex(d.as_ref())
}

pub fn sha256_finish(ctx: Context) -> String {
    encode_hex(ctx.finish().as_ref())
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 15) as usize] as char);
    }
    s
}

#[inline]
pub fn mix32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

#[inline]
pub fn f32_key(x: f32) -> u32 {
    if x == 0. { 0 } else { x.to_bits() }
}

#[inline]
pub fn euler_xyz_deg(deg: Vec3) -> Quat {
    Quat::from_euler(
        EulerRot::XYZEx,
        deg.x.to_radians(),
        deg.y.to_radians(),
        deg.z.to_radians(),
    )
}

#[inline]
pub fn y_up(v: Vec3) -> Vec3 {
    Vec3::new(v.x, v.z, -v.y)
}

pub fn map_history_cost<K: Ord, V>(
    old: &BTreeMap<K, V>,
    new: &BTreeMap<K, V>,
    same: impl Fn(&V, &V) -> bool,
    cost: impl Fn(&V) -> usize,
) -> usize {
    old.iter()
        .filter(|(k, v)| !new.get(*k).is_some_and(|n| same(v, n)))
        .map(|(_, v)| cost(v))
        .sum()
}

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn temp_path(dir: &Path, prefix: &str, ext: &str) -> PathBuf {
    let n = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    dir.join(format!("{prefix}-{}-{ns}-{n}{ext}", std::process::id()))
}
