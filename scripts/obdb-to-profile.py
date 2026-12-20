#!/usr/bin/env python3
"""Convert a local OBDb v3 signalset into a CarInsight schema-1 draft. No network or adapter access."""

import argparse
import hashlib
import json
import math
import re
import sys
from pathlib import Path


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def request(command):
    require(len(command) == 1, "expected one service")
    service = next(iter(command))
    if service in ("01", "09"):
        require(re.fullmatch("[0-9A-F]{2}", command[service]), "invalid PID")
        return {"svc": service, "pid": command[service]}
    require(service == "22", f"unsupported service {service}")
    require(re.fullmatch("[0-9A-F]{4}", command["22"]), "invalid DID")
    return {"svc": "22", "did": command["22"]}


def convert(cmd, signal):
    require("filter" not in cmd, "vehicle filter requires manual review")
    require("dout" not in cmd, "extra request data unsupported")
    req = request(cmd["cmd"])
    hdr = cmd.get("hdr", "7E0" if req["svc"] in ("01", "09") else "")
    require(
        re.fullmatch("7[0-9A-F]{2}", hdr) and int(hdr, 16) <= 0x7F7,
        "unsupported CAN header",
    )
    require(
        cmd.get("rax", f"{int(hdr, 16) + 8:03X}") == f"{int(hdr, 16) + 8:03X}",
        "nonstandard response address",
    )
    if req["svc"] == "22":
        req["hdr"] = hdr
    else:
        require(hdr == "7E0", "Mode 01/09 requires PCM")
    fmt = signal["fmt"]
    unknown = set(fmt) - {
        "bix",
        "len",
        "mul",
        "div",
        "add",
        "sign",
        "unit",
        "nullmax",
        "min",
        "max",
        "map",
    }
    require(not unknown, f"unsupported fmt keys {sorted(unknown)}")
    dec = {"bix": fmt.get("bix", 0), "len": fmt["len"]}
    require(
        type(dec["bix"]) is int
        and dec["bix"] >= 0
        and type(dec["len"]) is int
        and 1 <= dec["len"] <= 64
        and dec["bix"] + dec["len"] <= 4095 * 8,
        "invalid bit range",
    )
    for key in ("mul", "div", "add"):
        if key in fmt:
            value = fmt[key]
            require(
                type(value) in (float, int) and math.isfinite(value), f"invalid {key}"
            )
            dec[key] = value
    require(dec.get("div") != 0, "zero divisor")
    require(type(fmt.get("sign", False)) is bool, "unknown sign encoding")
    if fmt.get("sign"):
        dec["signed"] = True
    if "nullmax" in fmt:
        require(dec.get("mul", 1) / dec.get("div", 1) > 0, "invalid nullmax scale")
        dec["null_above"] = math.ceil(
            (fmt["nullmax"] - dec.get("add", 0)) * dec.get("div", 1) / dec.get("mul", 1)
        )
    sid = signal["id"]
    require(isinstance(sid, str) and sid, "missing signal id")
    raw = {
        "id": sid,
        "req": req,
        "dec": dec,
        "rate": "slow" if cmd.get("freq", 1) > 1 else "row",
    }
    for key in ("name", "path", "description", "suggestedMetric"):
        if key in signal:
            raw[key] = signal[key]
    bounds = {key: fmt[key] for key in ("min", "max") if key in fmt}
    if bounds:
        raw["range"] = bounds
    if "unit" in fmt:
        raw["unit"] = fmt["unit"]
    if "map" not in fmt:
        return [raw]
    require(
        fmt["map"]
        and all(k.isdecimal() and int(k) < 2 ** dec["len"] for k in fmt["map"]),
        "map outside bit range",
    )

    return [
        raw,
        {
            "id": sid + "_LABEL",
            "calc": "lookup",
            "args": [raw["id"]],
            "table": {
                k: str(v.get("description") or v["value"])
                for k, v in fmt["map"].items()
            },
        },
    ]


