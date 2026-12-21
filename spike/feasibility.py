"""deskhelper feasibility test: locate a target, draw on it, detect the outcome, redact passwords.

Windows only. Never clicks, types, or reads the contents of input fields.
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import platform
import sys
import time
from datetime import UTC, datetime
from pathlib import Path

if sys.platform != "win32":
    sys.exit("This test runs on Windows only.")

# Must precede any window creation, or rectangles and overlay disagree under display scaling.
try:
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
except (AttributeError, OSError):
    pass

import tkinter as tk
import tkinter.font as tkfont

import mss
import uiautomation as auto
from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
OUT = HERE / "out"
RESULTS = OUT / "results.jsonl"
IS_PASSWORD = getattr(auto.PropertyId, "IsPasswordProperty", 30019)
POLL_MS = 150
SETTLE_S = 1.5

user32 = ctypes.windll.user32


def stamp() -> str:
    return datetime.now().strftime("%Y%m%d-%H%M%S")


def log(record: dict) -> None:
    OUT.mkdir(exist_ok=True)
    record = {
        "at": datetime.now(UTC).isoformat(timespec="seconds"),
        "windows": platform.version(),
        "build": sys.getwindowsversion().build,
        **record,
    }
    with RESULTS.open("a", encoding="utf-8") as f:
        f.write(json.dumps(record, ensure_ascii=False) + "\n")
    print(json.dumps(record, ensure_ascii=False, indent=2))


def rect_of(ctrl) -> list[int]:
    r = ctrl.BoundingRectangle
    return [r.left, r.top, r.right, r.bottom]


def describe(ctrl) -> dict:
    return {
        "name": ctrl.Name,
        "type": ctrl.ControlTypeName,
        "automation_id": ctrl.AutomationId,
        "rect": rect_of(ctrl),
        "enabled": bool(ctrl.IsEnabled),
        "offscreen": bool(ctrl.IsOffscreen),
        "is_password": bool(ctrl.GetPropertyValue(IS_PASSWORD)),
    }


def search_props(name: str | None, name_regex: str | None, ctype: str | None) -> dict:
    props: dict = {}
    if name:
        props["Name"] = name
    if name_regex:
        props["RegexName"] = name_regex
    if ctype:
        props["ControlType"] = getattr(auto.ControlType, ctype)
    return props


def has_area(ctrl, _depth: int = 0) -> bool:
    r = ctrl.BoundingRectangle
    return r.right > r.left and r.bottom > r.top


def find(root, props: dict, timeout: float, depth: int = 0xFFFFFFFF):
    """Return (control or None, elapsed milliseconds)."""
    t0 = time.perf_counter()
    ctrl = auto.Control(searchFromControl=root, searchDepth=depth, **props)
    found = ctrl.Exists(timeout, 0.2)
    return (ctrl if found else None), round((time.perf_counter() - t0) * 1000)


def foreground_window():
    return auto.ControlFromHandle(user32.GetForegroundWindow())


def make_click_through(hwnd: int) -> None:
    gwl_exstyle = -20
    layered, transparent, toolwindow, noactivate = 0x80000, 0x20, 0x80, 0x08000000
    style = user32.GetWindowLongW(hwnd, gwl_exstyle)
    user32.SetWindowLongW(hwnd, gwl_exstyle, style | layered | transparent | toolwindow | noactivate)


class Overlay:
    """Topmost, click-through box around a screen rectangle, with a caption on a solid background."""

    KEY = "#ff00ff"
    PAD = 8
    SW_HIDE, SW_SHOWNOACTIVATE = 0, 4

    def __init__(self, caption: str):
        self.root = tk.Tk()
        self.root.overrideredirect(True)
        self.root.attributes("-topmost", True)
        self.root.attributes("-transparentcolor", self.KEY)
        self.canvas = tk.Canvas(self.root, bg=self.KEY, highlightthickness=0)
        self.canvas.pack(fill="both", expand=True)
        self.font = tkfont.Font(root=self.root, family="Segoe UI", size=14, weight="bold")

        # Separate window: whole-window alpha would also fade the box.
        self.label_win = tk.Toplevel(self.root)
        self.label_win.overrideredirect(True)
        self.label_win.attributes("-topmost", True)
        self.label_win.attributes("-alpha", 0.85)
        tk.Label(
            self.label_win, text=caption, font=self.font, bg="#fff3b0", fg="black", padx=8, pady=2
        ).pack()

        self.root.update_idletasks()
        self.hwnd = user32.GetParent(self.root.winfo_id())
        self.label_hwnd = user32.GetParent(self.label_win.winfo_id())
        make_click_through(self.hwnd)
        make_click_through(self.label_hwnd)
        user32.ShowWindow(self.label_hwnd, self.SW_HIDE)
        self.rect: list[int] | None = None

    def place(self, rect: list[int]) -> None:
        if rect == self.rect:
            return
        self.rect = rect
        left, top, right, bottom = rect
        box_w = right - left + 2 * self.PAD
        box_h = bottom - top + 2 * self.PAD
        x, y = left - self.PAD, top - self.PAD
        self.root.geometry(f"{box_w}x{box_h}{x:+d}{y:+d}")
        self.canvas.delete("all")
        self.canvas.create_rectangle(3, 3, box_w - 3, box_h - 3, outline="red", width=4)
        label_h = self.label_win.winfo_reqheight()
        self.label_win.geometry(f"{x:+d}{y - label_h:+d}")
        user32.ShowWindow(self.label_hwnd, self.SW_SHOWNOACTIVATE)
        self.root.update_idletasks()

    def hide(self) -> None:
        if self.rect is not None:
            self.canvas.delete("all")
            user32.ShowWindow(self.label_hwnd, self.SW_HIDE)
            self.root.update_idletasks()
            self.rect = None

    def dpi_scale(self) -> float | None:
        try:
            return user32.GetDpiForWindow(self.hwnd) / 96
        except AttributeError:
            return None


def is_visible(target, rect: list[int]) -> bool:
    """True when the target's centre is on screen and not covered by another window."""
    if target.IsOffscreen:
        return False
    left, top, right, bottom = rect
    hit = auto.ControlFromPoint((left + right) // 2, (top + bottom) // 2)
    # The hit is usually a descendant (e.g. the text inside a button): climb to the target.
    for _ in range(8):
        if hit is None:
            return False
        if auto.ControlsAreSame(hit, target):
            return True
        hit = hit.GetParentControl()
    return False


def cmd_guide(a) -> int:
    if a.launch:
        os.startfile(a.launch)
    if a.launch_edge:
        page = Path(a.launch_edge).resolve()
        if not page.is_file():
            sys.exit(f"Test page not found: {page}. Run from the folder that holds spike\\.")
        os.startfile("msedge", arguments=f'"{page.as_uri()}"')

    rec: dict = {"scenario": a.label}
    win, rec["window_find_ms"] = find(
        auto.GetRootControl(), {"RegexName": f"(?i).*(?:{a.window})"}, a.timeout, depth=1
    )
    if win is None:
        # Printed, never logged: other windows' titles may be private.
        print("Open window titles:")
        for top in auto.GetRootControl().GetChildren():
            print(f"  {top.Name!r}")
        log({**rec, "found": False, "error": f"no top-level window matches {a.window!r}"})
        return 1
    rec["window"] = win.Name

    # Elements without on-screen area (e.g. a window's system menu) are never a target.
    target, rec["find_ms"] = find(
        win, {**search_props(a.name, a.name_regex, a.type), "Compare": has_area}, a.timeout
    )
    if target is None:
        log({**rec, "found": False, "error": "target not found"})
        return 1
    rec["found"] = True
    rec["target"] = describe(target)

    expect = search_props(a.expect_name, a.expect_regex, a.expect_type)
    if expect:
        # The expected element must stay absent while the screen settles (a page still
        # loading can add it by itself), or its presence after the click proves nothing.
        settle_end = time.perf_counter() + SETTLE_S
        while time.perf_counter() < settle_end:
            if find(win, expect, 0)[0] is not None:
                log({**rec, "error": "expected element appeared without any user action"})
                return 1
            time.sleep(0.2)
    overlay = Overlay(a.caption or f"Click here: {target.Name}")
    rec["dpi_scale"] = overlay.dpi_scale()
    rec["visible_at_start"] = is_visible(target, rec["target"]["rect"])

    shown = time.perf_counter()
    poll_ms: list[int] = []
    state: dict = {"detected_after_s": None, "target_went_stale": False, "hidden_events": 0}

    def tick() -> None:
        try:
            rect = rect_of(target)
            if is_visible(target, rect):
                overlay.place(rect)
            elif overlay.rect is not None or state["hidden_events"] == 0:
                overlay.hide()
                state["hidden_events"] += 1
                print("Target not visible: covered by a window, or scrolled out of view.")
        except Exception:  # noqa: BLE001 - element vanished, e.g. after navigation
            state["target_went_stale"] = True
            overlay.hide()
        if expect:
            hit, ms = find(win, expect, 0)
            poll_ms.append(ms)
            if hit is not None:
                state["detected_after_s"] = round(time.perf_counter() - shown, 2)
                overlay.root.destroy()
                return
        if time.perf_counter() - shown > a.wait:
            overlay.root.destroy()
            return
        overlay.root.after(POLL_MS, tick)

    print(f"Box shown. Click the target yourself (waiting up to {a.wait:.0f} s).")
    overlay.root.after(POLL_MS, tick)
    overlay.root.mainloop()

    rec.update(state)
    if expect:
        rec["expect"] = {k: str(v) for k, v in expect.items()}
        rec["after_check_detected"] = state["detected_after_s"] is not None
        rec["poll_search_ms_max"] = max(poll_ms, default=None)
        rec["poll_search_ms_median"] = sorted(poll_ms)[len(poll_ms) // 2] if poll_ms else None
    rec["box_on_target"] = input("Was the red box exactly around the target? [y/n] ").strip().lower() == "y"
    log(rec)
    return 0


def cmd_dump(a) -> int:
    print(f"Bring the window to inspect to the front; reading it in {a.delay} s...")
    time.sleep(a.delay)
    win = foreground_window()
    OUT.mkdir(exist_ok=True)
    path = OUT / f"dump-{stamp()}.txt"
    count = unreadable = 0
    with path.open("w", encoding="utf-8") as f:
        for ctrl, depth in auto.WalkControl(win, includeTop=True, maxDepth=a.max_depth):
            try:
                d = describe(ctrl)
            except Exception:  # noqa: BLE001 - element vanished mid-walk
                unreadable += 1
                f.write(f"{'  ' * depth}<unreadable>\n")
                continue
            flags = [k for k in ("enabled", "offscreen", "is_password") if d[k]]
            f.write(
                f"{'  ' * depth}{d['type']} name={d['name']!r} id={d['automation_id']!r} "
                f"rect={d['rect']} {' '.join(flags)}\n"
            )
            count += 1
    print(f"{count} elements of {win.Name!r} ({unreadable} unreadable) written to {path}")
    return 0


def cmd_redact(a) -> int:
    print(f"Bring the window to capture to the front; capturing in {a.delay} s...")
    time.sleep(a.delay)
    win = foreground_window()
    left, top, right, bottom = rect_of(win)

    t0 = time.perf_counter()
    fields = []
    passwords = 0
    # An unreadable element may be a text field left visible: it is counted, never ignored.
    unreadable = 0
    for ctrl, _depth in auto.WalkControl(win, maxDepth=a.max_depth):
        try:
            is_password = bool(ctrl.GetPropertyValue(IS_PASSWORD))
            if is_password or ctrl.ControlTypeName == "EditControl":
                fields.append(rect_of(ctrl))
                passwords += is_password
        except Exception:  # noqa: BLE001 - element vanished mid-walk
            unreadable += 1
    walk_ms = round((time.perf_counter() - t0) * 1000)

    with mss.mss() as screen:
        shot = screen.grab({"left": left, "top": top, "width": right - left, "height": bottom - top})
    image = Image.frombytes("RGB", shot.size, shot.rgb)
    draw = ImageDraw.Draw(image)
    for fl, ft, fr, fb in fields:
        draw.rectangle([fl - left, ft - top, fr - left, fb - top], fill="black")

    OUT.mkdir(exist_ok=True)
    path = OUT / f"redacted-{stamp()}.png"
    image.save(path)
    log({
        "scenario": "redact",
        "window": win.Name,
        "hidden_fields": len(fields),
        "of_which_password": passwords,
        "hidden_rects": fields,
        "window_rect": [left, top, right, bottom],
        "image_size": list(shot.size),
        "unreadable_elements": unreadable,
        "walk_ms": walk_ms,
        "image": str(path),
    })
    return 0


def edit_fields(win, max_depth: int) -> list[dict]:
    """Identity and password flag of every text field; never their contents."""
    fields = []
    for ctrl, _depth in auto.WalkControl(win, maxDepth=max_depth):
        try:
            if ctrl.ControlTypeName != "EditControl":
                continue
            fields.append({
                "runtime_id": list(ctrl.GetRuntimeId()),
                "automation_id": ctrl.AutomationId,
                "name": ctrl.Name,
                "rect": rect_of(ctrl),
                "is_password": bool(ctrl.GetPropertyValue(IS_PASSWORD)),
            })
        except Exception:  # noqa: BLE001, S112 - element vanished mid-walk
            continue
    return fields


def cmd_track(a) -> int:
    print(f"Bring the page to the front, password hidden; reading it in {a.delay} s...")
    time.sleep(a.delay)
    win = foreground_window()
    all_before = edit_fields(win, a.max_depth)
    before = [f for f in all_before if f["is_password"]]
    if not before:
        log({"scenario": "track", "window": win.Name, "error": "no password field found"})
        return 1
    input(f"{len(before)} password field(s) found. Click 'show password' on the page, "
          "then come back here and press Enter.")
    after = edit_fields(win, a.max_depth)

    results = []
    for f in before:
        same_rid = next((g for g in after if g["runtime_id"] == f["runtime_id"]), None)
        same_aid = next(
            (g for g in after if f["automation_id"] and g["automation_id"] == f["automation_id"]),
            None,
        )
        same_name = next((g for g in after if g["name"] == f["name"]), None)
        match = same_rid or same_aid
        results.append({
            "name": f["name"],
            "same_runtime_id": same_rid is not None,
            "same_automation_id": same_aid is not None,
            "same_name": same_name is not None,
            "same_rect": match is not None and match["rect"] == f["rect"],
            "still_flagged_password": match is not None and match["is_password"],
        })
    log({
        "scenario": "track",
        "window": win.Name,
        "fields": results,
        "edit_fields_before": all_before,
        "edit_fields_after": after,
    })
    return 0


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(dest="cmd", required=True)

    g = sub.add_parser("guide", help="find a target, draw on it, detect the expected outcome")
    g.add_argument("--label", required=True, help="scenario name recorded in results")
    g.add_argument("--launch", help="URI or path to open first, e.g. ms-settings:display")
    g.add_argument("--launch-edge", help="local HTML file to open in Edge first")
    g.add_argument("--window", required=True, help="regex on the top-level window title")
    g.add_argument("--name", help="exact accessible name of the target")
    g.add_argument("--name-regex", help="regex on the target's accessible name")
    g.add_argument("--type", help="control type, e.g. ButtonControl, HyperlinkControl")
    g.add_argument("--expect-name", help="name of an element that appears once the step is done")
    g.add_argument("--expect-regex", help="regex form of --expect-name")
    g.add_argument("--expect-type", help="control type of the expected element")
    g.add_argument("--caption", help="text shown above the box")
    g.add_argument("--timeout", type=float, default=15.0, help="seconds to find window and target")
    g.add_argument("--wait", type=float, default=60.0, help="seconds to wait for the user")
    g.set_defaults(func=cmd_guide)

    for name, func, helptext in (
        ("dump", cmd_dump, "list the foreground window's elements, to pick target names"),
        ("redact", cmd_redact, "screenshot the foreground window with every text field blacked out"),
        ("track", cmd_track, "check whether a password field keeps its identity when revealed"),
    ):
        s = sub.add_parser(name, help=helptext)
        s.add_argument("--delay", type=float, default=5.0)
        s.add_argument("--max-depth", type=int, default=40)
        s.set_defaults(func=func)

    a = p.parse_args()
    if a.cmd == "guide" and not (a.name or a.name_regex or a.type):
        p.error("guide needs --name, --name-regex or --type")
    return a.func(a)


if __name__ == "__main__":
    sys.exit(main())
