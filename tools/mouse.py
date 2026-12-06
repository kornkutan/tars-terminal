#!/usr/bin/env python3
"""Drive the mouse from the shell for UI tests.

Usage:
  mouse.py click X Y
  mouse.py drag X1 Y1 X2 Y2 [steps]
  mouse.py double X Y
  mouse.py move X Y

Coordinates are global screen points in the flipped Quartz space, which is what
window bounds use, so window_x + offset works directly.
"""
import sys
import time

import Quartz


def post(event_type, x, y, button=Quartz.kCGMouseButtonLeft, clicks=1):
    event = Quartz.CGEventCreateMouseEvent(None, event_type, (x, y), button)
    Quartz.CGEventSetIntegerValueField(
        event, Quartz.kCGMouseEventClickState, clicks
    )
    Quartz.CGEventPost(Quartz.kCGHIDEventTap, event)


def click(x, y, clicks=1):
    for index in range(1, clicks + 1):
        post(Quartz.kCGEventMouseMoved, x, y, clicks=index)
        time.sleep(0.02)
        post(Quartz.kCGEventLeftMouseDown, x, y, clicks=index)
        time.sleep(0.04)
        post(Quartz.kCGEventLeftMouseUp, x, y, clicks=index)
        time.sleep(0.06)


def drag(x1, y1, x2, y2, steps=24):
    post(Quartz.kCGEventMouseMoved, x1, y1)
    time.sleep(0.05)
    post(Quartz.kCGEventLeftMouseDown, x1, y1)
    time.sleep(0.08)
    for step in range(1, steps + 1):
        x = x1 + (x2 - x1) * step / steps
        y = y1 + (y2 - y1) * step / steps
        post(Quartz.kCGEventLeftMouseDragged, x, y)
        time.sleep(0.012)
    time.sleep(0.05)
    post(Quartz.kCGEventLeftMouseUp, x2, y2)


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        return
    command, *rest = sys.argv[1:]
    numbers = [float(value) for value in rest]
    if command == "click":
        click(int(numbers[0]), int(numbers[1]))
    elif command == "double":
        click(int(numbers[0]), int(numbers[1]), clicks=2)
    elif command == "move":
        post(Quartz.kCGEventMouseMoved, int(numbers[0]), int(numbers[1]))
    elif command == "drag":
        drag(*[int(value) for value in numbers])
    else:
        print(__doc__)
        sys.exit(1)


if __name__ == "__main__":
    main()