def draft(vin, source):
    # Keep imported DIDs dormant until an operator explicitly selects them.
    signals = {}
    for sid, pid, bits, unit in [("rpm", "0C", 16, "rpm"), ("speed", "0D", 8, "km/h")]:
        dec = {"bix": 0, "len": bits}
        if sid == "rpm":
            dec["div"] = 4
        signals[sid] = {
            "id": sid,
            "req": {"svc": "01", "pid": pid},
            "dec": dec,
            "rate": "row",
            "unit": unit,
        }
    return {
        "schema": 1,
        "id": "obdb-" + source["sha256"][:12],
        "version": 1,
        "min_app": 1,
        "match": {"vins": [vin]},
        "adapter": {"protocol": "can11_500k"},
        "attribution": source,
        "signals": signals,
        "trip": {"running": {"signal": "rpm", "above": 0}, "end_after_s": 60},
        "log": {
            "layout": "custom",
            "columns": [
                {"signal": "rpm", "csv": "Engine RPM (RPM)"},
                {"signal": "speed", "csv": "Vehicle speed (km/h)"},
            ],
            "roles": {},
        },
        "widgets": [
            {"id": sid, "type": "number", "signal": sid, "title": title}
            for sid, title in [("rpm", "RPM"), ("speed", "Speed")]
        ],
        "grid": {
            "columns": 2,
            "pages": [
                {
                    "title": "Drive",
                    "cells": [
                        {"widget": sid, "x": i, "y": 0, "w": 1, "h": 1}
                        for i, sid in enumerate(signals)
                    ],
                }
            ],
        },
    }


def validate(profile):
    signals = profile["signals"]
    for s in signals.values():
        if "req" in s:
            req = s["req"]
            key = {"01": "pid", "09": "pid", "22": "did"}.get(req["svc"])
            require(key, "unsupported overlay service")
            cmd = {"cmd": {req["svc"]: req[key]}, "hdr": req.get("hdr", "7E0")}
            require(req["svc"] != "22" or "hdr" in req, "missing DID header")
            dec = dict(s["dec"])
            dec["sign"] = dec.pop("signed", False)
            if "if_bit" in dec:
                bit = dec.pop("if_bit")
                require(type(bit) is int and 0 <= bit < 8, "invalid support bit")
            if "null_above" in dec:
                require(type(dec.pop("null_above")) is int, "invalid null threshold")
            require(
                convert(cmd, {"id": s["id"], "fmt": dec})[0]["req"] == req,
                "invalid request",
            )
    depths = {}

    def resolve(sid, path=()):
        require(sid in signals, f"unknown signal {sid}")
        require(
            sid not in path and len(path) <= 8, f"cycle or excessive depth at {sid}"
        )
        if sid not in depths:
            depths[sid] = max(
                (
                    1 + resolve(arg, path + (sid,))
                    for arg in signals[sid].get("args", [])
                ),
                default=0,
            )
        require(depths[sid] <= 8, "excessive dependency depth")
        return depths[sid]

    for sid in signals:
        resolve(sid)
    resolve(profile["trip"]["running"]["signal"])
    for sid in profile["log"].get("roles", {}).values():
        resolve(sid)
    cols = profile["log"]["columns"]
    require(len({c["csv"] for c in cols}) == len(cols), "duplicate CSV columns")
    for item in cols + profile["widgets"]:
        resolve(item["signal"])
    for widget in profile["widgets"]:
        for sid in widget.get("series", []):
            resolve(sid)
    widgets = {w["id"] for w in profile["widgets"]}
    require(
        len(widgets) == len(profile["widgets"]) <= 64,
        "invalid widget count or duplicate id",
    )
    require(len(profile["grid"]["pages"]) <= 16, "too many pages")
    for page in profile["grid"]["pages"]:
        for cell in page["cells"]:
            require(cell["widget"] in widgets, "unknown widget")


