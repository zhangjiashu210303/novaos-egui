#!/usr/bin/env python3
"""Generate the import libraries a Rust `std` PE needs, from the linker's own
undefined-symbol list.

NovaOS resolves PE imports *by function name* against its Win32 shim, so the
DLL name in an import entry is irrelevant; all we need is a .lib that defines
every symbol rustc references. We bootstrap with empty stubs, then iterate:
link -> collect `undefined symbol: X` -> add X to a .def -> regenerate.

Usage:  python3 tools/gen_import_libs.py [--max-rounds 12]
"""
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LIBS = os.path.join(ROOT, "libs")
REQUIRED = ["kernel32", "ntdll", "userenv", "ws2_32", "dbghelp", "advapi32",
            "ole32", "shell32", "bcrypt", "api-ms-win-core-synch-l1-2-0"]


def write_def(name, symbols):
    path = os.path.join(LIBS, name + ".def")
    with open(path, "w") as f:
        f.write("LIBRARY %s.dll\nEXPORTS\n" % name.replace("-", "_"))
        for s in sorted(symbols):
            f.write("    %s\n" % s)
    return path


def make_lib(name, symbols):
    d = write_def(name, symbols)
    out = os.path.join(LIBS, name + ".lib")
    r = subprocess.run(["llvm-dlltool", "-m", "i386:x86-64", "-d", d, "-l", out],
                       capture_output=True, text=True)
    if r.returncode != 0:
        print(r.stderr, file=sys.stderr)
    return out


def build():
    r = subprocess.run(["cargo", "build", "--release"], cwd=ROOT,
                       capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr


def main():
    os.makedirs(LIBS, exist_ok=True)
    rounds = 12
    if "--max-rounds" in sys.argv:
        rounds = int(sys.argv[sys.argv.index("--max-rounds") + 1])

    syms = {name: {"Dummy_%s" % name.replace("-", "_")} for name in REQUIRED}
    for name in REQUIRED:
        make_lib(name, syms[name])

    for i in range(rounds):
        rc, out = build()
        if rc == 0:
            print("linked OK after %d round(s)" % i)
            return 0
        missing = set()
        for m in re.finditer(r"undefined symbol: (?:__declspec\(dllimport\) )?(\S+)", out):
            s = m.group(1)
            if s.startswith("__imp_"):
                s = s[len("__imp_"):]
            if s.startswith("__IMPORT_DESCRIPTOR") or s.startswith("__declspec"):
                continue
            missing.add(s)
        # "could not open" handled by the empty stubs above
        if not missing:
            print(out[-4000:])
            return 1
        targets = {name: set(syms[name]) for name in REQUIRED}
        targets["kernel32"] |= missing
        for name in REQUIRED:
            syms[name] = targets[name]
            make_lib(name, syms[name])
        print("round %d: +%d symbols (total %d)" % (i + 1, len(missing),
                                                    sum(len(v) for v in syms.values())))
    print("gave up after %d rounds" % rounds)
    return 1


if __name__ == "__main__":
    sys.exit(main())
