#!/usr/bin/env python3
"""says.py TEXT: succeeds when Boomlet's window shows TEXT, read the way a screen reader reads it."""
import sys
import time
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi


def texts(node, depth=0):
    if node is None or depth > 40:
        return
    if node.get_name() and node.get_state_set().contains(Atspi.StateType.SHOWING):
        yield node.get_name()
    for i in range(node.get_child_count()):
        yield from texts(node.get_child_at_index(i), depth + 1)


end, seen = time.time() + 8, []
while time.time() < end:
    desktop = Atspi.get_desktop(0)
    apps = [desktop.get_child_at_index(i) for i in range(desktop.get_child_count())]
    seen = [t for app in apps if app and (app.get_name() or "").lower() == "boomlet" for t in texts(app)]
    if any(sys.argv[1] in t for t in seen):
        sys.exit(0)
    time.sleep(0.2)
print(f"not shown: {sys.argv[1]!r}; the window says {seen}")
sys.exit(1)