def run(args):
    report_file = args.report or Path(str(args.output) + ".report.json")
    paths = [args.input, args.output, report_file] + (
        [args.overlay] if args.overlay else []
    )
    require(
        len(set(p.resolve() for p in paths)) == len(paths),
        "use distinct input and output paths",
    )
    require(
        re.fullmatch("[A-HJ-NPR-Z0-9]{17}", args.vin), "expected a 17-character VIN"
    )
    data = args.input.read_bytes()
    doc = json.loads(data)
    repo = (
        args.input.parents[2].name
        if len(args.input.parents) > 2 and args.input.parents[1].name == "signalsets"
        else ""
    )
    source = {
        "author": "OBDb contributors",
        "url": "https://github.com/OBDb/" + repo,
        "file": args.input.name,
        "sha256": hashlib.sha256(data).hexdigest(),
        "license": "CC BY-SA 4.0",
        "changes": "Converted to CarInsight schema 1"
        + (" with overlay" if args.overlay else ""),
        "notice": doc.get("notice", ""),
    }
    profile = draft(args.vin, source)
    signals = profile["signals"]
    skipped, imported = [], []
    for i, cmd in enumerate(doc["commands"]):
        for signal in cmd["signals"]:
            try:
                group = convert(cmd, signal)
                require(
                    all(s["id"] not in signals for s in group), "duplicate signal id"
                )
            except (
                ValueError,
                KeyError,
                TypeError,
                AttributeError,
                OverflowError,
            ) as err:
                skipped.append(
                    {
                        "command": i,
                        "hdr": cmd.get("hdr"),
                        "cmd": cmd.get("cmd"),
                        "id": signal.get("id"),
                        "reason": str(err),
                    }
                )
                continue
            signals.update((s["id"], s) for s in group)
            imported.append(
                {
                    "id": signal["id"],
                    "command": i,
                    "freq": cmd.get("freq"),
                    "dbg": cmd.get("dbg"),
                    "dbgfilter": cmd.get("dbgfilter"),
                }
            )
    require(imported, f"no convertible signals: {skipped[:2]}")
    overlay = json.loads(args.overlay.read_bytes()) if args.overlay else {}
    extra = overlay.pop("signals", [])
    require(
        set(overlay) <= {"id", "version", "min_app", "log", "widgets", "grid", "trip"},
        "unsupported overlay key",
    )
    require(len({s["id"] for s in extra}) == len(extra), "duplicate overlay signal")
    signals.update((s["id"], s) for s in extra)
    profile.update(overlay)
    validate(profile)
    if args.compact:
        active = {
            profile["trip"]["running"]["signal"],
            *profile["log"].get("roles", {}).values(),
        }
        active.update(
            c["signal"] for c in profile["log"]["columns"] + profile["widgets"]
        )
        active.update(sid for w in profile["widgets"] for sid in w.get("series", []))
        todo = list(active)
        while todo:
            for arg in signals[todo.pop()].get("args", []):
                if arg not in active:
                    active.add(arg)
                    todo.append(arg)
        signals = {k: v for k, v in signals.items() if k in active}
    profile["signals"] = list(signals.values())
    encoded = json.dumps(profile, ensure_ascii=False, indent=2, allow_nan=False) + "\n"
    require(len(encoded.encode()) <= 256 * 1024, "profile exceeds 256 KiB")
    report = {
        "attribution": source,
        "source": str(args.input),
        "converted": len(imported),
        "warnings": [
            f"command {i}: assumed response header"
            for i, c in enumerate(doc["commands"])
            if "rax" not in c
        ],
        "imported": imported,
        "skipped": skipped,
        "overlay": {"keys": list(overlay), "signals": [s["id"] for s in extra]},
    }
    report_file.write_text(
        json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    args.output.write_text(encoded, encoding="utf-8")
    print(
        f"Draft {args.output}: {len(imported)} imported, {len(skipped)} skipped. Review {report_file}"
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("--vin", required=True, type=str.upper)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--report", type=Path)
    parser.add_argument(
        "--compact",
        action="store_true",
        help="Keep only signals used by the profile and their dependencies",
    )
    parser.add_argument(
        "--overlay",
        type=Path,
        help="Replace log, trip, widgets, grid or individual signals by id",
    )
    try:
        run(parser.parse_args())
    except (
        ValueError,
        TypeError,
        KeyError,
        AttributeError,
        OSError,
        OverflowError,
    ) as error:
        sys.exit(f"Conversion failed: {error}")
