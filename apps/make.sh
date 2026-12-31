#!/bin/bash
# Translates everything in here: maze.bin and fall.bin (battery memory), cart.bin (the thirteen apps, working memory, and parts.txt: where each one is), guard.bin (the USER
# menu's entries), and calls.txt (which places of the firmware they use). Needs nothing but Python.
set -e; cd "$(dirname "$0")"
python3 maze.py 216 4 maze.s; python3 ../helper/asm.py maze.s 181406 maze.bin
python3 fall.py fall.s; python3 ../helper/asm.py fall.s "$(python3 -c "import os; print(hex(0x181406 + (os.path.getsize('maze.bin') + 3 & ~3))[2:])")" fall.bin
python3 build.py; python3 guard.py
grep -ohE '\b(JSR|JMP) \$[0-9A-F]+' ./*.s | sed 's/.*\$//' | awk 'length < 6 && !seen[$0]++' | sort > calls.txt
awk '$1 == "v_chosen" { print "chosen " $2 }' cart.bin.sym > chosen.txt    # where the menu keeps which app is chosen, counted from 122000
