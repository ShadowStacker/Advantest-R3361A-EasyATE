#!/usr/bin/env python3
"""Writes guard.s: the entry of the USER menu, which starts the menu of the programs in the working memory. It's in the settings memory, which has a
battery. It adds up the menu before it shows its name or starts, because switching off takes that. Then the softkey stays blank."""
import os, sys
HERE = os.path.dirname(os.path.abspath(__file__)); os.chdir(HERE); sys.path[:0] = [HERE + '/../helper']
from asm import Asm
AT, END = 0x183F50, 0x183FF0
def syms(n): return {k: int(v, 16) for k, v in (l.split() for l in open(n + '.sym'))}
at = syms('cart.bin'); core, end = at['core'], at['f_end_core'] + 2; cart = open('cart.bin', 'rb').read()[core - 0x117000:end - 0x117000]
if sum(cart[i] << 8 | cart[i + 1] for i in range(0, len(cart), 2)) & 0xFFFF != 0xBA69: raise SystemExit('the sum of the core is not BA69')
def text(l, t): b = t.encode() + b'\0'; b += bytes(-len(b) % 2); return f'{l}: DC.W ' + ','.join(f'${b[i] << 8 | b[i + 1]:04X}' for i in range(0, len(b), 2)) + '\n'
src = f"""
rec1:   DC.W 1
        DC.L name1
        DC.L go1
go1:    LEA ${core:X},A0
        LEA (A0),A1
        MOVE.W #{len(cart) // 2 - 1},D0
        MOVEQ #0,D1
c1:     ADD.W (A1)+,D1
        DBRA D0,c1
        CMPI.W #$BA69,D1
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
""" + text('name1', 'Apps') + 'blank:  DC.W $2000\n'
open('guard.s', 'w').write(src); code, sym, _ = Asm(src, AT).go(); code += bytes(-len(code) % 4)
if AT + len(code) > END: raise SystemExit('the guard is too long')
open('guard.bin', 'wb').write(code); open('guard.bin.sym', 'w').write(''.join(f'{k} {v:X}\n' for k, v in sym.items() if v >= AT)); print(f'guard: {len(code)} bytes at {AT:X} to {AT + len(code) - 1:X}')
