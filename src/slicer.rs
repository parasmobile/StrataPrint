//! Independent fixed-width slicing for simple, closed, self-supporting solids.
use crate::{Result, Settings, model::Mesh};
use i_overlay::{
    core::fill_rule::FillRule,
    float::simplify::SimplifyShape,
    mesh::float::{outline::offset::OutlineOffset, style::OutlineStyle},
};
use std::{collections::BTreeMap, fmt::Write, time::Instant};

type Point = [f64; 2];
type Ring = Vec<Point>;
type Shapes = Vec<Vec<Ring>>;
type Key = [i64; 2];
const WIDTH: f64 = 0.44;
const GRID: f64 = 100_000.;
const LIMIT: usize = 96_000_000;

fn section(mesh: &Mesh, z: f64) -> Result<Shapes> {
    // Half-open edges count shared vertices only once. Round the intersections
    // before linking so that the two directions of a shared edge agree.
    let mut graph: BTreeMap<Key, Vec<Key>> = BTreeMap::new();
    for tri in &mesh.tris {
        let mut hits = [[0; 2]; 2];
        let mut count = 0;
        for i in 0..3 {
            let (a, b) = (tri[i], tri[(i + 1) % 3]);
            if (a[2] <= z) == (b[2] <= z) {
                continue;
            }
            let frac = (z - a[2]) / (b[2] - a[2]);
            hits[count] =
                std::array::from_fn(|j| ((a[j] + frac * (b[j] - a[j])) * GRID).round() as i64);
            count += 1;
        }
        if count == 2 && hits[0] != hits[1] {
            let [a, b] = hits;
            graph.entry(a).or_default().push(b);
            graph.entry(b).or_default().push(a);
        }
    }
    if graph.values().any(|v| v.len() != 2) {
        return Err(
            format!("Open or branching contour at Z {z:.3} mm. Repair the mesh first.").into(),
        );
    }
    let mut rings = vec![];
    while let Some(&start) = graph.keys().next() {
        let mut ring = vec![];
        let mut prev = start;
        let mut at = start;
        loop {
            let adj = graph.remove(&at).ok_or("Broken edge chain")?;
            ring.push(at.map(|x| x as f64 / GRID));
            (prev, at) = (at, if adj[0] == prev { adj[1] } else { adj[0] });
            if at == start {
                break;
            }
        }
        if ring.len() >= 3 {
            rings.push(ring)
        }
    }
    if rings.is_empty() {
        return Err(format!("Empty section at Z {z:.3} mm. Check for floating parts.").into());
    }
    Ok(rings.simplify_shape(FillRule::EvenOdd))
}

fn inset(s: &Shapes, d: f64) -> Shapes {
    s.outline(&OutlineStyle::new(-d))
}

// Pair crossings across every boundary so voids and nested islands are respected.
fn hatch(shapes: &Shapes, spacing: f64, swap: bool) -> Result<Vec<Ring>> {
    let mut rows: BTreeMap<i32, Vec<f64>> = BTreeMap::new();
    let mut hits = 0;
    let u = usize::from(swap);
    let v = 1 - u;
    for ring in shapes.iter().flatten() {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (a, b) = if a[v] <= b[v] { (a, b) } else { (b, a) };
            let row = |y: f64| (y / spacing - 0.5).ceil() as i32;
            for j in row(a[v])..row(b[v]) {
                let y = (j as f64 + 0.5) * spacing;
                let x = a[u] + (b[u] - a[u]) * (y - a[v]) / (b[v] - a[v]);
                rows.entry(j).or_default().push(x);
                hits += 1;
                if hits > 400_000 {
                    return Err("Layer too complex".into());
                }
            }
        }
    }
    let mut lines = Vec::new();
    for (j, mut xs) in rows {
        xs.sort_unstable_by(f64::total_cmp);
        if xs.len() % 2 != 0 {
            return Err("Invalid hatch intersection".into());
        }
        if j % 2 != 0 {
            xs.reverse()
        }
        let y = (j as f64 + 0.5) * spacing;
        for pair in xs.as_chunks::<2>().0 {
            if (pair[1] - pair[0]).abs() > 0.05 {
                lines.push(
                    pair.iter()
                        .map(|&x| if swap { [y, x] } else { [x, y] })
                        .collect(),
                )
            }
        }
    }
    Ok(lines)
}

