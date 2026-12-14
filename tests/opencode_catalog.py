"""Cold OpenCode discovery and Rune selection against a private loopback model."""
import json
from pathlib import Path
import subprocess
import sys
import threading
from http.server import HTTPServer

from opencode_variant import Reply


def fixture(port):
    providers = {}
    for connection, choices in (("lab", ("careful", "very-quick")), ("local", ("low", "high"))):
        variants = [dict(id=name, body={"reasoning_effort": name}) for name in choices]
        providers[connection] = dict(
            package="@opencode/ai/providers/openai-compatible",
            settings=dict(baseURL=f"http://127.0.0.1:{port}/v1"),
            models=dict(neon=dict(name="Neon", variants=variants)),
        )
    folder = Path.home()/".config/opencode"
    folder.mkdir(parents=True)
    with (folder/"opencode.jsonc").open("x") as output:
        json.dump(dict(providers=providers), output)


def exercise():
    with HTTPServer(("127.0.0.1", 0), Reply) as server:
        server.readings = []
        fixture(server.server_port)
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        try:
            subprocess.run(["opencode", "--version"], check=True, timeout=5)
            case = "models::tests::discover_and_run_native_variant"
            output = subprocess.run(["/desktop-test", "--ignored", "--exact", case],
                                    text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                    timeout=75)
            print(output.stdout, flush=True)
            assert output.returncode == 0 and "1 passed" in output.stdout
            assert [v for v in server.readings if v[0] == "agent"] == [("agent", "neon", "very-quick")]
            print("PASS lab/neon#very-quick", server.readings)
        finally:
            server.shutdown()
            worker.join(timeout=2)


def main():
    source = Path(__file__).resolve()
    mounts = json.loads(subprocess.check_output([sys.executable, source.parents[1]/"bin/rune-mounts"]))
    subprocess.run([
        "bwrap", "--unshare-all", "--die-with-parent", "--ro-bind", "/usr", "/usr",
        "--symlink", "usr/bin", "/bin", "--symlink", "usr/lib", "/lib",
        "--symlink", "usr/lib", "/lib64", "--proc", "/proc", "--dev", "/dev",
        "--tmpfs", "/tmp", "--dir", "/home/test", "--dir", "/project", "--chdir", "/project",
        "--clearenv", "--setenv", "PATH", "/usr/bin:/bin", "--setenv", "HOME", "/home/test",
        "--setenv", "P3_CATALOG_TEST", "1", "--setenv", "LANG", "C.UTF-8", *mounts,
        "--ro-bind", str(source), "/catalog.py",
        "--ro-bind", str(source.with_name("opencode_variant.py")), "/opencode_variant.py",
        "/usr/bin/python3", "-B", "/catalog.py",
    ], check=True, timeout=90)


if __name__ == "__main__":
    if Path(__file__) == Path("/catalog.py"):
        exercise()
    else:
        main()
