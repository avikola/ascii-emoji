"""Package the native release build and test the extracted executable."""

import json
import shutil
import subprocess
import tempfile
from pathlib import Path


# These published crates omit the workspace LICENSE. Keep the upstream
# copies pinned to the revision recorded in each crate's .cargo_vcs_info.json.
WORKSPACE_LICENSES = {
    "rusty_alloc": "5aa803d60cf7a3e58b093bcec8643b687dd4e3d6",
    "rusty_h264": "d4b6c952d30fef0838c3d28355f58bf419eef7ed",
}


def workspace_license(dep, source):
    for repo, revision in WORKSPACE_LICENSES.items():
        if dep["repository"] == f"https://github.com/remade-with-rust/{repo}":
            vcs = json.loads((source / ".cargo_vcs_info.json").read_bytes())
            if vcs["git"]["sha1"] == revision:
                return Path(__file__).parents[1] / "licenses" / repo / "LICENSE"
    return None


def package():
    host = subprocess.check_output(["rustc", "+stable", "-vV"], text=True)
    target = next(line.removeprefix("host: ") for line in host.splitlines() if line.startswith("host: "))
    metadata = json.loads(subprocess.check_output([
        "cargo", "+stable", "metadata", "--locked", "--format-version", "1",
        "--filter-platform", target,
    ]))
    root = metadata["resolve"]["root"]
    version = next(p["version"] for p in metadata["packages"] if p["id"] == root)
    name = f"ascii-emoji-v{version}-{target}"
    windows = "windows" in target
    executable = "ascii-emoji.exe" if windows else "ascii-emoji"
    build = Path(metadata["target_directory"])
    output = build / "dist"
    output.mkdir(exist_ok=True)

    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp) / name
        folder.mkdir()
        shutil.copy2(build / "release" / executable, folder)
        for file in ["LICENSE", "THIRD_PARTY_LICENSES.md", "assets/LICENSE-GRAPHICS"]:
            dest = folder / file
            dest.parent.mkdir(exist_ok=True)
            shutil.copyfile(file, dest)

        # Include notices from the locked dependency versions for this target.
        for dep in metadata["packages"]:
            if dep["id"] == root:
                continue
            source = Path(dep["manifest_path"]).parent
            notices = folder / "licenses" / f"{dep['name']}-{dep['version']}"
            for file in source.iterdir():
                if file.name.lower().startswith(("license", "licence", "copying", "notice", "unlicense")):
                    notices.mkdir(parents=True, exist_ok=True)
                    if file.is_dir():
                        shutil.copytree(file, notices / file.name)
                    else:
                        shutil.copyfile(file, notices / file.name)
            if not notices.exists():
                license_file = workspace_license(dep, source)
                if license_file is None:
                    raise RuntimeError(f"Missing license files for {dep['id']}")
                notices.mkdir(parents=True)
                shutil.copyfile(license_file, notices / "LICENSE")

        archive = shutil.make_archive(str(output / name), "zip" if windows else "gztar", tmp, name)
        extracted = Path(tmp) / "extracted"
        shutil.unpack_archive(archive, extracted)
        result = subprocess.run(
            [extracted / name / executable, "🔥", "--static", "--width", "24"],
            cwd=extracted, check=True, stdout=subprocess.PIPE,
        )
        if not result.stdout.strip() or not result.stdout.isascii():
            raise RuntimeError("Expected a nonempty ASCII frame")
        print(f"Verified {archive}")


if __name__ == "__main__":
    package()
