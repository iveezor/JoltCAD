//! Wavefront OBJ with its sibling MTL and pictures.
use super::{Model, Part, Res, Surface};
use glam::Vec3;
use std::collections::HashMap;

pub(super) fn read(text: &str, mut sibling: impl FnMut(&str) -> Option<Vec<u8>>) -> Res<Model> {
    let mut out = Model::default();
    let (mut p, mut t, mut n) = (Vec::<Vec3>::new(), Vec::<[f32; 2]>::new(), Vec::new());
    let mut names = HashMap::<String, usize>::new();
    let mut current: Option<usize> = None;
    let mut slots: HashMap<(Option<usize>, [usize; 3]), u32> = HashMap::new();
    let mut parts: Vec<(Option<usize>, Part)> = vec![];
    let nums = |a: &[&str]| -> Vec<f32> { a.iter().filter_map(|v| v.parse().ok()).collect() };
    for line in text.lines() {
        let f: Vec<_> = line.split_whitespace().collect();
        match f.as_slice() {
            ["v", a @ ..] => {
                let v = nums(a);
                if v.len() < 3 {
                    return Err("bad OBJ vertex".into());
                }
                p.push(Vec3::new(v[0], v[1], v[2]));
            }
            ["vt", a @ ..] => {
                let v = nums(a);
                t.push([
                    v.first().copied().unwrap_or(0.),
                    1. - v.get(1).copied().unwrap_or(0.),
                ]);
            }
            ["vn", a @ ..] => {
                let v = nums(a);
                n.push(if v.len() < 3 {
                    Vec3::Z
                } else {
                    Vec3::new(v[0], v[1], v[2])
                });
            }
            ["mtllib", file @ ..] => {
                if let Some(mtl) = sibling(&file.join(" ")) {
                    materials(
                        &String::from_utf8_lossy(&mtl),
                        &mut out,
                        &mut names,
                        &mut sibling,
                    );
                }
            }
            ["usemtl", name @ ..] => current = names.get(&name.join(" ")).copied(),
            ["f", corners @ ..] => {
                let at = |raw: &str, len: usize| -> usize {
                    raw.parse::<i64>()
                        .ok()
                        .map_or(0, |i| if i < 0 { len as i64 + 1 + i } else { i })
                        as usize
                };
                let k = match parts.iter().position(|(m, _)| *m == current) {
                    Some(k) => k,
                    None => {
                        parts.push((
                            current,
                            Part {
                                normals: Some(vec![]),
                                uvs: Some(vec![]),
                                surface: current,
                                ..Part::default()
                            },
                        ));
                        parts.len() - 1
                    }
                };
                let part = &mut parts[k].1;
                let mut ring = Vec::with_capacity(corners.len());
                for c in corners {
                    let mut s = c.split('/');
                    let id = [
                        at(s.next().unwrap_or(""), p.len()),
                        at(s.next().unwrap_or(""), t.len()),
                        at(s.next().unwrap_or(""), n.len()),
                    ];
                    if id[0] == 0 || id[0] > p.len() {
                        return Err("OBJ face points outside its vertices".into());
                    }
                    ring.push(*slots.entry((current, id)).or_insert_with(|| {
                        part.positions.push(p[id[0] - 1]);
                        part.uvs.as_mut().unwrap().push(
                            id[1]
                                .checked_sub(1)
                                .and_then(|i| t.get(i).copied())
                                .unwrap_or([0.; 2]),
                        );
                        part.normals.as_mut().unwrap().push(
                            id[2]
                                .checked_sub(1)
                                .and_then(|i| n.get(i).copied())
                                .unwrap_or(Vec3::ZERO),
                        );
                        part.positions.len() as u32 - 1
                    }));
                }
                for i in 1..ring.len().saturating_sub(1) {
                    part.indices.extend([ring[0], ring[i], ring[i + 1]]);
                }
            }
            _ => (),
        }
    }
    out.parts = parts.into_iter().map(|(_, p)| p).collect();
    Ok(out)
}

fn materials(
    text: &str,
    out: &mut Model,
    names: &mut HashMap<String, usize>,
    sibling: &mut impl FnMut(&str) -> Option<Vec<u8>>,
) {
    let mut files = HashMap::new();
    for line in text.lines() {
        let f: Vec<_> = line.split_whitespace().collect();
        if let ["newmtl", name @ ..] = f.as_slice() {
            names.insert(name.join(" "), out.surfaces.len());
            out.surfaces.push(Surface {
                name: name.join(" "),
                ..Surface::default()
            });
            continue;
        }
        let Some(m) = out.surfaces.last_mut() else {
            continue;
        };
        let one = |i: usize| f.get(i).and_then(|v| v.parse::<f32>().ok());
        match f.first().copied() {
            Some("Kd") => {
                m.color = [
                    one(1).unwrap_or(1.),
                    one(2).unwrap_or(1.),
                    one(3).unwrap_or(1.),
                ]
                .map(|c| crate::media::srgb_to_linear_u8((c * 255.) as u8))
            }
            Some("Ns") => m.rough = (2. / (one(1).unwrap_or(30.).max(0.) + 2.)).powf(0.25),
            Some("Pr") => m.rough = one(1).unwrap_or(m.rough),
            Some("Pm") => m.metal = one(1).unwrap_or(m.metal),
            Some("d") => m.opacity = one(1).unwrap_or(1.),
            Some(
                op @ ("map_Kd" | "map_Bump" | "map_bump" | "norm" | "map_Pr" | "map_Pm" | "map_d"),
            ) => {
                let Some(name) = f.last().map(|n| n.replace('\\', "/")) else {
                    continue;
                };
                let name = name.rsplit('/').next().unwrap_or("").to_owned();
                let k = match files.get(&name) {
                    Some(&k) => k,
                    None => {
                        let Some(b) = sibling(&name) else {
                            out.missing.push(name);
                            continue;
                        };
                        out.pictures.push(b);
                        files.insert(name, out.pictures.len() - 1);
                        out.pictures.len() - 1
                    }
                };
                let m = out.surfaces.last_mut().unwrap();
                match op {
                    "map_Kd" => m.albedo = Some(k),
                    "map_d" => m.cut = Some((k, 0.5)),
                    "map_Pr" => m.rough_map = Some((k, 0)),
                    "map_Pm" => m.metal_map = Some((k, 0)),
                    _ => m.normal = Some(k),
                }
            }
            _ => (),
        }
    }
}
