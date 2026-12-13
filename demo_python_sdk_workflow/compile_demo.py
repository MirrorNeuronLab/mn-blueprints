"""Compile the Python-authored incident workflow and copy its runnable source package."""

import argparse
from pathlib import Path
import shutil

from mn_sdk.blueprints import compile_blueprint, read_blueprint


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output_dir", type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parent
    compile_blueprint(read_blueprint(root))
    shutil.copytree(
        root, args.output_dir, ignore=shutil.ignore_patterns("__pycache__", "*.pyc")
    )
    print(args.output_dir)


if __name__ == "__main__":
    main()
