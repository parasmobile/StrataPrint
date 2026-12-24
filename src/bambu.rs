//! Adapter for a separately installed Bambu Studio. Nothing from its
//! installation is included in the executable or distributed as a preset.
use crate::{Result, Settings, model::Mesh, nonce};
use serde_json::{Map, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub fn installation() -> Option<(PathBuf, PathBuf)> {
    let exe = env::var_os("BAMBU_STUDIO")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                PathBuf::from("/Applications/BambuStudio.app/Contents/MacOS/BambuStudio")
            } else if cfg!(windows) {
                PathBuf::from(r"C:\Program Files\Bambu Studio\bambu-studio.exe")
            } else {
                PathBuf::from("/usr/bin/bambu-studio")
            }
        });
    let base = exe.parent()?;
    let dir = env::var_os("BAMBU_PROFILES")
        .map(PathBuf::from)
        .or_else(|| {
            [
                base.join("../Resources/profiles/BBL"),
                base.join("resources/profiles/BBL"),
                base.join("../share/bambu-studio/resources/profiles/BBL"),
            ]
            .into_iter()
            .find(|p| p.is_dir())
        })?;
    (exe.is_absolute() && exe.is_file() && dir.is_absolute() && dir.join("machine").is_dir())
        .then_some((exe, dir))
}

type Profile = Map<String, Value>;
fn read_profile(dir: &Path, name: &str, depth: u8) -> Result<Profile> {
    if depth > 12 || name.contains(['/', '\\', ':']) || name.is_empty() {
        return Err("Invalid system profile reference".into());
    }
    let bytes = fs::read(dir.join(format!("{name}.json"))).map_err(|_| {
        format!("Missing system profile {name}. Check your Bambu Studio installation.")
    })?;
    let mut local: Profile = serde_json::from_slice(&bytes)?;
    let mut result = if let Some(Value::String(base)) = local.remove("inherits") {
        read_profile(dir, &base, depth + 1)?
    } else {
        Profile::new()
    };
    if let Some(Value::Array(names)) = local.remove("include") {
        for n in names {
            result.extend(read_profile(
                dir,
                n.as_str().ok_or("Bad include")?,
                depth + 1,
            )?)
        }
    }
    result.extend(local);
    Ok(result)
}
struct Workspace(PathBuf);
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn generate(mesh: &Mesh, s: &Settings) -> Result<String> {
    mesh.fit(s)?;
    let (exe, profiles) = installation().ok_or(
        "Install Bambu Studio separately or use the native profile. See README for custom paths.",
    )?;
    let machine = format!("Bambu Lab {}", s.printer);
    let device = read_profile(
        &profiles.join("machine"),
        &format!("{machine} 0.4 nozzle"),
        0,
    )?;
    for k in [
        "machine_start_gcode",
        "machine_end_gcode",
        "default_print_profile",
    ] {
        if device
            .get(k)
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            return Err(format!("Incomplete printer profile, missing {k}").into());
        }
    }
    let mut process = read_profile(
        &profiles.join("process"),
        device["default_print_profile"].as_str().unwrap(),
        0,
    )?;
    let material = format!(
        "Generic {}{}",
        s.material,
        match s.printer.as_str() {
            "A1" => " @BBL A1",
            "A1 mini" => " @BBL A1M",
            _ => "",
        }
    );
    let filament = read_profile(&profiles.join("filament"), &material, 0)?;
    let expected = [
        ("layer_height", s.height.to_string()),
        ("sparse_infill_density", format!("{}%", s.infill)),
        ("wall_loops", s.walls.to_string()),
        ("enable_arc_fitting", "0".to_string()),
        ("enable_support", u8::from(s.supports).to_string()),
    ];
    for (k, v) in &expected {
        process.insert(k.to_string(), Value::String(v.clone()));
    }
    let dir = env::temp_dir().join(format!("strataprint-{}", nonce()?));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&dir)?;
    let _guard = Workspace(dir.clone());
    fs::create_dir(dir.join("data"))?;
    fs::write(dir.join("part.stl"), mesh.binary())?;
    for (name, p) in [
        ("machine", device),
        ("process", process),
        ("filament", filament),
    ] {
        fs::write(dir.join(format!("{name}.json")), serde_json::to_vec(&p)?)?;
    }
    let mut child = Command::new(exe)
        .current_dir(&dir)
        .args([
            "--datadir",
            "data",
            "--load-settings",
            "machine.json;process.json",
            "--load-filaments",
            "filament.json",
            "--curr-bed-type",
            "Textured PEI Plate",
            "--arrange",
            "1",
            "--mstpp",
            "120",
            "--slice",
            "0",
            "--outputdir",
            ".",
            "part.stl",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                let v: Value = fs::read(dir.join("result.json"))
                    .ok()
                    .and_then(|d| serde_json::from_slice(&d).ok())
                    .unwrap_or_default();
                return Err(format!(
                    "Bambu Studio exited with {status}. {}",
                    v["error_message"]
                        .as_str()
                        .unwrap_or("Check model and system profiles.")
                )
                .into());
            }
            break;
        }
        if start.elapsed().as_secs() > 150 {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Bambu Studio timed out".into());
        }
        std::thread::sleep(Duration::from_millis(80))
    }
    let path = dir.join("plate_1.gcode");
    if !path.is_file() || dir.join("plate_2.gcode").exists() {
        return Err("Expected a single plate of G-code".into());
    }
    if path.metadata()?.len() > 96_000_000 {
        return Err("Output exceeds 96 MB".into());
    }
    let code = fs::read_to_string(path)?;
    let config = code
        .split_once("; CONFIG_BLOCK_END")
        .ok_or("Missing Bambu settings")?
        .0;
    for (k, v) in expected.into_iter().chain([
        ("printer_model", machine),
        ("nozzle_diameter", "0.4".into()),
        ("curr_bed_type", "Textured PEI Plate".into()),
        ("filament_settings_id", material),
        ("use_relative_e_distances", "1".into()),
    ]) {
        let key = format!("; {k} = ");
        let found = config
            .lines()
            .find_map(|l| l.strip_prefix(&key))
            .unwrap_or("")
            .trim_matches('"');
        if found != v {
            return Err(format!("Rejected output. Expected {k} = {v}, received {found}").into());
        }
    }
    Ok(code)
}
