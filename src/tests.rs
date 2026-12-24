use super::*;

#[test]
fn roundtrip_geometry_and_rotation() -> Result<()> {
    let s = Settings::default();
    let raw = Mesh::load(SAMPLE, &s)?;
    assert_eq!(raw.tris.len(), 1248);
    assert_eq!(raw.size[2], 36.);
    let m = Mesh::load(&raw.project()?, &s)?;
    for (a, b) in raw.size.into_iter().zip(m.size) {
        assert!((a - b).abs() < 1e-9);
    }
    let x = Mesh::load(
        &m.binary(),
        &Settings {
            scale: 50.,
            turn: [1, 0, 0],
            ..s
        },
    )?;
    assert!((x.size[1] - 18.).abs() < 0.001);
    assert!((x.size[2] - raw.size[1] * 0.5).abs() < 0.001);
    Ok(())
}

#[test]
fn empty_malformed_or_nonfinite_inputs_fail() {
    let s = Settings::default();
    for bad in [
        b"solid bad\nvertex 0 0 0".as_slice(),
        b"solid nan\nvertex 0 0 1\nvertex 1 1 0\nvertex NaN 1 0",
        b"PK0123",
        &[0; 84],
        b"not a model",
    ] {
        assert!(Mesh::load(bad, &s).is_err())
    }
}

#[test]
fn invalid_settings_fail_before_slice() {
    for invalid in [
        r#"{"printer":"../invalid"}"#,
        r#"{"height":0}"#,
        r#"{"infill":101}"#,
        r#"{"turn":[4,0,0]}"#,
        r#"{"scale":0}"#,
        r#"{"material":"PETG"}"#,
        r#"{"supports":true}"#,
    ] {
        assert!(
            serde_json::from_str::<Settings>(invalid)
                .unwrap()
                .check()
                .is_err()
        );
    }
    assert!(serde_json::from_str::<Settings>(r#"{"start_gcode":"G28"}"#).is_err());
}

#[test]
fn native_gcode_and_layer_preview_agree() -> Result<()> {
    let s = Settings {
        scale: 10.,
        ..Default::default()
    };
    let j = slice(&Mesh::load(SAMPLE, &s)?, &s)?;
    assert_eq!(j.summary()["layers"], 18);
    assert_eq!(j.layer(0)?["z"], 0.2);
    assert_eq!(j.layer(17)?["z"], 3.6);
    assert!(j.layer(18).is_err());
    assert!(!j.layer(1)?["paths"].as_array().unwrap().is_empty());
    assert!(
        j.code
            .contains("START_PRINT BED_TEMP=60 EXTRUDER_TEMP=210\nG90\nM83")
    );
    assert!(j.code.contains("\nEND_PRINT\n"));
    assert!(!j.code.contains("NaN"));
    Ok(())
}

#[test]
fn open_mesh_oversize_or_too_thin_fails() -> Result<()> {
    let s = Settings::default();
    let mut m = Mesh::load(SAMPLE, &s)?;
    m.tris.remove(0);
    assert!(slice(&m, &s).is_err());
    for scale in [1000., 1.] {
        let s = Settings {
            scale,
            ..Default::default()
        };
        assert!(slice(&Mesh::load(SAMPLE, &s)?, &s).is_err());
    }
    Ok(())
}

#[test]
fn missing_or_inconsistent_layer_count_is_rejected() {
    assert!(
        Job::new(
            "; total layer number: 2\n; CHANGE_LAYER\n; FEATURE: Outer wall".into(),
            &Settings::default()
        )
        .is_err()
    );
}

#[test]
#[ignore = "Requires a separate Bambu Studio installation and its system profiles"]
fn studio_printer_material_matrix() -> Result<()> {
    for printer in ["X1 Carbon", "P1P", "P1S", "A1", "A1 mini"] {
        for material in ["PLA", "PETG"] {
            let s = Settings {
                printer: printer.into(),
                material: material.into(),
                scale: 50.,
                supports: material == "PETG",
                ..Default::default()
            };
            let job = slice(&Mesh::load(SAMPLE, &s)?, &s)?;
            assert!(!job.layer(0)?["paths"].as_array().unwrap().is_empty());
        }
    }
    Ok(())
}
