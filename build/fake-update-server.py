#!/usr/bin/env python3
"""M²L 虚假自更新服务器：模拟 GitHub Releases 列表接口和更新包下载。

用法：
    python build/fake-update-server.py --port 8765 --version 9.9.9
    MML_UPDATE_URL=http://<host>:8765/releases <launcher>
    # Windows: set MML_UPDATE_URL=http://<host>:8765/releases; then run the launcher
    # macOS / Linux: MML_UPDATE_URL=http://<host>:8765/releases <launcher-binary>

不传 --assets 时会在 target/temp/fake-update-assets 生成占位产物：
Linux 各架构的 AppImage / deb / rpm / flatpak / Arch 包，以及 macOS 的 .app.zip。
要测真实包，传入一个放了构建产物的目录即可（文件名沿用 release 的命名）。
"""

from __future__ import annotations

import argparse
import hashlib
import json
import socket
import sys
import zipfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import quote, unquote, urlsplit

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_ASSETS = REPO_ROOT / "target" / "temp" / "fake-update-assets"
MAC_BUNDLE = "ModernMinecraftLauncher.app"


def sha1_of(path: Path) -> str:
    """算产物文件本身的 SHA1（包校验用）。"""
    digest = hashlib.sha1()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def exe_sha1_of(path: Path) -> str:
    """算产物解压后可执行文件的 SHA1（界面「服务器最新版本 SHA1」）。"""
    lower = path.name.lower()
    if lower.endswith((".exe", ".appimage")):
        return sha1_of(path)
    if lower.endswith(".zip"):
        try:
            with zipfile.ZipFile(path) as archive:
                for info in archive.infolist():
                    if info.filename.endswith("/Contents/MacOS/mml-gui"):
                        digest = hashlib.sha1()
                        with archive.open(info) as stream:
                            for block in iter(lambda: stream.read(1024 * 1024), b""):
                                digest.update(block)
                        return digest.hexdigest()
        except (zipfile.BadZipFile, OSError):
            pass
    return ""


def write_text_asset(path: Path, text: str) -> None:
    """写一个占位产物（内容不重要，Linux 端只下载不执行）。"""
    path.write_bytes(text.encode("utf-8"))


def add_zip_file(archive: zipfile.ZipFile, name: str, data: bytes, mode: int) -> None:
    """写入带 Unix 权限位的 zip 条目，保留 .app 可执行文件的 755。"""
    info = zipfile.ZipInfo(name)
    info.create_system = 3
    info.external_attr = mode << 16
    archive.writestr(info, data)


def mac_script(version: str) -> str:
    """macOS 占位可执行文件：被拉起后在 HOME 写一行启动记录。"""
    return (
        "#!/bin/sh\n"
        f'acc_label="MML fake update {version}"\n'
        'log="$HOME/MML-fake-update-launched.log"\n'
        'echo "$acc_label started at $(date)" >> "$log"\n'
    )


def generate_demo_assets(root: Path, version: str) -> None:
    """生成 Linux 与 macOS 的占位更新产物。"""
    root.mkdir(parents=True, exist_ok=True)
    for arch in ("x64", "arm64"):
        base = f"mml-linux-{arch}-{version}"
        for suffix in (".AppImage", ".deb", ".rpm", ".flatpak"):
            write_text_asset(root / (base + suffix), f"MML fake Linux package {base}{suffix}\n")
    write_text_asset(
        root / f"mml-arch-x64-{version}.pkg.tar.zst", "MML fake Arch package\n"
    )

    info = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" '
        '"http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n'
        '<plist version="1.0"><dict>\n'
        '<key>CFBundleExecutable</key><string>ModernMinecraftLauncher</string>\n'
        '<key>CFBundleIdentifier</key><string>com.coloryr.mml.fake</string>\n'
        '<key>CFBundleName</key><string>ModernMinecraftLauncher</string>\n'
        '<key>CFBundlePackageType</key><string>APPL</string>\n'
        '<key>CFBundleShortVersionString</key><string>' + version + '</string>\n'
        '</dict></plist>\n'
    )
    script = mac_script(version)
    for arch in ("x64", "arm64"):
        out = root / f"mml-macos-{arch}-{version}.app.zip"
        with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as archive:
            add_zip_file(archive, f"{MAC_BUNDLE}/Contents/Info.plist", info.encode("utf-8"), 0o100644)
            for exe in ("ModernMinecraftLauncher", "mml-gui"):
                add_zip_file(
                    archive,
                    f"{MAC_BUNDLE}/Contents/MacOS/{exe}",
                    script.encode("utf-8"),
                    0o100755,
                )


def split_version(value: str) -> str:
    return value.strip().lstrip("vV") or "9.9.9"


def port_argument(value: str) -> int:
    port = int(value)
    if not 0 <= port <= 65535:
        raise argparse.ArgumentTypeError("port must be 0-65535")
    return port


