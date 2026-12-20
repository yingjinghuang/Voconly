"""Assemble and check the self-contained Apple Silicon development bundle."""
import argparse
import hashlib
import json
from pathlib import Path
import plistlib
import re
import shutil
import struct

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / 'src-tauri'
MAC = json.loads((SRC / 'tauri.macos.conf.json').read_text())
VERSION = re.search(r'(?m)^version = "(\d+\.\d+\.\d+)"$', (SRC / 'Cargo.toml').read_text())[1]
NAME = MAC['productName']
EXEC = 'voconly-tauri'
VAD = 'resources/models/silero_vad_v6.2.1_16k.onnx'
MINIMUM = MAC['bundle']['macOS']['minimumSystemVersion']


def require(condition, detail):
    if not condition:
        raise SystemExit(detail)


def check_macho(binary):
    buf = binary.read_bytes()
    magic, cpu, _, kind, count, size, _, _ = struct.unpack_from('<8I', buf)
    require((magic, cpu, kind) == (0xfeedfacf, 0x100000c, 2), 'Expected an arm64 macOS executable')
    offset = 32
    system = set()
    minimum = None
    signed = False
    for _ in range(count):
        cmd, length = struct.unpack_from('<II', buf, offset)
        require(8 <= length <= size and offset + length <= size + 32, 'Invalid load command')
        if cmd == 0x32:
            platform, target = struct.unpack_from('<II', buf, offset + 8)
            require(platform == 1, 'Expected macOS')
            minimum = f'{target >> 16}.{(target >> 8) & 255}'
        if cmd == 0x1d:
            signed = True
        if cmd in (0xc, 0x80000018, 0x8000001f, 0x80000023):
            start = offset + struct.unpack_from('<I', buf, offset + 8)[0]
            dep = buf[start:offset+length].split(b'\0')[0].decode()
            require(dep.startswith(('/System/Library/', '/usr/lib/')), f'Unbundled dependency {dep}')
            system.add(dep)
        offset += length
    require(minimum == MINIMUM, f'Unexpected macOS deployment target {minimum}')
    require(any('/WebKit.framework/' in x for x in system), 'Missing WebKit')
    require(MAC['identifier'].encode() in buf, 'Missing macOS Tauri identifier')
    require(binary.stat().st_mode & 0o111, 'Missing executable bit')
    print(f'arm64, macOS {minimum}+, {len(system)} system dependencies')
    return signed


def assemble(dest, binary):
    check_macho(binary)
    require(not dest.exists(), f'Bundle already exists at {dest}')
    contents = dest / 'Contents'
    (contents / 'MacOS').mkdir(parents=True)
    (contents / 'Resources' / VAD).parent.mkdir(parents=True)
    shutil.copy2(binary, contents / 'MacOS' / EXEC)
    for source, rel in [(SRC / VAD, VAD), (SRC / 'icons/icon.icns', 'icon.icns'), (ROOT / 'LICENSE', 'LICENSE.txt')]:
        shutil.copyfile(source, contents / 'Resources' / rel)
    info = plistlib.loads((SRC / 'Info.plist').read_bytes())
    info.update(CFBundleName=NAME, CFBundleDisplayName=NAME, CFBundleIdentifier=MAC['identifier'],
                CFBundleExecutable=EXEC, CFBundleVersion=VERSION, CFBundleShortVersionString=VERSION,
                CFBundlePackageType='APPL', CFBundleInfoDictionaryVersion='6.0', CFBundleIconFile='icon.icns',
                CFBundleDevelopmentRegion='en', NSHighResolutionCapable=True, NSPrincipalClass='NSApplication',
                LSMinimumSystemVersion=MINIMUM, LSApplicationCategoryType='public.app-category.productivity')
    (contents / 'Info.plist').write_bytes(plistlib.dumps(info))


def verify(dest):
    contents = dest / 'Contents'
    info = plistlib.loads((contents / 'Info.plist').read_bytes())
    require(info['CFBundleIdentifier'] == MAC['identifier'] and info['CFBundleVersion'] == VERSION, 'Wrong app identity')
    require(info['LSMinimumSystemVersion'] == MINIMUM and info['NSMicrophoneUsageDescription'], 'Invalid Info.plist')
    require(check_macho(contents / 'MacOS' / info['CFBundleExecutable']), 'Missing code signature')
    seal = plistlib.loads((contents / '_CodeSignature/CodeResources').read_bytes())
    for name in ['Resources/' + VAD, 'Resources/icon.icns', 'Resources/LICENSE.txt']:
        data = (contents / name).read_bytes()
        require(hashlib.sha256(data).digest() == seal['files2'][name]['hash2'], f'Bad resource seal for {name}')
    require((contents / 'Resources' / VAD).read_bytes() == (SRC / VAD).read_bytes(), 'VAD differs from source')
    print(f'{NAME} {VERSION} resource seal verified')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument('--binary', type=Path)
    action.add_argument('--verify', action='store_true')
    parser.add_argument('bundle', type=Path)
    args = parser.parse_args()
    if args.verify:
        verify(args.bundle)
    else:
        assemble(args.bundle, args.binary)
