use crate::{Result, Settings, nonce};
use serde_json::{Value, json};

pub struct Job {
    pub id: String,
    pub code: String,
    offsets: Vec<usize>,
    grams: f64,
    time: String,
    bed: f64,
}
impl Job {
    pub fn new(code: String, s: &Settings) -> Result<Self> {
        let mut offsets: Vec<_> = code
            .match_indices("; CHANGE_LAYER")
            .filter_map(|(i, _)| {
                if i == 0 || code.as_bytes()[i - 1] == b'\n' {
                    Some(i)
                } else {
                    None
                }
            })
            .collect();
        let field = |key: &str| {
            code.lines()
                .find_map(|l| l.strip_prefix(key))
                .unwrap_or("")
                .trim()
        };
        if offsets.is_empty()
            || offsets.len() != field("; total layer number:").parse::<usize>()?
            || !code.contains("; FEATURE: Outer wall")
        {
            return Err("Missing layers or inconsistent G-code".into());
        }
        offsets.push(code.len());
        let grams = field("; total filament weight [g] :").parse()?;
        let time = if s.native() {
            let seconds = field("; motion seconds:").parse::<u32>()?;
            format!("{}m {}s", seconds / 60, seconds % 60)
        } else {
            field("; model printing time:")
                .split_once("total estimated time:")
                .map_or("Unknown", |(_, v)| v)
                .trim()
                .into()
        };
        Ok(Self {
            id: nonce()?,
            code,
            offsets,
            grams,
            time,
            bed: s.bed(),
        })
    }
    pub fn summary(&self) -> Value {
        json!({"id":self.id,"layers":self.offsets.len()-1,"grams":self.grams,"time":self.time,"bytes":self.code.len()})
    }
    // Only show deposition moves. Travel, retractions and printer macros are not a simulation.
    pub fn layer(&self, i: usize) -> Result<Value> {
        if i >= self.offsets.len() - 1 {
            return Err("Layer out of range".into());
        }
        let mut pos = [None; 2];
        let mut z = 0.;
        let mut kind = 0;
        let mut paths = Vec::new();
        for line in self.code[self.offsets[i]..self.offsets[i + 1]].lines() {
            if let Some(h) = line.strip_prefix("; Z_HEIGHT: ") {
                z = h.trim().parse::<f64>()?
            }
            if let Some(f) = line.strip_prefix("; FEATURE: ") {
                kind = match f {
                    "Outer wall" => 1,
                    "Inner wall" => 2,
                    "Custom" => 0,
                    f if f.contains("Support") => 4,
                    _ => 3,
                };
                continue;
            }
            let mut parts = line.split(';').next().unwrap_or("").split_whitespace();
            if !matches!(parts.next(), Some("G0" | "G1")) {
                continue;
            }
            let old = pos;
            let mut extrude = false;
            for p in parts {
                if let Some(x) = p.strip_prefix('X') {
                    pos[0] = x.parse::<f64>().ok()
                }
                if let Some(y) = p.strip_prefix('Y') {
                    pos[1] = y.parse::<f64>().ok()
                }
                if let Some(e) = p.strip_prefix('E') {
                    extrude = e.parse::<f64>().is_ok_and(|v| v > 0.)
                }
            }
            if kind != 0
                && extrude
                && old != pos
                && let ([Some(x), Some(y)], [Some(a), Some(b)]) = (old, pos)
                && [x, y, a, b].iter().all(|v| (0.0..=self.bed).contains(v))
            {
                paths.push((x, y, a, b, kind));
                if paths.len() > 400_000 {
                    return Err("Preview exceeds segment limit".into());
                }
            }
        }
        Ok(json!({"z":z,"paths":paths}))
    }
}
