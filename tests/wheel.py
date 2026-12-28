"""Exercise the exact native executable that pip installed, with temporary data."""
from email.parser import BytesParser
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import venv
import zipfile


READ_ONLY = {"memory_list", "memory_search", "memory_read", "memory_image",
             "memory_library", "memory_year"}


def session(binary, home, version, requests, save=False):
    env = dict(os.environ)
    env.pop("MEMOQUAY_DIR", None)
    env["MEMOQUAY_HOME"] = str(home)
    args = [binary, "mcp", "--compact"]
    if save:
        args.append("--allow-save")
    messages = [
        {"id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-11-25",
            "clientInfo": {"name": "wheel-test", "version": "1"},
            "capabilities": {}}},
        {"method": "notifications/initialized"},
        {"id": 2, "method": "tools/list", "params": {}},
    ]
    for i, (name, data) in enumerate(requests, 3):
        messages.append({"id": i, "method": "tools/call",
                         "params": {"name": name, "arguments": data}})
    stream = "".join(json.dumps({"jsonrpc": "2.0", **item}) + "\n" for item in messages)
    output = subprocess.check_output(args, input=stream, env=env, encoding="utf-8", timeout=35)
    rows = [json.loads(line) for line in output.splitlines()]
    assert [item["id"] for item in rows] == list(range(1, len(requests) + 3))
    info = rows[0]["result"]["serverInfo"]
    assert info["name"] == "memoquay" and info["version"] == version
    tools = rows[1]["result"]["tools"]
    assert {t["name"] for t in tools} == READ_ONLY | ({"memory_save"} if save else set())
    return rows[2:]


def data(response):
    assert not response["result"]["isError"], response
    return json.loads(response["result"]["content"][0]["text"])


def check(directory, version):
    wheel, = Path(directory).glob("*.whl")
    with zipfile.ZipFile(wheel) as files:
        metadata, = [name for name in files.namelist() if name.endswith(".dist-info/METADATA")]
        info = BytesParser().parsebytes(files.read(metadata))
        assert info["Name"] == "memoquay" and info["Version"] == version
        assert info["Requires-Python"] == ">=3.9" and not info["Requires-Dist"]
        assert all(name.startswith(f"memoquay-{version}.dist-info/") or
                   name.startswith(f"memoquay-{version}.data/scripts/") for name in files.namelist())
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        venv.create(root / "env", with_pip=True)
        windows = os.name == "nt"
        scripts = root / "env" / ("Scripts" if windows else "bin")
        python = scripts / ("python.exe" if windows else "python")
        binary = scripts / ("memoquay.exe" if windows else "memoquay")
        subprocess.run([python, "-m", "pip", "install", "--no-index", "--no-deps", wheel.resolve()],
                       check=True, timeout=90)
        assert subprocess.check_output([binary, "--version"], encoding="utf-8",
                                       timeout=20).strip() == f"MemoQuay {version}"
        home = root / "Temporary memory 资料"
        note = {"title": "发布规则", "content": "报价前核查库存", "project": "demo"}
        save = ("memory_save", note)
        search = ("memory_search", {"query": "库存", "project": "demo"})
        blocked, empty = session(binary, home, version, [save, search])
        assert blocked["error"]["code"] == -32602 and not data(empty)["items"]
        stored, = session(binary, home, version, [save], save=True)
        slug = data(stored)["slug"]
        found, read = session(binary, home, version, [
            search, ("memory_read", {"slug": slug})])
        assert data(found)["items"][0]["slug"] == slug
        assert data(read)["content"] == note["content"]
        other, = session(binary, root / "separate", version, [search])
        assert not data(other)["items"]
    print(f"{wheel.name} installed offline. Read-only, save, recall and isolation verified.")


if __name__ == "__main__":
    check(*sys.argv[1:])
