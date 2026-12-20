#!/usr/bin/env python3
"""Agent-friendly CarInsight setup. No network or hardware on the default path."""

import argparse
import asyncio
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import urllib.request
import webbrowser

ROOT = Path(__file__).resolve().parent
LOCAL = ROOT / ".local"
CATALOG = ROOT / "crates/car-core/src/presets.json"
DEMO = "DEM00000000000000"


def emit(value):
    print(json.dumps(value, ensure_ascii=False, indent=2))


def read(path):
    return json.loads(Path(path).read_bytes())


def save(path, value):
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    path.write_text(
        json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    return path


def native(example, *args):
    subprocess.run(
        [
            str(ROOT / "scripts/cargo"),
            "run",
            "--locked",
            "-q",
            "-p",
            "car-core",
            "--example",
            example,
            "--",
            *map(str, args),
        ],
        cwd=ROOT,
        check=True,
    )


def vin(path):
    if not path:
        return DEMO
    s = path.read_text().strip().upper()
    if not re.fullmatch("[A-HJ-NPR-Z0-9]{17}", s):
        raise ValueError("VIN file needs 17 characters without I, O or Q")
    return s


def demo(open_browser):
    html = (ROOT / "toolkit/studio.html").read_text(encoding="utf-8")
    payload = json.dumps(
        read(CATALOG), ensure_ascii=False, separators=(",", ":")
    ).replace("<", "\\u003c")
    output = LOCAL / "studio.html"
    output.write_text(html.replace("__CATALOG__", payload), encoding="utf-8")
    emit(
        dict(
            studio=output.as_uri(),
            layout_count=len(read(CATALOG)["pages"]),
            source="simulated",
            network=False,
        )
    )
    if open_browser:
        webbrowser.open(output.as_uri())


def doctor():
    cfg = {}
    if (ROOT / ".env").exists():
        cfg = dict(
            line.split("=", 1)
            for line in (ROOT / ".env").read_text().splitlines()
            if "=" in line and not line.startswith("#")
        )

    def configured(k):
        return bool(os.environ.get(k, cfg.get(k, "")))

    emit(
        dict(
            system=platform.system(),
            python=platform.python_version(),
            offline_demo=(ROOT / "demo.html").exists(),
            tools={
                k: bool(shutil.which(k))
                for k in [
                    "cargo",
                    "rustup",
                    "xcodebuild",
                    "xcrun",
                    "wrangler",
                    "worker-build",
                ]
            },
            configured={
                k: configured(k)
                for k in [
                    "CARINSIGHT_IOS_TEAM",
                    "IOS_PROFILE",
                    "IOS_BUNDLE_ID",
                    "IOS_DEVICE",
                    "CARINSIGHT_SERVER",
                    "CARINSIGHT_APP_TOKEN",
                ]
            },
            next="Open demo.html or run python3 toolkit.py demo --open. Hardware is never probed by doctor.",
        )
    )


def design(a):
    import copy

    profile = read(a.profile)
    catalog = read(CATALOG)
    pages = {p["id"]: p for p in catalog["pages"]}
    available = {s["id"]: s.get("unit", "") for s in profile["signals"]}
    bindings = json.loads(a.bindings)
    if not isinstance(bindings, dict) or not all(
        k in catalog["units"] and isinstance(v, str) and v for k, v in bindings.items()
    ):
        raise ValueError("Use a JSON mapping of preset roles to signal IDs")

    def missing(p):
        ids = {k for tile in p["tiles"] for k in tile["signals"]}
        aliases = {
            "volts": "V",
            "amps": "A",
            "amperes": "A",
            "kilometers": "km",
            "percent": "%",
            "celsius": "°C",
            "liters": "L",
            "kilopascal": "kPa",
        }
        return sorted(
            k
            for k in ids
            if aliases.get(
                available.get(bindings.get(k, k)), available.get(bindings.get(k, k))
            )
            != catalog["units"][k]
        )

    if not a.page and not a.fragment:
        emit(
            {
                "themes": list(catalog["themes"]),
                "pages": {
                    name: {"needs_or_wrong_unit": missing(p)}
                    for name, p in pages.items()
                },
            }
        )
        return
    if a.fragment:
        fragment = read(a.fragment)
        if not all(w.get("type") == "draw" for w in fragment["widgets"]):
            raise ValueError("Expected a Studio dashboard fragment")
        ids = {
            sig
            for w in fragment["widgets"]
            for sig in [w["signal"], *w.get("series", [])]
        }
        unavailable = missing({"tiles": [{"signals": list(ids)}]})
        if unavailable or bindings or a.theme:
            raise ValueError(
                f"Use --page for themes or bindings. Missing or incompatible signals: {unavailable}"
            )
        profile.update(widgets=fragment["widgets"], grid=fragment["grid"])
    else:
        if a.page not in pages:
            raise ValueError(
                "Unknown page. Run design without --page for available IDs."
            )
        p = copy.deepcopy(pages[a.page])
        if missing(p):
            raise ValueError(
                "Missing or incompatible signals: " + ", ".join(missing(p))
            )
        colors = catalog["themes"][a.theme or p["theme"]]

        def expand(v):
            if isinstance(v, dict):
                return {k: expand(t) for k, t in v.items()}
            if isinstance(v, list):
                return [expand(t) for t in v]
            if isinstance(v, str) and v.startswith("#@"):
                return colors[v[2:]]
            if isinstance(v, str) and v.startswith("$"):
                return bindings.get(v[1:], v[1:])
            return v

        widgets = []
        cells = []
        for tile in p["tiles"]:
            x, y, w, h = tile.pop("cell")
            ids = [bindings.get(k, k) for k in tile.pop("signals")]
            if len(set(ids)) != len(ids):
                raise ValueError("Duplicate signal binding")
            cells.append(dict(widget=tile["id"], x=x, y=y, w=w, h=h))
            widgets.append(dict(expand(tile), signal=ids[0], series=ids[1:]))
        profile.update(
            widgets=widgets,
            grid=dict(columns=2, pages=[dict(title=p["title"], cells=cells)]),
        )
    profile["min_app"] = max(profile["min_app"], 3)
    if a.vin_file:
        profile["match"] = {"vins": [vin(a.vin_file)]}
        profile["id"] = (
            "local-" + hashlib.sha256(vin(a.vin_file).encode()).hexdigest()[:12]
        )
    if a.output.resolve() == a.profile.resolve():
        raise ValueError("Choose a separate output file")
    save(a.output, profile)
    emit(
        dict(
            draft=str(a.output),
            title=profile["grid"]["pages"][0]["title"],
            widgets=len(profile["widgets"]),
            demo=DEMO in profile["match"]["vins"],
            next=f'python3 toolkit.py check "{a.output}"',
        )
    )


def obdb(a):
    if a.repo:
        if not re.fullmatch("[a-zA-Z0-9][a-zA-Z0-9_-]{1,95}", a.repo):
            raise ValueError("Expected make-model repository slug such as Ford-Ranger")
        source = LOCAL / a.repo / "signalsets/v3/default.json"
        url = f"https://raw.githubusercontent.com/OBDb/{a.repo}/main/signalsets/v3/default.json"
        with urllib.request.urlopen(url, timeout=20) as response:
            data = response.read(5000001)
        if len(data) > 5000000 or "commands" not in json.loads(data):
            raise ValueError("Invalid or oversized signalset")
        source.parent.mkdir(parents=True, exist_ok=True)
        source.write_bytes(data)
    else:
        source = a.file.resolve()
    # Import locally without placing the VIN in a child process command line.
    import runpy

    convert = runpy.run_path(str(ROOT / "scripts/obdb-to-profile.py"))["run"]
    out = LOCAL / "vehicle.json"
    report = LOCAL / "import-report.json"
    convert(
        argparse.Namespace(
            input=source,
            output=out,
            report=report,
            vin=vin(a.vin_file),
            compact=False,
            overlay=None,
        )
    )
    data = read(report)
    emit(
        dict(
            imported=len(data["imported"]),
            skipped=len(data["skipped"]),
            warnings=len(data["warnings"]),
            signals=[s["id"] for s in read(out)["signals"]],
            active=["rpm", "speed"],
            next="Review .local/import-report.json and vehicle fit before enabling any imported PID.",
        )
    )


def adapter(a):
    if a.capture:
        data = read(a.capture)
    elif a.scan or a.probe:
        data = asyncio.run(ble(a))
        if a.scan:
            return
    else:
        data = {
            "ATI": "ELM327 demo",
            "ATRV": "13.4V",
            "0100": "7E8 06 41 00 BE 3E B8 13",
            "010C0D": "41 0C 20 D0 0D 32",
        }

    def message(k):
        return re.sub(r"\s+", "", data.get(k, "")).upper()

    mask = re.search(r"4100([A-F0-9]{8})", message("0100"))
    bits = int(mask[1], 16) if mask else 0
    pair = re.search(r"410C([A-F0-9]{4})(?:41)?0D([A-F0-9]{2})", message("010C0D"))
    volts = re.search(r"([0-9]+(?:\.[0-9]+)?)V", message("ATRV"))
    ati = message("ATI").replace("ATI", "").replace(">", "")
    emit(
        dict(
            source="hardware"
            if a.probe
            else "capture"
            if a.capture
            else "synthetic demo",
            adapter_reply=bool(ati and ati not in ["?", "ERROR", "NODATA"]),
            volts=float(volts[1]) if volts else None,
            engine_reply=bool(mask),
            supported_mode01=[f"{i:02X}" for i in range(1, 33) if bits & 1 << (32 - i)],
            batch={"rpm": int(pair[1], 16) / 4, "km_h": int(pair[2], 16)}
            if pair
            else None,
            note="Positive replies only. A missing or split response is inconclusive. No VIN requested.",
        )
    )


async def ble(a):
    try:
        from bleak import BleakClient, BleakScanner
    except ImportError:
        raise ValueError("Optional BLE command requires Bleak. See README.")
    devices = await BleakScanner.discover(timeout=6)
    if a.scan:
        emit(
            [
                dict(name=d.name, address=d.address)
                for d in devices
                if d.name and d.name.startswith(a.prefix)
            ]
        )
        return
    target = next(
        (
            d
            for d in devices
            if d.address.lower() == a.probe.lower()
            and d.name
            and d.name.startswith(a.prefix)
        ),
        None,
    )
    if target is None:
        raise ValueError(
            "Selected adapter not found. Verify the name prefix and rescan."
        )

    def short(s):
        return s.lower().split("-")[0].removeprefix("0000")

    async with BleakClient(target, timeout=12) as client:
        service = next(
            (s for s in client.services if short(s.uuid) == short(a.service)), None
        )
        if not service:
            raise ValueError("Wrong service. Verify the BLE profile.")
        chars = {short(c.uuid): c for c in service.characteristics}
        rx, tx = chars.get(short(a.notify)), chars.get(short(a.write))
        if (
            not rx
            or not tx
            or "notify" not in rx.properties
            or "write" not in tx.properties
        ):
            raise ValueError("Expected notify and write-with-response characteristics")
        queue = asyncio.Queue()
        await client.start_notify(rx, lambda _, b: queue.put_nowait(bytes(b)))
        answers = {}

        async def exchange(command):
            await client.write_gatt_char(tx, (command + "\r").encode(), response=True)
            buf = bytearray()
            while b">" not in buf and len(buf) < 4096:
                buf.extend(await queue.get())
            if b">" not in buf:
                raise ValueError("Oversize reply")
            return buf.decode("ascii", "replace")

        for cmd in ["ATI", "ATRV", "0100", "010C0D"]:
            try:
                answers[cmd] = await asyncio.wait_for(exchange(cmd), 8)
            except asyncio.TimeoutError:
                break
        return answers


def main():
    os.umask(0o077)
    LOCAL.mkdir(exist_ok=True)
    parser = argparse.ArgumentParser(description=__doc__)
    cli = parser.add_subparsers(dest="command")
    demo_cmd = cli.add_parser("demo")
    demo_cmd.add_argument("--open", action="store_true")
    cli.add_parser("doctor")
    a = cli.add_parser("adapter")
    g = a.add_mutually_exclusive_group()
    g.add_argument("--scan", action="store_true")
    g.add_argument("--probe", metavar="ADDRESS")
    g.add_argument("--capture", type=Path)
    for k, v in [
        ("prefix", "NEXAS"),
        ("service", "FFF0"),
        ("notify", "FFF1"),
        ("write", "FFF2"),
    ]:
        a.add_argument("--" + k, default=v)
    o = cli.add_parser("obdb")
    g = o.add_mutually_exclusive_group(required=True)
    g.add_argument("--repo")
    g.add_argument("--file", type=Path)
    o.add_argument("--vin-file", type=Path)
    d = cli.add_parser("design")
    d.add_argument("--profile", type=Path, default=ROOT / "profiles/starter.json")
    g = d.add_mutually_exclusive_group()
    g.add_argument("--page")
    g.add_argument("--fragment", type=Path)
    d.add_argument("--bindings", default="{}")
    d.add_argument("--theme")
    d.add_argument("--vin-file", type=Path)
    d.add_argument("--output", type=Path, default=LOCAL / "dashboard.json")
    c = cli.add_parser("check")
    c.add_argument("profile", type=Path)
    for action in ["build", "install"]:
        cli.add_parser(action).add_argument("--profile", type=Path)
    a = parser.parse_args()
    if a.command == "doctor":
        doctor()
    elif a.command == "adapter":
        adapter(a)
    elif a.command == "obdb":
        obdb(a)
    elif a.command == "design":
        design(a)
    elif a.command == "check":
        native("profile-check", a.profile.resolve())
        for w, h in [(320, 700), (390, 780)]:
            f = LOCAL / f"layout-{w}.json"
            with f.open("w") as out:
                subprocess.run(
                    [
                        str(ROOT / "scripts/cargo"),
                        "run",
                        "--locked",
                        "-q",
                        "-p",
                        "car-core",
                        "--example",
                        "profile-layout",
                        "--",
                        str(a.profile.resolve()),
                        str(w),
                        str(h),
                        "3",
                    ],
                    cwd=ROOT,
                    stdout=out,
                    check=True,
                )
            r = read(f)
            emit(
                dict(width=w, warnings=r["warnings"], errors=r["errors"], report=str(f))
            )
    elif a.command in ["build", "install"]:
        if platform.system() != "Darwin":
            raise ValueError("The iPhone build requires macOS and Xcode")
        os.environ["IPHONEOS_DEPLOYMENT_TARGET"] = "17.0"
        if a.profile:
            profile = a.profile.resolve()
            native("profile-check", profile)
            os.environ["CARINSIGHT_STARTER_PROFILE"] = str(profile)
        cmd = (
            ["scripts/install-ios.sh"]
            if a.command == "install"
            else [
                "scripts/cargo",
                "build",
                "--locked",
                "-p",
                "car-app",
                "--release",
                "--target",
                "aarch64-apple-ios",
            ]
        )
        subprocess.run(cmd, cwd=ROOT, check=True)
    else:
        demo(getattr(a, "open", False))


if __name__ == "__main__":
    try:
        main()
    except (
        OSError,
        ValueError,
        KeyError,
        TypeError,
        subprocess.CalledProcessError,
    ) as error:
        sys.exit(f"CarInsight: {error}")
