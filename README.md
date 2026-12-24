# StrataPrint

A local 3D print workspace with a Rust slicer and a browser interface. Import an STL or a basic 3MF, turn and scale the part, inspect individual layers, then export geometry or G-code. Models stay on your computer. No account, cloud service or printer connection is required.

**Experimental software.** No physical print has been validated. Review all output in a separate G-code viewer before use. Never use the native Klipper file on a Bambu printer.

![StrataPrint workspace showing the Twist example](docs/workspace.png)

## Install

Find the [release downloads](https://github.com/parasmobile/StrataPrint/releases). Choose the archive for your operating system and processor, extract it, and open a terminal in the extracted directory. For macOS and Linux run `./strataprint`. For Windows run `.\strataprint.exe` in PowerShell. Keep the terminal open. If the browser does not open, paste the full local link printed in the terminal into your browser. Press Ctrl+C to quit.

Builds are unsigned. If your system blocks a downloaded executable, use the source installation below. Do not disable system security controls.

### Build from source

1. Install stable Rust with Cargo from [rustup.rs](https://rustup.rs/). Use Rust 1.89 or later. macOS also needs Xcode Command Line Tools (`xcode-select --install`). On Windows install Visual Studio Build Tools with Desktop development with C++. Debian or Ubuntu users can install `build-essential`.
2. Download and extract the [source ZIP](https://github.com/parasmobile/StrataPrint/archive/refs/heads/main.zip), or use Git as below. Open a terminal in the repository folder.
3. Run the following commands. The first build needs internet access for dependencies. The browser interface is embedded in the binary. No JavaScript package manager is required.

```sh
git clone https://github.com/parasmobile/StrataPrint.git
cd StrataPrint
cargo test --locked
cargo run --locked --release
```

To install to your Cargo bin directory, run `cargo install --locked --path .` in the source folder. Start with `strataprint`. Remove with `cargo uninstall strataprint`.

## First slice

1. The included Twist model opens automatically. Drag to orbit, scroll to zoom, or choose Top. Use X, Y or Z to rotate the model in 90° steps. Imported STL units are millimeters.
2. Select the exact printer. The default is an experimental **Klipper** profile. For Bambu hardware, install Bambu Studio separately and choose the matching machine before slicing.
3. Choose the material, layer height, wall count and infill. Set the filament price in USD/kg for cost estimates.
4. Click **Slice plate**. Move the slider in Preview to inspect linear extrusion paths. Preview omits travel, macros, arcs and other machine movements. It cannot validate a print.
5. Export G-code only after checking the profile. Export STL and Export 3MF save transformed geometry only. No command sends files to hardware.

![Layer paths for the sample](docs/preview.png)

## Engines

### Native Rust

For simple, closed, self-supporting solids on a flat base. The implementation intersects triangles with horizontal planes, joins closed contours, computes inward offsets, clips alternating rectilinear infill around holes and generates relative extrusion moves. It fills the first and last three layers. Motion time excludes heating, acceleration, macros and other overhead.

The fixed experimental profile expects a 220 × 220 × 220 mm Klipper machine, XY origin at the bed minimum, 0.4 mm nozzle, 0.44 mm lines and 1.75 mm PLA. It calls `START_PRINT BED_TEMP=60 EXTRUDER_TEMP=210` and `END_PRINT`. Your own macros must handle safe homing, heating and temperature waits, priming, cooling, parking and shutdown. Verify parameter names and clearances on your machine. See [Klipper slicer configuration](https://www.klipper3d.org/Slicers.html).

No support generation, bridging logic, variable-width walls, local top/bottom skin detection, automatic repair, adaptive cooling, collision simulation or multicolor printing in native mode. Narrow features may be omitted. Avoid unsupported islands, roofs over cavities and stepped parts. Treat native G-code as an engineering preview.

### Optional Bambu Studio adapter

Install [Bambu Studio](https://github.com/bambulab/BambuStudio/releases) from its publisher. Restart StrataPrint. Supported selections are X1 Carbon, P1S, P1P, A1 and A1 mini with a 0.4 mm nozzle, Textured PEI Plate and Generic PLA or PETG. Automatic supports are optional. The local adapter runs the [Studio command line](https://github.com/bambulab/BambuStudio/wiki/Command-Line-Usage) on a fresh geometry-only STL and system profiles. It checks output metadata and rejects mismatches. No Bambu plug-in, profile, executable or network service is bundled.

The standard macOS location is `/Applications/BambuStudio.app`. If detection fails, set **both** environment variables to trusted absolute paths before starting. Example for macOS:

```sh
export BAMBU_STUDIO="/Applications/BambuStudio.app/Contents/MacOS/BambuStudio"
export BAMBU_PROFILES="/Applications/BambuStudio.app/Contents/Resources/profiles/BBL"
strataprint
```

On Windows use PowerShell syntax `$env:BAMBU_STUDIO = 'C:\Program Files\Bambu Studio\bambu-studio.exe'` and `$env:BAMBU_PROFILES = 'C:\Program Files\Bambu Studio\resources\profiles\BBL'`. On Linux point to the installed executable and extracted BBL profile directory. The directory must contain machine, process and filament subfolders. Other Studio versions or layouts may be incompatible.

Tested with macOS Bambu Studio 02.09.02.65. The exported file is raw G-code. For a printer workflow that requires a packaged print, export the geometry and reslice in the manufacturer's application. No AMS, remote control, firmware integration or cloud login.

## Command line

```sh
strataprint serve --no-open
# Or, without a browser, from the repository root:
strataprint slice examples/twist.stl preview.gcode examples/klipper.json
strataprint slice examples/twist.stl x1.gcode examples/bambu.json
```

The settings file is optional and defaults to the Klipper example. Existing output files are never overwritten. Height is in mm (0.10–0.28), scale and infill are percentages and turn is a list of quarter turns about X, Y and Z in that order.

## Limits and privacy

- One model at a time. Up to 32 MiB input and 500,000 triangles. The native work limit also depends on the layer count. Leave at least 5 mm XY margin on all sides.
- Only geometry from single-file 3MF models with a standard 3D/3dmodel.model entry is supported. External components, multi-file assemblies, painted properties and printer settings are unsupported. Convert complex assemblies to STL first.
- The UI binds to 127.0.0.1 on a random port. Keep the session link private. No telemetry. Do not expose the local service to a network. The latest slice is held in memory. Studio runs in a temporary folder removed on normal completion. Treat imported models and external software as trusted inputs.

## Licensing

Original StrataPrint code, browser assets and Twist example are under the [MIT License](LICENSE). See [third-party notices](THIRD_PARTY_NOTICES.txt) for dependency terms. Rebuild notices with `python3 tools/notices.py`. Bambu Studio is a separate AGPL-3.0 project with its own terms, including separate terms for its optional networking component. No endorsement or affiliation is implied. Brand names identify compatibility only.
