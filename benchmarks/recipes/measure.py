"""Count the exact command batches after the Rust driver verifies each pair."""
from pathlib import Path
import subprocess
import tempfile

import tiktoken


HERE = Path(__file__).resolve().parent
RELEASE = HERE.parents[1] / "target/release"


def main():
    with tempfile.TemporaryDirectory() as tmp:
        driver = Path(tmp) / "compare"
        # Cargo layouts vary by version.
        deps = [RELEASE / "deps", *RELEASE.glob("build/*/*/out")]
        subprocess.run([
            "rustc", "--edition=2024", "-O", HERE / "compare.rs",
            *(f"-Ldependency={path}" for path in deps),
            "--extern", f"joltcad={RELEASE / 'libjoltcad.rlib'}", "-o", driver,
        ], check=True)
        lines = subprocess.check_output([driver], text=True).splitlines()

    encoding = tiktoken.get_encoding("o200k_base")
    print("Case\tForm\tCommands\tUTF-8 bytes\to200k_base tokens")
    for line in lines:
        case, recipe, native = line.split("\t")
        for form, code in (("recipe", recipe), ("native", native)):
            print(case, form, code.count(";") + 1, len(code.encode()),
                  len(encoding.encode(code)), sep="\t")


if __name__ == "__main__":
    main()
