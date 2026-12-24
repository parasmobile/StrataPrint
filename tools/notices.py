"""Rebuild third-party notices from the locked crates. Run from the repository root."""
import json
from pathlib import Path
import subprocess

metadata = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--format-version", "1"]))
out = ["StrataPrint third-party notices",
       "Includes build dependencies and conditional targets. Original licenses apply.",
       "MIT is selected where offered. constant_time_eq uses MIT-0.",
       "The Unicode license also applies to unicode-ident.\n"]
for crate in metadata["packages"]:
    name = crate["name"]
    if name == "strataprint":
        continue
    root = Path(crate["manifest_path"]).parent
    files = [p for p in root.iterdir() if p.name.lower() in
             ("license-mit", "license-mit.md", "license-mit0", "license-unicode", "notices.md")]
    if not files:
        files = [p for p in root.iterdir() if p.name.lower() in
                 ("license", "license.txt", "license.md", "authors")]
    if name in ("i_key_sort", "i_overlay"):
        # Upstream MIT texts at the source commits in .cargo_vcs_info.json.
        files = [Path("tools/licenses") / (name + ".txt")]
    if not files or "MIT" not in crate["license"]:
        raise ValueError("Review license for " + name)
    out += ["=" * 70, f'{name} {crate["version"]} | {crate["license"]}',
            f'https://crates.io/crates/{name}/{crate["version"]}']
    for f in sorted(files):
        out += ["\n" + f.read_text(encoding="utf-8").strip() + "\n"]
Path("THIRD_PARTY_NOTICES.txt").write_bytes(("\n".join(out) + "\n").encode())
