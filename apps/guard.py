#!/usr/bin/env python3
"""Writes guard.s: three entries of the USER menu: maze and waterfall from the battery memory, the menu of the programs from the working memory.
Each adds everything up before it shows its name or starts, because a SAVE to channel 1 or 2 overwrites the first two, and switching off
takes the third. Then its softkey stays blank."""
import os, sys
HERE = os.path.dirname(os.path.abspath(__file__)); os.chdir(HERE); sys.path[:0] = [HERE + '/../helper']
from asm import Asm
AT, END, FROM = 0x183F50, 0x183FF0, 0x181406
def data(n): b = open(n, 'rb').read(); return b + bytes(-len(b) % 4)
def syms(n): return {k: int(v, 16) for k, v in (l.split() for l in open(n + '.sym'))}
O = ''; both = data(O + 'maze.bin') + data(O + 'fall.bin'); at = syms('cart.bin'); core, end = at['core'], at['f_end_core'] + 2; cart = data('cart.bin')[core - 0x117000:end - 0x117000]; total = lambda b: sum(b[i] << 8 | b[i + 1] for i in range(0, len(b), 2)) & 0xFFFF
if total(cart) != 0xBA69: raise SystemExit('the sum of the core is not BA69')
maze, fall = syms(O + 'maze.bin')['key'], syms(O + 'fall.bin')['key']
def text(l, t): b = t.encode() + b'\0'; b += bytes(-len(b) % 2); return f'{l}: DC.W ' + ','.join(f'${b[i] << 8 | b[i + 1]:04X}' for i in range(0, len(b), 2)) + '\n'
src = f"""
rec1:   DC.W 1
        DC.L name1
        DC.L go1
rec2:   DC.W 1
        DC.L name2
        DC.L go2
rec3:   DC.W 1
        DC.L name3
        DC.L go3
go1:    LEA ${maze:X},A0
        BRA.S own
go2:    LEA ${fall:X},A0
own:    LEA ${FROM:X},A1
        MOVE.W #{len(both) // 2 - 1},D0
        MOVEQ #0,D1
        MOVE.W #${total(both):04X},D2
        BRA.S c1
go3:    LEA ${core:X},A0
        LEA (A0),A1
        MOVE.W #{len(cart) // 2 - 1},D0
        MOVEQ #0,D1
        MOVE.W #$BA69,D2
c1:     ADD.W (A1)+,D1
        DBRA D0,c1
        CMP.W D2,D1
        BNE.S no
        JMP (A0)
no:     TST.L 4(A7)
        BEQ.S n2
        MOVE.L 8(A7),D0             ; an empty softkey
        PEA blank(PC)
        PEA blank(PC)
        CLR.L -(A7)
        MOVE.L D0,-(A7)
        JSR $FAD4
        LEA 16(A7),A7
n2:     RTS
""" + text('name1', 'Maze') + text('name2', 'Waterfall') + text('name3', 'Apps') + 'blank:  DC.W $2000\n'
open('guard.s', 'w').write(src); code, sym, _ = Asm(src, AT).go(); code += bytes(-len(code) % 4)
if AT + len(code) > END: raise SystemExit('the guard is too long')
open('guard.bin', 'wb').write(code); open('guard.bin.sym', 'w').write(''.join(f'{k} {v:X}\n' for k, v in sym.items() if v >= AT)); print(f'guard: {len(code)} bytes at {AT:X} to {AT + len(code) - 1:X}')
