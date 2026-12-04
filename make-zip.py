import os
import re
import zipfile

ROOT = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(ROOT, "module-src")
PROP = os.path.join(SRC, "module.prop")


def read_props(path):
    props = {}
    with open(path, encoding="utf-8") as fh:
        for raw in fh:
            line = raw.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            key, value = line.split("=", 1)
            props[key.strip()] = value.strip()
    return props


# module.prop is the single source of truth for the release version.
props = read_props(PROP)
version = props.get("version", "").lstrip("v")
if not re.fullmatch(r"\d+\.\d+\.\d+", version):
    raise SystemExit(f"module.prop has an invalid version: {version!r}")

out_zip = os.path.join(ROOT, f"SecretoSpace-v{version}-A50.zip")
if os.path.exists(out_zip):
    os.remove(out_zip)

with zipfile.ZipFile(out_zip, "w", zipfile.ZIP_DEFLATED) as z:
    for root, dirs, files in os.walk(SRC):
        dirs.sort()
        for name in sorted(files):
            full_path = os.path.join(root, name)
            # Relative path with POSIX forward slash
            rel_path = os.path.relpath(full_path, SRC).replace("\\", "/")
            z.write(full_path, rel_path)
            print(f"Added: {rel_path}")
    # Repo-level licence, kept outside module-src so it does not land in the
    # installed module directory.
    license_path = os.path.join(ROOT, "LICENSE")
    if os.path.isfile(license_path):
        z.write(license_path, "LICENSE")
        print("Added: LICENSE")

print(f"\nDone! Output: {out_zip} ({os.path.getsize(out_zip)} bytes)")
