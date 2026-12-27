#!/usr/bin/env python3
"""把 CodeMirror 6 的核心拼成 ui/vendor/codemirror.js，供记事本用。

界面没有打包工具，而 CodeMirror 只发 ES 模块，所以在这里拼成一个普通脚本，挂到全局的 CodeMirror 上。
源码一字不改，只换掉首尾的 import / export。升级时改下面的版本号，再在 app/ 目录下跑一遍：

    python3 -I scripts/vendor-codemirror.py
"""
import base64, hashlib, io, json, re, tarfile, urllib.request
from pathlib import Path

# 按依赖先后排
PACKAGES = [
    ("@marijn/find-cluster-break", "1.0.4"),
    ("crelt", "1.0.7"),
    ("style-mod", "4.1.5"),
    ("w3c-keyname", "2.2.8"),
    ("@codemirror/state", "6.7.6"),
    ("@codemirror/view", "6.44.5"),
]
REGISTRY = "https://registry.npmjs.org/"
OUT = Path(__file__).resolve().parent.parent / "ui" / "vendor"


def get(url):
    return urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "curl/8"}), timeout=30).read()


def fetch(name, version):
    dist = json.loads(get(f"{REGISTRY}{name}/{version}"))["dist"]
    if not dist["tarball"].startswith(REGISTRY):
        raise SystemExit(f"{name}: 下载地址不在官方源上")
    data = get(dist["tarball"])
    algo, want = dist["integrity"].split("-", 1)
    if base64.b64encode(hashlib.new(algo, data).digest()).decode() != want:
        raise SystemExit(f"{name}: 校验值对不上")
    tar = tarfile.open(fileobj=io.BytesIO(data))
    read = lambda path: tar.extractfile("package/" + path).read().decode("utf-8")
    meta = json.loads(read("package.json"))
    entry = meta.get("module") or meta["main"]
    return read(entry.removeprefix("./")), read("LICENSE").strip()


def names(clause, sep):
    """{ a, b as c } → a, b: c（import）或 a, c: b（export）"""
    out = []
    for part in filter(None, (p.strip() for p in clause.split(","))):
        a, _, b = part.partition(" as ")
        out.append(a if not b else sep(a, b))
    return ", ".join(out)


def wrap(name, code):
    exported = []

    def imported(m):
        if m[1]:
            return f"const {{ {names(m[1], lambda a, b: f'{a}: {b}')} }} = modules['{m[3]}'];"
        return f"const {m[2]} = modules['{m[3]}'].default;"

    def declared(m):
        exported.append(f"default: {m[3]}" if m[1] else m[3])
        return f"{m[2]} {m[3]}"

    def listed(m):
        exported.append(names(m[1], lambda a, b: f"{b}: {a}"))
        return ""

    code = re.sub(r"^import (?:\{([^}]*)\}|(\w+)) from ['\"]([^'\"]+)['\"];?$", imported, code, flags=re.M)
    code = re.sub(r"^export (default )?(function|class|var|const|let) (\w+)", declared, code, flags=re.M)
    code = re.sub(r"^export \{([^}]*)\};?$", listed, code, flags=re.M)
    if re.search(r"^(import|export)\b", code, flags=re.M):
        raise SystemExit(f"{name}: 有没认出来的 import / export")
    return f"modules['{name}'] = (() => {{\n{code.strip()}\nreturn {{ {', '.join(exported)} }};\n}})();\n"


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    bodies, licenses = [], []
    for name, version in PACKAGES:
        code, license_text = fetch(name, version)
        bodies.append(f"// ---- {name} {version} ----\n{wrap(name, code)}")
        licenses.append(f"{name} {version}\n\n{license_text}\n")
        print(name, version, "ok")
    head = (
        "/*\n * CodeMirror 6 核心（MIT，许可见同目录的 codemirror.LICENSE.txt）\n"
        " * 由 scripts/vendor-codemirror.py 生成，别手改。\n"
        + "".join(f" *   {n} {v}\n" for n, v in PACKAGES) + " */\n"
    )
    script = (
        head + "(() => {\n'use strict';\nconst modules = {};\n\n" + "\n".join(bodies)
        + "\nglobalThis.CodeMirror = { ...modules['@codemirror/state'], ...modules['@codemirror/view'] };\n})();\n"
    )
    (OUT / "codemirror.js").write_text(script, encoding="utf-8")
    (OUT / "codemirror.LICENSE.txt").write_text(("\n" + "-" * 60 + "\n\n").join(licenses), encoding="utf-8")
    print(OUT / "codemirror.js", len(script) // 1024, "KB")


if __name__ == "__main__":
    main()
