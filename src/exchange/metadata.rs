//! Write the repetitive part of a GLB header directly from compact records.
//! Keep the existing alphabetical key order and lossless f32 to f64 conversion
//! so legacy exports remain reproducible. Material extensions stay dynamic.
use super::{Export, Geometry};
use serde_core::{Serialize, Serializer, ser::SerializeMap};
use serde_json::json;

pub(super) struct View {
    pub start: usize,
    pub len: usize,
    pub target: Option<u32>,
}

impl Serialize for View {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("buffer", &0)?;
        map.serialize_entry("byteLength", &self.len)?;
        map.serialize_entry("byteOffset", &self.start)?;
        if let Some(target) = self.target {
            map.serialize_entry("target", &target)?;
        }
        map.end()
    }
}

pub(super) struct Accessor {
    pub view: usize,
    pub component: u32,
    pub count: usize,
    pub kind: &'static str,
    pub bounds: Option<([f32; 3], [f32; 3])>,
}

impl Serialize for Accessor {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("bufferView", &self.view)?;
        map.serialize_entry("componentType", &self.component)?;
        map.serialize_entry("count", &self.count)?;
        if let Some((min, max)) = self.bounds {
            map.serialize_entry("max", &max.map(f64::from))?;
            map.serialize_entry("min", &min.map(f64::from))?;
        }
        map.serialize_entry("type", self.kind)?;
        map.end()
    }
}

pub(super) struct Node {
    pub name: String,
    pub mesh: usize,
    pub matrix: Option<[f32; 16]>,
}

impl Serialize for Node {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        if let Some(m) = self.matrix {
            map.serialize_entry("matrix", &m.map(f64::from))?;
        }
        map.serialize_entry("mesh", &self.mesh)?;
        map.serialize_entry("name", &self.name)?;
        map.end()
    }
}

pub(super) struct MeshRecord {
    pub name: String,
    pub geometry: Geometry,
    pub material: usize,
}

impl Serialize for Geometry {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("NORMAL", &self.normal)?;
        map.serialize_entry("POSITION", &self.position)?;
        if let Some(tangent) = self.tangent {
            map.serialize_entry("TANGENT", &tangent)?;
        }
        map.serialize_entry("TEXCOORD_0", &self.uv)?;
        map.end()
    }
}

struct Primitive<'a>(&'a MeshRecord);

impl Serialize for Primitive<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("attributes", &self.0.geometry)?;
        map.serialize_entry("indices", &self.0.geometry.indices)?;
        map.serialize_entry("material", &self.0.material)?;
        map.end()
    }
}

impl Serialize for MeshRecord {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("name", &self.name)?;
        map.serialize_entry("primitives", &[Primitive(self)])?;
        map.end()
    }
}

impl Serialize for Export {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("accessors", &self.buffer.accessors)?;
        map.serialize_entry("asset", &json!({"version":"2.0","generator":"JoltCAD"}))?;
        map.serialize_entry("bufferViews", &self.buffer.views)?;
        map.serialize_entry("buffers", &[json!({"byteLength":self.buffer.bytes.len()})])?;
        let used: std::collections::BTreeSet<_> = self
            .materials
            .iter()
            .filter_map(|m| m.get("extensions")?.as_object())
            .flat_map(|e| e.keys())
            .collect();
        if !used.is_empty() {
            map.serialize_entry("extensionsUsed", &used)?;
        }
        if let Some(files) = &self.sidecars {
            map.serialize_entry("extras", &json!({"joltTextureCount":files.len()}))?;
        }
        if !self.images.is_empty() {
            map.serialize_entry("images", &self.images)?;
        }
        map.serialize_entry("materials", &self.materials)?;
        map.serialize_entry("meshes", &self.meshes)?;
        map.serialize_entry("nodes", &self.nodes)?;
        if self.panel_start.is_some() {
            map.serialize_entry("samplers", &[json!({"wrapS":33071,"wrapT":33071})])?;
        }
        map.serialize_entry("scene", &0)?;
        map.serialize_entry("scenes", &[SceneNodes(self.nodes.len())])?;
        if !self.images.is_empty() {
            let textures: Vec<_> = (0..self.images.len())
                .map(|i| {
                    if self.panel_start.is_some_and(|start| i >= start) {
                        json!({"source":i,"sampler":0})
                    } else {
                        json!({"source":i})
                    }
                })
                .collect();
            map.serialize_entry("textures", &textures)?;
        }
        map.end()
    }
}

struct SceneNodes(usize);

impl Serialize for SceneNodes {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(1))?;
        struct Indices(usize);
        impl Serialize for Indices {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.collect_seq(0..self.0)
            }
        }
        map.serialize_entry("nodes", &Indices(self.0))?;
        map.end()
    }
}
