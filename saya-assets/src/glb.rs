//! A small reader for GLB files (moved from Rubirium's renderer, graphics library plan, checkpoint
//! 5; its plant models', wgpu renderer plan, checkpoint 7): binary glTF 2.0, one JSON chunk and
//! one BIN chunk. It reads simple files (one mesh, one triangle primitive, no extensions,
//! materials, textures or node transforms; tightly packed accessors) rather than taking a general
//! glTF crate, which would also refuse custom attributes (Rubirium's `_PART` and `_CLUMP`) without
//! a non-default feature.
//!
//! Values come out as three's GLTFLoader gives them: floats as stored, normalized integers divided
//! by their type's maximum (in double precision, then to f32, as three's `denormalize` and a
//! `Float32Array` do).

use serde_json::Value;

/// What a GLB couldn't give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlbError(pub String);

impl std::fmt::Display for GlbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GLB: {}", self.0)
    }
}

impl std::error::Error for GlbError {}

/// A [`GlbError`] saying `what`: for a reader of a primitive that finds it lacking.
pub fn error(what: impl Into<String>) -> GlbError {
    GlbError(what.into())
}

/// One GLB's first mesh's first primitive: its attributes by glTF name, each as floats with its
/// component count, and its index, if it has one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Primitive {
    pub attributes: Vec<(String, Attribute)>,
    pub indices: Option<Vec<u32>>,
}

/// One attribute: `count` items of `size` floats each, flat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attribute {
    pub size: usize,
    pub values: Vec<f32>,
}

impl Attribute {
    /// The number of items.
    pub fn count(&self) -> usize {
        self.values.len() / self.size.max(1)
    }

    /// Item `i`'s component `c` (0 past its size, as three's `getW` of a three-wide attribute
    /// isn't asked for).
    pub fn get(&self, i: usize, c: usize) -> f32 {
        if c < self.size {
            self.values[i * self.size + c]
        } else {
            0.0
        }
    }
}

impl Primitive {
    /// The attribute named `name` (glTF's own name: `POSITION`, `COLOR_0`, `_PART`…).
    pub fn attribute(&self, name: &str) -> Option<&Attribute> {
        self.attributes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, a)| a)
    }
}

const GLB_MAGIC: u32 = 0x4654_6c67; // "glTF"
const CHUNK_JSON: u32 = 0x4e4f_534a; // "JSON"
const CHUNK_BIN: u32 = 0x004e_4942; // "BIN\0"

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, GlbError> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| error("truncated"))
}

/// The first mesh's first primitive of the GLB `bytes`.
pub fn read_primitive(bytes: &[u8]) -> Result<Primitive, GlbError> {
    if u32_at(bytes, 0)? != GLB_MAGIC {
        return Err(error("not a GLB"));
    }
    if u32_at(bytes, 4)? != 2 {
        return Err(error("not glTF 2"));
    }
    let length = (u32_at(bytes, 8)? as usize).min(bytes.len());
    let mut at = 12;
    let mut json: Option<&[u8]> = None;
    let mut bin: &[u8] = &[];
    while at + 8 <= length {
        let size = u32_at(bytes, at)? as usize;
        let kind = u32_at(bytes, at + 4)?;
        let data = bytes
            .get(at + 8..at + 8 + size)
            .ok_or_else(|| error("a chunk runs past the file"))?;
        match kind {
            CHUNK_JSON => json = Some(data),
            CHUNK_BIN => bin = data,
            _ => {}
        }
        at += 8 + size;
    }
    let json: Value = serde_json::from_slice(json.ok_or_else(|| error("no JSON chunk"))?)
        .map_err(|e| error(format!("its JSON: {e}")))?;
    let primitive = &json["meshes"][0]["primitives"][0];
    if primitive.is_null() {
        return Err(error("no mesh"));
    }
    if primitive["mode"].as_u64().is_some_and(|m| m != 4) {
        return Err(error("not triangles"));
    }
    let mut out = Primitive::default();
    if let Some(attributes) = primitive["attributes"].as_object() {
        for (name, index) in attributes {
            let index = index
                .as_u64()
                .ok_or_else(|| error("an attribute's accessor"))?;
            out.attributes
                .push((name.clone(), read_accessor(&json, bin, index as usize)?));
        }
    }
    if let Some(index) = primitive["indices"].as_u64() {
        let indices = read_accessor_raw(&json, bin, index as usize)?;
        out.indices = Some(indices.values.into_iter().map(|v| v as u32).collect());
    }
    Ok(out)
}

/// Components a glTF type has.
fn components(kind: &str) -> Option<usize> {
    Some(match kind {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" => 4,
        "MAT4" => 16,
        _ => return None,
    })
}

/// Accessor `index`'s values as f64s, raw (integers not normalized), with its component count.
struct Raw {
    size: usize,
    values: Vec<f64>,
    normalized_by: Option<f64>,
}

