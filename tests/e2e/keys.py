#!/usr/bin/env python3
"""keys.py KEY...: press keys together, such as: keys.py Control r"""
import sys
import time
keys, sys.argv = sys.argv[1:], [sys.argv[0], "/none", "/tmp"]
import window
window.key(*keys)
time.sleep(1.5)
