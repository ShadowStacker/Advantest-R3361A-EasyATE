#!/bin/bash
# Translates everything in here: cart.bin (the fifteen apps, for the working memory, and parts.txt: where each one is), guard.bin (the USER menu's
# entry), and calls.txt (which places of the firmware they use). Needs nothing but Python.
set -e; cd "$(dirname "$0")"
python3 build.py; python3 guard.py
grep -ohE '\b(JSR|JMP) \$[0-9A-F]+' ./*.s | sed 's/.*\$//' | awk 'length < 6 && !seen[$0]++' | sort > calls.txt
awk '$1 == "v_chosen" { print "chosen " $2 }' cart.bin.sym > chosen.txt    # where the menu keeps which app is chosen, counted from 123000