def local_ip() -> str:
    try:
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sock:
            sock.connect(("8.8.8.8", 80))
            return sock.getsockname()[0]
    except OSError:
        return "127.0.0.1"


def make_handler(assets: list[Path], version: str, notes: str, base_url: str | None):
    asset_map = {path.name: path for path in assets}

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, fmt, *args):
            sys.stdout.write("  " + fmt % args + "\n")
            sys.stdout.flush()

        def do_HEAD(self):
            self.respond(head_only=True)

        def do_GET(self):
            self.respond()

        def respond(self, head_only: bool = False):
            path = urlsplit(self.path).path
            if path in ("/releases", "/releases/"):
                # GitHub 的 releases 接口返回数组，客户端按数组反序列化
                self.send_json([self.release_payload()], head_only)
                return
            prefix = "/assets/"
            if path.startswith(prefix):
                name = unquote(path[len(prefix):])
                target = asset_map.get(name)
                if target is None:
                    self.send_error(404, "asset not found")
                    return
                self.send_file(target, head_only)
                return
            if path in ("/", "/index.html"):
                text = (
                    "M2L fake update server\n"
                    f"release: {self.release_url()}\n"
                    f"assets: {len(assets)}\n"
                ).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "text/plain; charset=utf-8")
                self.send_header("Content-Length", str(len(text)))
                self.end_headers()
                if not head_only:
                    self.wfile.write(text)
                return
            self.send_error(404, "not found")

        def base(self) -> str:
            if base_url:
                return base_url.rstrip("/")
            host = self.headers.get("Host") or f"127.0.0.1:{self.server.server_port}"
            return f"http://{host}"

        def release_url(self) -> str:
            return f"{self.base()}/releases"

        def release_payload(self) -> dict:
            payload_assets = []
            for path in assets:
                payload_assets.append(
                    {
                        "name": path.name,
                        "size": path.stat().st_size,
                        "browser_download_url": f"{self.base()}/assets/{quote(path.name)}",
                        "sha1": sha1_of(path),
                        "exe_sha1": exe_sha1_of(path),
                        "content_type": "application/octet-stream",
                        "state": "uploaded",
                    }
                )
            return {
                "tag_name": f"v{version}",
                "name": f"fake {version}",
                "draft": False,
                "prerelease": False,
                "body": notes,
                "assets": payload_assets,
            }

        def send_json(self, payload: dict, head_only: bool) -> None:
            body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            if not head_only:
                self.wfile.write(body)

        def send_file(self, target: Path, head_only: bool) -> None:
            data = target.read_bytes()
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            if not head_only:
                self.wfile.write(data)

    return Handler


def main() -> None:
    parser = argparse.ArgumentParser(description="M²L 虚假自更新服务器")
    parser.add_argument("--host", default="0.0.0.0", help="监听地址，默认 0.0.0.0")
    parser.add_argument("--port", type=port_argument, default=8765)
    parser.add_argument("--version", default="9.9.9", help="发布版本，必须高于客户端版本")
    parser.add_argument("--assets", type=Path, default=None, help="要提供的产物目录")
    parser.add_argument("--base-url", default=None, help="写进 JSON 的下载地址前缀")
    parser.add_argument("--notes", default="M²L 虚假更新服务器，用于本地自更新测试。")
    args = parser.parse_args()

    version = split_version(args.version)
    if args.assets is None:
        asset_dir = DEFAULT_ASSETS
        generate_demo_assets(asset_dir, version)
        print(f"已生成占位更新包：{asset_dir}")
    else:
        asset_dir = args.assets.expanduser().resolve()
        if not asset_dir.is_dir():
            sys.exit(f"产物目录不存在：{asset_dir}")
    assets = sorted(path for path in asset_dir.iterdir() if path.is_file())
    if not assets:
        sys.exit(f"产物目录为空：{asset_dir}")

    handler = make_handler(assets, version, args.notes, args.base_url)
    server = ThreadingHTTPServer((args.host, args.port), handler)
    port = server.server_port
    host = "127.0.0.1" if args.host in ("0.0.0.0", "::") else args.host
    lan = local_ip()
    release_url = args.base_url.rstrip("/") + "/releases" if args.base_url else f"http://{host}:{port}/releases"
    lan_url = args.base_url.rstrip("/") + "/releases" if args.base_url else f"http://{lan}:{port}/releases"
    print(f"虚假更新服务器已启动：{release_url}")
    print(f"局域网 / 跨系统地址：{lan_url}")
    print(f"版本：{version}，产物 {len(assets)} 个，目录 {asset_dir}")
    print(f"客户端设置：MML_UPDATE_URL={lan_url}")
    print("Ctrl+C 停止")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\n已停止")


if __name__ == "__main__":
    main()