struct Writer {
    g: String,
    mm: f64,
    seconds: f64,
    pos: Option<Point>,
    rate: f64,
    bed: f64,
}
fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
impl Writer {
    fn path(&mut self, path: &Ring, speed: f64) -> Result<()> {
        if path.len() < 2 {
            return Ok(());
        }
        if path
            .iter()
            .flatten()
            .any(|&v| !(4.0..=self.bed - 4.).contains(&v))
        {
            return Err("Motion outside bed margin".into());
        }
        let [x, y] = path[0];
        let travel = self.pos.map_or(0., |p| distance(p, path[0]));
        self.seconds += travel / 80.;
        if travel > 2. {
            writeln!(self.g, "G1 E-0.6 F1500")?
        }
        writeln!(self.g, "G0 X{x:.4} Y{y:.4} F4800")?;
        if travel > 2. {
            writeln!(self.g, "G1 E0.6 F1500")?;
            self.seconds += 0.048;
        }
        for p in path.windows(2) {
            let [x, y] = p[1];
            let d = distance(p[0], p[1]);
            let e = d * self.rate;
            self.mm += e;
            self.seconds += d / speed;
            writeln!(self.g, "G1 X{x:.4} Y{y:.4} E{e:.6} F{:.0}", speed * 60.)?;
        }
        self.pos = path.last().copied();
        if self.g.len() > LIMIT {
            return Err("Output exceeds 96 MB".into());
        }
        Ok(())
    }
}

pub fn generate(mesh: &Mesh, s: &Settings) -> Result<String> {
    mesh.fit(s)?;
    let started = Instant::now();
    let n = (mesh.size[2] / s.height).round() as usize;
    if n == 0 {
        return Err("Part is thinner than half a layer".into());
    }
    if n * mesh.tris.len() > 170_000_000 {
        return Err(
            "Too complex for the native slicer. Simplify the mesh or increase layer height.".into(),
        );
    }
    let area = std::f64::consts::PI * 0.875_f64.powi(2);
    let rate = s.height * (WIDTH - s.height * (1. - std::f64::consts::FRAC_PI_4)) / area;
    let mut w = Writer {
        g: String::new(),
        mm: 0.,
        seconds: 0.,
        pos: None,
        rate,
        bed: s.bed(),
    };
    writeln!(
        w.g,
        "; StrataPrint {} | experimental Klipper | 220x220 | 0.4 nozzle | PLA 1.75\n; Requires configured START_PRINT and END_PRINT macros\n; total layer number: {n}\nSTART_PRINT BED_TEMP=60 EXTRUDER_TEMP=210\nG90\nM83",
        env!("CARGO_PKG_VERSION")
    )?;
    for i in 0..n {
        if started.elapsed().as_secs() > 90 {
            return Err("Native slice timed out".into());
        }
        let z = (i + 1) as f64 * s.height;
        let shape = section(mesh, z - s.height / 2.)?;
        if shape.is_empty() {
            return Err("Missing solid section".into());
        }
        writeln!(w.g, "; CHANGE_LAYER\n; Z_HEIGHT: {z:.4}\nG0 Z{z:.4} F480")?;
        let speed = if i == 0 { 18. } else { 40. };
        for k in (0..s.walls).rev() {
            let paths = inset(&shape, WIDTH * (k as f64 + 0.5));
            if k == 0 && paths.len() < shape.len() {
                return Err(
                    format!("Feature too narrow for a 0.44 mm line on layer {}", i + 1).into(),
                );
            }
            writeln!(
                w.g,
                "; FEATURE: {} wall",
                if k == 0 { "Outer" } else { "Inner" }
            )?;
            for mut r in paths.into_iter().flatten() {
                if let Some(&p) = r.first() {
                    r.push(p);
                    w.path(&r, speed)?
                }
            }
        }
        let solid = i < 3 || i + 3 >= n;
        if solid || s.infill > 0 {
            let fill = inset(&shape, WIDTH * (s.walls as f64 + 0.1));
            let spacing = if solid {
                WIDTH
            } else {
                WIDTH * 100. / s.infill as f64
            };
            writeln!(
                w.g,
                "; FEATURE: {} infill",
                if solid { "Solid" } else { "Sparse" }
            )?;
            for line in hatch(&fill, spacing, i % 2 == 1)? {
                w.path(&line, speed)?
            }
        }
    }
    let grams = w.mm * area * 0.00124;
    writeln!(
        w.g,
        "M400\nEND_PRINT\n; total filament weight [g] : {grams:.2}\n; motion seconds: {:.0}",
        w.seconds
    )?;
    Ok(w.g)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hole_grows_as_outer_wall_shrinks() {
        let rings = vec![
            vec![[0., 0.], [20., 0.], [20., 20.], [0., 20.]],
            vec![[5., 5.], [5., 15.], [15., 15.], [15., 5.]],
        ];
        let shape = inset(&rings.simplify_shape(FillRule::EvenOdd), 1.);
        let paths = hatch(&shape, 1., false).unwrap();
        let mid: Vec<_> = paths.iter().filter(|l| l[0][1] == 10.5).collect();
        assert_eq!(mid.len(), 2);
        for (v, e) in mid
            .iter()
            .flat_map(|l| l.iter().map(|p| p[0]))
            .zip([1., 4., 16., 19.])
        {
            assert!((v - e).abs() < 0.001, "{v} expected {e}")
        }
    }
}
