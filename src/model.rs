//! Import only geometry. Ignore printer instructions, thumbnails and settings.
use crate::{Result, Settings};
use roxmltree::Node;
use std::{
    collections::HashMap,
    fmt::Write as _,
    io::{Cursor, Read, Write},
};
pub type Point = [f64; 3];
pub type Tri = [Point; 3];
const MAX: usize = 500_000;
pub struct Mesh {
    pub tris: Vec<Tri>,
    pub size: Point,
}

fn stl(bytes: &[u8]) -> Result<Vec<Tri>> {
    if bytes.len() >= 84 {
        let count = u32::from_le_bytes(bytes[80..84].try_into()?) as usize;
        if count <= MAX && bytes.len() == 84 + 50 * count {
            return Ok(bytes[84..]
                .as_chunks::<50>()
                .0
                .iter()
                .map(|chunk| {
                    let mut tri = [[0.; 3]; 3];
                    for (val, raw) in tri
                        .iter_mut()
                        .flatten()
                        .zip(chunk[12..48].as_chunks::<4>().0.iter())
                    {
                        *val = f32::from_le_bytes(*raw) as f64;
                    }
                    tri
                })
                .collect());
        }
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "Invalid binary STL or more than 500,000 triangles")?;
    let mut tris = Vec::new();
    let mut tri = [[0.; 3]; 3];
    let mut n = 0;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if let Some(word) = parts.next()
            && word.eq_ignore_ascii_case("vertex")
        {
            for v in &mut tri[n] {
                *v = parts.next().ok_or("Missing vertex coordinate")?.parse()?;
            }
            n += 1;
            if n == 3 {
                tris.push(tri);
                n = 0;
                if tris.len() > MAX {
                    return Err("Too many triangles".into());
                }
            }
        }
    }
    if n != 0 || !text.trim_start().to_ascii_lowercase().starts_with("solid") {
        return Err("Expected an STL or 3MF model".into());
    }
    Ok(tris)
}
fn attr<'a>(n: Node<'a, '_>, key: &str) -> Result<&'a str> {
    n.attribute(key)
        .ok_or_else(|| format!("3MF missing {key}").into())
}
fn transform(n: Node, p: &mut Point) -> Result<()> {
    if let Some(s) = n.attribute("transform") {
        let m = s
            .split_whitespace()
            .map(str::parse::<f64>)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if m.len() != 12 {
            return Err("Invalid 3MF transform".into());
        }
        let [x, y, z] = *p;
        *p = std::array::from_fn(|j| x * m[j] + y * m[j + 3] + z * m[j + 6] + m[j + 9]);
    }
    Ok(())
}
fn three_mf(data: &[u8]) -> Result<Vec<Tri>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data))?;
    if zip.len() > 4096 {
        return Err("Too many 3MF entries".into());
    }
    let mut xml = String::new();
    zip.by_name("3D/3dmodel.model")
        .map_err(|_| "Expected 3D/3dmodel.model in 3MF")?
        .take(48_000_001)
        .read_to_string(&mut xml)?;
    if xml.len() > 48_000_000 {
        return Err("3MF geometry exceeds 48 MB".into());
    }
    let doc = roxmltree::Document::parse_with_options(
        &xml,
        roxmltree::ParsingOptions {
            nodes_limit: 1_500_000,
            ..Default::default()
        },
    )?;
    let root = doc.root_element();
    let unit = match root.attribute("unit").unwrap_or("millimeter") {
        "millimeter" => 1.,
        "inch" => 25.4,
        "centimeter" => 10.,
        "meter" => 1000.,
        "micron" => 0.001,
        "foot" => 304.8,
        _ => return Err("Unsupported 3MF unit".into()),
    };
    let mut objects = HashMap::new();
    for obj in root.descendants().filter(|n| n.has_tag_name("object")) {
        if objects.insert(attr(obj, "id")?, obj).is_some() {
            return Err("Duplicate object ID".into());
        }
    }
    let mut out = vec![];
    let mut budget = 10_000;
    for item in root.descendants().filter(|n| {
        n.has_tag_name("item")
            && n.attribute("printable") != Some("0")
            && n.attribute("printable") != Some("false")
    }) {
        expand(item, &objects, &mut out, 0, &mut budget)?;
    }
    for v in out.iter_mut().flatten().flatten() {
        *v *= unit;
    }
    Ok(out)
}
fn expand<'a>(
    n: Node<'a, '_>,
    objects: &HashMap<&str, Node<'a, '_>>,
    out: &mut Vec<Tri>,
    depth: usize,
    budget: &mut usize,
) -> Result<()> {
    if depth > 16 || *budget == 0 {
        return Err("3MF component nesting or count exceeds limit".into());
    }
    *budget -= 1;
    if n.attributes().any(|a| a.name() == "path") {
        return Err(
            "Multi-file 3MF assemblies are unsupported. Export a single STL from your slicer."
                .into(),
        );
    }
    let obj = objects
        .get(attr(n, "objectid")?)
        .ok_or("Unknown 3MF object")?;
    let start = out.len();
    if let Some(mesh) = obj.children().find(|c| c.has_tag_name("mesh")) {
        let mut vertices = vec![];
        for v in mesh.descendants().filter(|v| v.has_tag_name("vertex")) {
            vertices.push([
                attr(v, "x")?.parse()?,
                attr(v, "y")?.parse()?,
                attr(v, "z")?.parse()?,
            ]);
        }
        for face in mesh.descendants().filter(|v| v.has_tag_name("triangle")) {
            let mut t = [[0.; 3]; 3];
            for (p, k) in t.iter_mut().zip(["v1", "v2", "v3"]) {
                *p = *vertices
                    .get(attr(face, k)?.parse::<usize>()?)
                    .ok_or("Bad vertex reference")?;
            }
            out.push(t);
            if out.len() > MAX {
                return Err("Too many triangles".into());
            }
        }
    } else {
        for child in obj.descendants().filter(|c| c.has_tag_name("component")) {
            expand(child, objects, out, depth + 1, budget)?
        }
    }
    if start == out.len() {
        return Err("3MF object has no mesh".into());
    }
    if n.has_attribute("transform") {
        for p in out[start..].iter_mut().flatten() {
            transform(n, p)?
        }
    }
    Ok(())
}
impl Mesh {
    pub fn load(data: &[u8], s: &Settings) -> Result<Self> {
        s.check()?;
        let mut tris = if data.starts_with(b"PK") {
            three_mf(data)?
        } else {
            stl(data)?
        };
        if tris.is_empty() {
            return Err("No triangles found".into());
        }
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in tris.iter_mut().flatten() {
            for (axis, &steps) in s.turn.iter().enumerate() {
                for _ in 0..steps {
                    let a = (axis + 1) % 3;
                    let b = (axis + 2) % 3;
                    (p[a], p[b]) = (-p[b], p[a]);
                }
            }
            for j in 0..3 {
                p[j] *= s.scale / 100.;
                if !p[j].is_finite() || p[j].abs() > 1e6 {
                    return Err("Invalid or excessive coordinate".into());
                }
                lo[j] = lo[j].min(p[j]);
                hi[j] = hi[j].max(p[j]);
            }
        }
        let size: Point = std::array::from_fn(|i| hi[i] - lo[i]);
        if size.iter().any(|v| *v < 0.001) {
            return Err("Model has zero thickness".into());
        }
        for p in tris.iter_mut().flatten() {
            for j in 0..3 {
                p[j] -= lo[j];
                if j < 2 {
                    p[j] += (s.bed() - size[j]) / 2.;
                }
            }
        }
        Ok(Self { tris, size })
    }
    pub fn fit(&self, s: &Settings) -> Result<()> {
        let [x, y, z] = self.size;
        if x > s.bed() - 10. || y > s.bed() - 10. || z > s.max_z() {
            return Err(
                "Too large for this bed with a 5 mm margin. Reduce scale or rotate.".into(),
            );
        }
        Ok(())
    }
    pub fn binary(&self) -> Vec<u8> {
        let mut b = vec![0; 80];
        b.extend((self.tris.len() as u32).to_le_bytes());
        for t in &self.tris {
            let [a, b1, c] = *t;
            let u: Point = std::array::from_fn(|i| b1[i] - a[i]);
            let v: Point = std::array::from_fn(|i| c[i] - a[i]);
            let mut normal: Point = std::array::from_fn(|i| {
                u[(i + 1) % 3] * v[(i + 2) % 3] - u[(i + 2) % 3] * v[(i + 1) % 3]
            });
            let len = normal[0].hypot(normal[1]).hypot(normal[2]);
            if len > 0. {
                for x in &mut normal {
                    *x /= len
                }
            }
            for f in normal.iter().chain(t.iter().flatten()) {
                b.extend((*f as f32).to_le_bytes())
            }
            b.extend([0, 0]);
        }
        b
    }
    pub fn project(&self) -> Result<Vec<u8>> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opt = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        z.start_file("[Content_Types].xml", opt)?;
        z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>"#)?;
        z.start_file("_rels/.rels", opt)?;
        z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#)?;
        z.start_file("3D/3dmodel.model", opt)?;
        let mut map = HashMap::new();
        let mut faces = String::new();
        z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources><object id="1" type="model"><mesh><vertices>"#)?;
        for t in &self.tris {
            let mut ids = [0; 3];
            for (id, p) in ids.iter_mut().zip(t) {
                let k = map.len();
                let key = p.map(|v| if v == 0. { 0 } else { v.to_bits() });
                if let std::collections::hash_map::Entry::Vacant(e) = map.entry(key) {
                    write!(z, r#"<vertex x="{}" y="{}" z="{}"/>"#, p[0], p[1], p[2])?;
                    e.insert(k);
                }
                *id = map[&key];
            }
            write!(
                faces,
                r#"<triangle v1="{}" v2="{}" v3="{}"/>"#,
                ids[0], ids[1], ids[2]
            )?;
        }
        write!(
            z,
            r#"</vertices><triangles>{faces}</triangles></mesh></object></resources><build><item objectid="1"/></build></model>"#
        )?;
        Ok(z.finish()?.into_inner())
    }
}
