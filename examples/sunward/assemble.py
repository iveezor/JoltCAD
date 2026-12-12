"""Rebuild an editable copy of Sunward Reach with Python 3.11+."""
import argparse
from pathlib import Path
from tempfile import TemporaryDirectory
import shutil
import subprocess
import sys

LAYERS = ('peaks', 'isles', 'groves', 'flotilla', 'realm', 'palace')
SOURCE = Path(__file__).resolve().parent

def rebuild(output, layers=None):
    if output.exists() or layers and layers.exists():
        raise FileExistsError('Choose unused output names.')
    with TemporaryDirectory() as scratch:
        root = Path(scratch)
        for name in ('wilds.py', 'realm.py', 'palace.py'):
            shutil.copyfile(SOURCE / name, root / name)
            subprocess.run([sys.executable, name], cwd=root, check=True)
        chunks = [(root / (p+'.forge')).read_text() for p in LAYERS]
        with output.open('x') as target:
            target.write('// SUNWARD REACH  /  Tesseralto 0.3.0  /  Z up, metres\n')
            target.write('\n'.join(chunks))
        if layers:
            layers.mkdir()
            for layer in LAYERS:
                shutil.copyfile(root / (layer+'.forge'), layers / (layer+'.forge'))
    print(f'{output}  {output.stat().st_size:,} bytes')

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path, help='New .forge file')
    parser.add_argument('--layers', type=Path, help='New directory for the six individual scenes')
    args = parser.parse_args()
    rebuild(args.output, args.layers)
