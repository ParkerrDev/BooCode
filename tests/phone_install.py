"""Check a staged iPhone release and the separation of physical and simulator evidence."""
from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys
from tempfile import TemporaryDirectory
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
RECORD = "phone-recovery-checks.json"
GOAL = runpy.run_path(str(ROOT / "bin/goal"))


def check_stage(path, device):
    install = device["installation"]
    manifest = (path / "SHA256SUMS").read_bytes()
    assert sha256(manifest).hexdigest() == install["stage_manifest_sha256"]
    for line in manifest.decode().splitlines():
        digest, name = line.split("  ")
        assert (path / name).resolve().is_relative_to(path.resolve())
        assert sha256((path / name).read_bytes()).hexdigest() == digest
    archive = path / "phone.ipa"
    assert archive.stat().st_size == device["bytes"]
    assert sha256(archive.read_bytes()).hexdigest() == install["unsigned_sha256"]
    with ZipFile(archive) as ipa:
        app = ipa.read("Payload/Tasto.app/omarchycode-phone")
        assert sha256(app).hexdigest() == install["executable_sha256"]
    for local, source in (("apple-job", "bin/apple-job"), ("apple-install", "bin/apple-install"),
                          ("ios-release.pbxproj", "remote/phone/ios-release.pbxproj")):
        assert (path / local).read_bytes() == (ROOT / source).read_bytes()
    print("phone release: stage, archive, executable, signing scripts and project match")


def controls(root, record):
    docs = root / "docs"
    docs.mkdir()
    for name in GOAL["DEVICE_INPUTS"]:
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_bytes((ROOT / name).read_bytes())
    check = GOAL["phone_checks"]
    check.__globals__["DOCS"] = docs

    def read(data):
        (docs / RECORD).write_text(json.dumps(data))
        return check()

    baseline = read(record)
    assert baseline["D2-install"]["state"] == "Verified"
    for name in GOAL["DEVICE_INPUTS"]:
        altered = deepcopy(record)
        del altered["device"]["installation"]["inputs"][name]
        row = read(altered)["D2-install"]
        assert row["state"] == "Stale" and row["changed_inputs"] == [name]
    for field in ("unsigned_sha256", "stage_manifest_sha256", "executable_sha256", "bundle_id",
                  "result", "target", "command"):
        altered = deepcopy(record)
        if field in ("result", "target", "command"):
            altered["checks"]["D2-install"][field] = "simulator"
        else:
            altered["device"]["installation"][field] = "invalid"
        try:
            read(altered)
        except SystemExit:
            continue
        raise AssertionError(field)
    changed = deepcopy(record)
    changed["inputs"]["Cargo.lock"] = "changed"
    rows = read(changed)
    assert rows["D2-install"] == baseline["D2-install"]
    assert "Cargo.lock" in rows["A1-phone-countdown"]["changed_inputs"]
    (root / "Cargo.lock").write_bytes(b"later build")
    assert read(record)["D2-install"]["changed_inputs"] == ["Cargo.lock"]
    print("phone release: every missing input, changed build, wrong receipt and simulator isolation passed")


if __name__ == "__main__":
    evidence = json.loads((ROOT / "docs" / RECORD).read_bytes())
    if len(sys.argv) == 2:
        check_stage(Path(sys.argv[1]), evidence["device"])
    with TemporaryDirectory() as folder:
        controls(Path(folder), evidence)
