"""Collect only the verified native Mac build from this checkout/run."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import re

root = Path(__file__).resolve().parents[2]
version = re.search(r'(?m)^version = "([0-9.]+)"', (root / 'src-tauri/Cargo.toml').read_text())[1]
sha = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip()
assert os.environ.get('GITHUB_SHA', sha) == sha, 'Source revision differs from this run'
notes = root / 'release/macos' / f'macos-v{version}.md'
assert notes.is_file(), 'Version-specific release notes are required'
builds = list((root / 'src-tauri/target/mac-builds').glob(f'Voconly-{version}.*'))
assert len(builds) == 1, 'Expected one freshly built Mac package'
build = builds[0]
app = build / 'image/Voconly Personal.app'
dmg = build / f'Voconly_{version}_aarch64.dmg'
subprocess.run(['codesign', '--verify', '--deep', '--strict', str(app)], check=True)
subprocess.run(['python3', 'release/macos/bundle.py', '--verify', str(app)], cwd=root, check=True)
subprocess.run(['hdiutil', 'verify', str(dmg)], check=True)
out = root / 'release-artifacts'
out.mkdir(exist_ok=False)
shutil.copy2(dmg, out / dmg.name)
archive = out / f'Voconly-Personal-{version}-macOS-arm64.zip'
subprocess.run(['ditto', '-c', '-k', '--sequesterRsrc', '--keepParent', str(app), str(archive)], check=True)
subprocess.run(['unzip', '-tq', str(archive)], check=True)
info = {
    'version': version, 'source_commit': sha, 'target': 'aarch64-apple-darwin',
    'minimum_macos': '15.0', 'signature': 'ad-hoc', 'notarized': False,
    'workflow_run': os.environ.get('GITHUB_RUN_ID'),
    'live_chatgpt_paste_verified': False,
}
(out / 'BUILDINFO.json').write_text(json.dumps(info, indent=2) + '\n')
files = sorted(out.iterdir())
(out / 'SHA256SUMS.txt').write_text(''.join(f'{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n' for p in files))
print(out)