fn read_accessor_raw(json: &Value, bin: &[u8], index: usize) -> Result<Raw, GlbError> {
    let accessor = &json["accessors"][index];
    let count = accessor["count"]
        .as_u64()
        .ok_or_else(|| error("an accessor's count"))? as usize;
    let size = accessor["type"]
        .as_str()
        .and_then(components)
        .ok_or_else(|| error("an accessor's type"))?;
    let component = accessor["componentType"]
        .as_u64()
        .ok_or_else(|| error("an accessor's component type"))?;
    let normalized = accessor["normalized"].as_bool().unwrap_or(false);
    let (width, max): (usize, f64) = match component {
        5120 => (1, 127.0),
        5121 => (1, 255.0),
        5122 => (2, 32767.0),
        5123 => (2, 65535.0),
        5125 => (4, 4_294_967_295.0),
        5126 => (4, 1.0),
        other => return Err(error(format!("component type {other}"))),
    };
    let view = &json["bufferViews"][accessor["bufferView"]
        .as_u64()
        .ok_or_else(|| error("a sparse or empty accessor"))?
        as usize];
    let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
        + accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
    let stride = view["byteStride"]
        .as_u64()
        .map_or(width * size, |s| s as usize);
    let mut values = Vec::with_capacity(count * size);
    for item in 0..count {
        for c in 0..size {
            let at = start + item * stride + c * width;
            let b = bin
                .get(at..at + width)
                .ok_or_else(|| error("an accessor runs past the buffer"))?;
            values.push(match component {
                5120 => f64::from(b[0] as i8),
                5121 => f64::from(b[0]),
                5122 => f64::from(i16::from_le_bytes([b[0], b[1]])),
                5123 => f64::from(u16::from_le_bytes([b[0], b[1]])),
                5125 => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                _ => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            });
        }
    }
    Ok(Raw {
        size,
        values,
        normalized_by: (normalized && component != 5126).then_some(max),
    })
}

fn read_accessor(json: &Value, bin: &[u8], index: usize) -> Result<Attribute, GlbError> {
    let raw = read_accessor_raw(json, bin, index)?;
    let values = match raw.normalized_by {
        // three's `denormalize`: unsigned divided by the maximum; signed clamped at −1.
        Some(max) => raw
            .values
            .iter()
            .map(|&v| (v / max).max(-1.0) as f32)
            .collect(),
        None => raw.values.iter().map(|&v| v as f32).collect(),
    };
    Ok(Attribute {
        size: raw.size,
        values,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A GLB of one triangle: positions f32, colours u16 normalized, indices u16.
    fn tiny() -> Vec<u8> {
        let mut bin = Vec::new();
        for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend(v.to_le_bytes());
        }
        for v in [65535u16, 0, 32768, 65535, 0, 0, 0, 65535, 0, 0, 0, 65535] {
            bin.extend(v.to_le_bytes());
        }
        for v in [2u16, 0, 1, 0] {
            bin.extend(v.to_le_bytes());
        }
        let json = r#"{"asset":{"version":"2.0"},
            "meshes":[{"primitives":[{"attributes":{"POSITION":0,"COLOR_0":1},"indices":2}]}],
            "accessors":[
              {"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"},
              {"bufferView":1,"componentType":5123,"normalized":true,"count":3,"type":"VEC4"},
              {"bufferView":2,"componentType":5123,"count":3,"type":"SCALAR"}],
            "bufferViews":[
              {"buffer":0,"byteOffset":0,"byteLength":36},
              {"buffer":0,"byteOffset":36,"byteLength":24},
              {"buffer":0,"byteOffset":60,"byteLength":6}],
            "buffers":[{"byteLength":68}]}"#;
        let mut json = json.as_bytes().to_vec();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let mut out = Vec::new();
        let total = 12 + 8 + json.len() + 8 + bin.len();
        out.extend(GLB_MAGIC.to_le_bytes());
        out.extend(2u32.to_le_bytes());
        out.extend((total as u32).to_le_bytes());
        out.extend((json.len() as u32).to_le_bytes());
        out.extend(CHUNK_JSON.to_le_bytes());
        out.extend(json);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(CHUNK_BIN.to_le_bytes());
        out.extend(bin);
        out
    }

    #[test]
    fn a_triangle_reads_back_as_written() {
        let primitive = read_primitive(&tiny()).unwrap();
        let position = primitive.attribute("POSITION").unwrap();
        assert_eq!(position.count(), 3);
        assert_eq!(position.get(1, 0), 1.0);
        let color = primitive.attribute("COLOR_0").unwrap();
        assert_eq!(color.size, 4);
        assert_eq!(color.get(0, 0), 1.0);
        assert_eq!(color.get(0, 2), (32768.0f64 / 65535.0) as f32);
        assert_eq!(primitive.indices, Some(vec![2, 0, 1]));
    }

    #[test]
    fn what_isnt_a_glb_is_refused() {
        assert!(read_primitive(b"not a model at all").is_err());
        let mut truncated = tiny();
        truncated.truncate(40);
        assert!(read_primitive(&truncated).is_err());
    }
}
