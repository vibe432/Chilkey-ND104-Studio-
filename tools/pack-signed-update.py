#!/usr/bin/env python3
"""Put a signed update file together from published programs: pack-signed-update.py <signed folder> <programs folder> <out>

The signed folder has the manifest.json and manifest.sig that `nd104 update-make` wrote on the author's computer. They
hold the programs' hashes and the signature, nothing secret, so the private key is not needed here. Stops if a program
isn't exactly the one that was signed.
"""
import hashlib, json, pathlib, sys, zipfile

signed, programs, out = map(pathlib.Path, sys.argv[1:4])
manifest = (signed / "manifest.json").read_bytes()
files = {name: (programs / name).read_bytes() for name in json.loads(manifest)["files"]}
for name, want in json.loads(manifest)["files"].items():
    if hashlib.sha256(files[name]).hexdigest() != want:
        sys.exit(f"{name} is not the file that was signed")
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("manifest.json", manifest)
    z.writestr("manifest.sig", (signed / "manifest.sig").read_bytes())
    for name, data in files.items():
        z.writestr(f"files/{name}", data)
print(f"made {out}")
