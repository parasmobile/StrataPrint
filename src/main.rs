#![forbid(unsafe_code)]
mod bambu;
mod job;
mod model;
mod slicer;
mod web;
use job::Job;
use model::Mesh;
use serde::{Deserialize, Serialize};
use std::{env, fs, io::Write};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const SAMPLE: &[u8] = include_bytes!("../examples/twist.stl");
const MAX_INPUT: usize = 32 * 1024 * 1024;

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    printer: String,
    material: String,
    height: f64,
    walls: u8,
    infill: u8,
    scale: f64,
    turn: [u8; 3],
    supports: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            printer: "Klipper".into(),
            material: "PLA".into(),
            height: 0.2,
            walls: 2,
            infill: 15,
            scale: 100.,
            turn: [0; 3],
            supports: false,
        }
    }
}
impl Settings {
    fn native(&self) -> bool {
        self.printer == "Klipper"
    }
    fn bed(&self) -> f64 {
        match self.printer.as_str() {
            "Klipper" => 220.,
            "A1 mini" => 180.,
            _ => 256.,
        }
    }
    fn max_z(&self) -> f64 {
        match self.printer.as_str() {
            "Klipper" => 220.,
            "A1 mini" => 180.,
            _ => 250.,
        }
    }
    fn check(&self) -> Result<()> {
        if !matches!(
            self.printer.as_str(),
            "Klipper" | "X1 Carbon" | "P1S" | "P1P" | "A1" | "A1 mini"
        ) || !matches!(self.material.as_str(), "PLA" | "PETG")
            || !(0.1..=0.28).contains(&self.height)
            || !(1..=6).contains(&self.walls)
            || self.infill > 100
            || !(1.0..=1000.).contains(&self.scale)
            || self.turn.iter().any(|v| *v > 3)
        {
            return Err(
                "Invalid settings. Check printer, layer height, walls, infill and scale.".into(),
            );
        }
        if self.native() && (self.supports || self.material != "PLA") {
            return Err("Native mode requires PLA and no supports.".into());
        }
        Ok(())
    }
}
fn nonce() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| "System random source unavailable")?;
    Ok(format!("{:032x}", u128::from_le_bytes(bytes)))
}
fn slice(mesh: &Mesh, s: &Settings) -> Result<Job> {
    let code = if s.native() {
        slicer::generate(mesh, s)?
    } else {
        bambu::generate(mesh, s)?
    };
    Job::new(code, s)
}
fn run() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("serve") => web::serve(!args.iter().any(|s| s == "--no-open")),
        Some("--version" | "-V") => {
            println!("StrataPrint {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("slice") if (3..=4).contains(&args.len()) => {
            let s: Settings = if let Some(path) = args.get(3) {
                serde_json::from_slice(&fs::read(path)?)?
            } else {
                Settings::default()
            };
            if fs::metadata(&args[1])?.len() > MAX_INPUT as u64 {
                return Err("Maximum file size is 32 MiB".into());
            }
            let mesh = Mesh::load(&fs::read(&args[1])?, &s)?;
            let job = slice(&mesh, &s)?;
            let mut out = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&args[2])?;
            out.write_all(job.code.as_bytes())?;
            println!("{}", job.summary());
            eprintln!(
                "Experimental output. Review the exact printer, macros, material and paths before use."
            );
            Ok(())
        }
        _ => {
            println!(
                "StrataPrint {}\n  strataprint [serve [--no-open]]\n  strataprint slice INPUT.stl OUTPUT.gcode [settings.json]\n  strataprint --version\n\nDefault output targets a Klipper 220 mm bed with START_PRINT and END_PRINT macros. Read README before use.",
                env!("CARGO_PKG_VERSION")
            );
            if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
                Ok(())
            } else {
                Err("Invalid arguments".into())
            }
        }
    }
}
fn main() {
    if let Err(e) = run() {
        eprintln!("StrataPrint: {e}");
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests;
