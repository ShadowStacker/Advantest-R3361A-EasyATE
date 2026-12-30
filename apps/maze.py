"""Writes maze.s: a first-person maze for the R3361A, for the battery memory behind the USER key."""
import math, sys
N, WIDE = int(sys.argv[1]) if len(sys.argv) > 1 else 216, int(sys.argv[2]) if len(sys.argv) > 2 else 4
MAP = """
################
#   #       #  #
#   # ##### #  #
#     #   #    #
##### # # #### #
#     # #    # #
# ### # #### # #
# #   #    # # #
# # ###### # # #
# #      # #   #
# ###### # ### #
#      # #   # #
###### # ### # #
#      #   # # #
#  #####   #   X
################""".split('\n')[1:]
assert len(MAP) == 16 and all(len(r) == 16 for r in MAP), [len(r) for r in MAP]
def text(name, t):
    b = t.encode() + b'\0'; b += b'\0' * (-len(b) % 2)
    return f'{name}:' + ''.join(f'\n        DC.W ${b[i] << 8 | b[i + 1]:04X}' for i in range(0, len(b), 2))
rows = '\n'.join(f'        DC.W ${sum((c != " ") << (15 - i) for i, c in enumerate(r)):04X}' for r in MAP)
ex = [(x, y) for y, r in enumerate(MAP) for x, c in enumerate(r) if c == 'X'][0]
sine = '\n'.join(f'        DC.W {round(16384 * math.sin(k * math.pi / 256))}' for k in range(129))
MID, HALF, K = 240, 236, 209920
src = f"""
; A first-person maze for the Advantest R3361A. Knob: turn. Step keys or softkeys: walk. (c) nobody, it's a toy.
vars  = $183320          ; 1,404 bytes that hold the normalize memory of trace B
px    = 0                ; where we are: cell and 1/256
py    = 2
ang   = 4                ; 512 to the circle
aim   = 6                ; where the angle is going to
speed = 8
rayx  = 10               ; direction of the ray, 1.14 and 16 bits more
rayy  = 14
stepx = 18
stepy = 22
xup   = 26               ; how far to the next cell, both ways
xdn   = 28
yup   = 30
ydn   = 32
color = 34
frames = 36
left  = 38               ; columns still to do
done  = 40
clock = 42
map   = 48               ; 256 bytes
taken = 1168             ; which of these is next
keys  = 1172             ; 24 bytes: keys, FF at the end
cols  = 304              ; the columns as they are on the screen: half height, colour
chip  = $1A8000

rec:    DC.W 1
        DC.L tname
        DC.L key
key:    TST.L 4(A7)
        BEQ.S game
        MOVE.L 8(A7),D0
        PEA tkey2(PC)
        PEA tkey1(PC)
        CLR.L -(A7)
        MOVE.L D0,-(A7)
        JSR $FAD4
        LEA 16(A7),A7
        RTS

game:   MOVEM.L D0-D7/A0-A6,-(A7)
        LEA vars,A3
        MOVE.L #$01800180,(A3)      ; start in the middle of the first cell
        CLR.L ang(A3)
        CLR.L speed(A3)
        CLR.L frames(A3)
        CLR.L done(A3)
        LEA map(A3),A0              ; the map: a byte for each cell
        LEA rows(PC),A1
        MOVEQ #15,D1
g1:     MOVE.W (A1)+,D0
        MOVEQ #15,D2
g2:     ADD.W D0,D0
        SCS (A0)+
        DBRA D2,g2
        DBRA D1,g1
        LEA keys(A3),A0
        MOVE.L A0,taken(A3)
        MOVE.B #$FF,(A0)
        MOVE.B #1,map+{ex[1] * 16 + ex[0]}(A3)         ; the way out
        LEA cols(A3),A0
        MOVE.W #{N - 1},D0
g3:     MOVE.L #2,(A0)+             ; nothing there yet
        DBRA D0,g3
        JSR $6546                   ; clears the screen
        LEA labels(PC),A2           ; the softkeys
        MOVEQ #0,D3
g4:     MOVEA.W (A2)+,A0
        ADDA.L #rec,A0
        MOVEA.W (A2)+,A1
        ADDA.L #rec,A1
        MOVE.L A1,-(A7)
        MOVE.L A0,-(A7)
        CLR.L -(A7)
        MOVE.L D3,-(A7)
        JSR $FAD4
        LEA 16(A7),A7
        ADDQ.W #1,D3
        CMPI.W #6,D3
        BNE.S g4
        LEA chip,A5
        MOVEQ #10,D1                ; from now on only planes 8 and 2: bright and medium
        MOVEQ #$30,D0
        BSR put2
        CLR.W color(A3)

; ---------- one picture
frame:  BSR getkey                  ; a key?
        CMPI.B #$FF,D7
        BEQ.S f9
        CMPI.B #45,D7
        BEQ quit
        TST.W done(A3)
        BNE.S frame
        CMPI.B #35,D7
        BEQ.S f1
        CMPI.B #42,D7
        BNE.S f2
        SUBI.W #24,aim(A3)
f1:     SUBQ.W #8,aim(A3)
f2:     CMPI.B #36,D7
        BEQ.S f3
        CMPI.B #43,D7
        BNE.S f4
        ADDI.W #24,aim(A3)
f3:     ADDQ.W #8,aim(A3)
f4:     CMPI.B #40,D7
        BEQ.S f5
        CMPI.B #33,D7
        BNE.S f6
f5:     MOVE.W #44,speed(A3)
f6:     CMPI.B #41,D7
        BEQ.S f7
        CMPI.B #34,D7
        BNE.S frame
f7:     MOVE.W #-44,speed(A3)
        BRA.S frame
f9:     TST.W done(A3)
        BNE.S frame
        MOVE.W aim(A3),D0           ; turn: half of what's missing, 7 at most
        SUB.W ang(A3),D0
        BEQ.S t3
        MOVE.W D0,D1
        ASR.W #1,D1
        BPL.S t1
        CMPI.W #-7,D1
        BGE.S t2
        MOVEQ #-7,D1
        BRA.S t2
t1:     BNE.S t4
        MOVEQ #1,D1
t4:     CMPI.W #7,D1
        BLE.S t2
        MOVEQ #7,D1
t2:     ADD.W D1,ang(A3)
t3:     MOVE.W ang(A3),D0
        BSR sin
        MOVE.W D1,D3                ; D3: sine, D2: cosine
        MOVE.W ang(A3),D0
        ADDI.W #128,D0
        BSR sin
        MOVE.W D1,D2
; walk, if there's no wall
        MOVE.W speed(A3),D6
        BEQ w9
        BPL.S w1
        ADDQ.W #4,speed(A3)
        BRA.S w2
w1:     SUBQ.W #4,speed(A3)
w2:     MOVE.W D2,D0
        MOVEQ #0,D4
        BSR go
        MOVE.W D3,D0
        MOVEQ #2,D4
        BSR go
w9:
; the first ray, and the step from one to the next: the view is 67 degrees wide
        MOVE.W D3,D0                ; sideways: (-sin, cos) * 0.66
        NEG.W D0
        MULS #21627,D0
        ADD.L D0,D0
        SWAP D0
        MOVE.W D2,D1
        MULS #21627,D1
        ADD.L D1,D1
        SWAP D1
        SUB.W D0,D2
        SUB.W D1,D3
        SWAP D2
        CLR.W D2
        SWAP D3
        CLR.W D3
        MOVE.L D2,rayx(A3)
        MOVE.L D3,rayy(A3)
        EXT.L D0
        ASL.L #8,D0
        ADD.L D0,D0
        DIVS #{N},D0
        EXT.L D0
        ASL.L #8,D0
        MOVE.L D0,stepx(A3)
        EXT.L D1
        ASL.L #8,D1
        ADD.L D1,D1
        DIVS #{N},D1
        EXT.L D1
        ASL.L #8,D1
        MOVE.L D1,stepy(A3)
        MOVEQ #0,D0                 ; to the next cell, both ways
        MOVE.B px+1(A3),D0
        MOVE.W D0,xdn(A3)
        NEG.W D0
        ADDI.W #256,D0
        MOVE.W D0,xup(A3)
        MOVEQ #0,D0
        MOVE.B py+1(A3),D0
        MOVE.W D0,ydn(A3)
        NEG.W D0
        ADDI.W #256,D0
        MOVE.W D0,yup(A3)
        LEA cols(A3),A4
        LEA map(A3),A0
        SUBA.L A1,A1                ; the column's left side
        MOVE.W #{N - 1},left(A3)

; ---------- one column
col:    MOVE.W rayx(A3),D4
        BMI.S c1
        MOVEQ #1,D6
        MOVE.W xup(A3),D2
        BRA.S c2
c1:     NEG.W D4
        MOVEQ #-1,D6
        MOVE.W xdn(A3),D2
c2:     MOVEQ #-1,D0
        CMPI.W #$101,D4
        BCS.S c3
        MOVE.L #$1000000,D0
        DIVU D4,D0                  ; D0: how far from one x line to the next
c3:     MULU D0,D2
        LSR.L #8,D2                 ; D2: how far to the first one
        MOVE.W rayy(A3),D4
        BMI.S c4
        MOVEQ #16,D7
        MOVE.W yup(A3),D3
        BRA.S c5
c4:     NEG.W D4
        MOVEQ #-16,D7
        MOVE.W ydn(A3),D3
c5:     MOVEQ #-1,D1
        CMPI.W #$101,D4
        BCS.S c6
        MOVE.L #$1000000,D1
        DIVU D4,D1                  ; D1, D3: the same for the y lines
c6:     MULU D1,D3
        LSR.L #8,D3
        MOVE.W py(A3),D5            ; D5: the cell
        LSR.W #4,D5
        ANDI.W #$F0,D5
        OR.B px(A3),D5
walk:   CMP.W D2,D3
        BCS.S wy
        ADD.W D6,D5
        TST.B 0(A0,D5.W)
        BNE.S hitx
        ADD.W D0,D2
        BCC.S walk
        MOVEQ #-1,D2
        BRA.S walk
wy:     ADD.W D7,D5
        TST.B 0(A0,D5.W)
        BNE.S hity
        ADD.W D1,D3
        BCC.S walk
        MOVEQ #-1,D3
        BRA.S walk
hitx:   MOVE.W rayy(A3),D4          ; where on the wall
        MULS D2,D4
        SWAP D4
        ADD.W py(A3),D4
        MOVE.W D2,D3
        MOVEQ #10,D1
        BRA.S h1
hity:   MOVE.W rayx(A3),D4
        MULS D3,D4
        SWAP D4
        ADD.W px(A3),D4
        MOVEQ #2,D1
h1:     ADDI.B #10,D4               ; a seam where two blocks meet
        CMPI.B #20,D4
        BCC.S h2
        EORI.W #8,D1
h2:     CMPI.B #1,0(A0,D5.W)        ; the way out shimmers
        BNE.S h3
        MOVE.W frames(A3),D1
        LSR.W #1,D1
        ADD.B D4,D1
        LSR.B #2,D1
        ANDI.W #8,D1
        ADDQ.W #2,D1
h3:     MOVE.W #{HALF},D2             ; half of the wall's height
        CMPI.W #{K // HALF + 1},D3
        BCS.S h4
        MOVE.L #{K},D2
        DIVU D3,D2
h4:     LEA {WIDE - 1}(A1),A2
        MOVE.W (A4),D0              ; what's there now
        CMP.W 2(A4),D1
        BNE.S new
        CMP.W D0,D2
        BEQ next
        BCS.S less
        BSR paint                   ; higher: a piece on top and one below
        MOVE.W #$550,D3
        MOVE.W #{MID},D4
        SUB.W D2,D4
        MOVE.W #{MID - 1},D5
        SUB.W D0,D5
        BSR rect
        MOVE.W #{MID},D4
        ADD.W D0,D4
        MOVE.W #{MID - 1},D5
        ADD.W D2,D5
        BSR rect
        BRA.S keep
new:    BSR paint                   ; another colour: all of it
        MOVE.W #$550,D3
        MOVE.W #{MID},D4
        SUB.W D2,D4
        MOVE.W #{MID - 1},D5
        ADD.W D2,D5
        BSR rect
        CMP.W D0,D2
        BCC.S keep
less:   MOVE.W #$450,D3             ; lower: clear what's too much
        MOVE.W #{MID},D4
        SUB.W D0,D4
        MOVE.W #{MID - 1},D5
        SUB.W D2,D5
        BSR rect
        MOVE.W #{MID},D4
        ADD.W D2,D4
        MOVE.W #{MID - 1},D5
        ADD.W D0,D5
        BSR rect
keep:   MOVE.W D2,(A4)
        MOVE.W D1,2(A4)
next:   ADDQ.L #4,A4
        LEA {WIDE}(A1),A1
        MOVE.L stepx(A3),D0
        ADD.L D0,rayx(A3)
        MOVE.L stepy(A3),D0
        ADD.L D0,rayy(A3)
        SUBQ.W #1,left(A3)
        BPL col
        ADDQ.W #1,frames(A3)
        BRA frame

getkey: MOVEQ #45,D7                ; the PC has something to say: end. (Under its control, neither keys nor PRESET would get through)
        TST.B $1045C8
        BNE.S y9
        MOVEA.L taken(A3),A0        ; keys that are out of the firmware's list already
        MOVE.B (A0)+,D7
        CMPI.B #$FF,D7
        BNE.S y8
; Its own routine for that can jam the list, if a key arrives while another one is taken out. So: all of them at once, and then start afresh
        MOVEA.L $1000CA,A2          ; the first free place
        LEA $1000CE,A0
        CMPA.L A0,A2
        BEQ.S y9                    ; no key
        LEA keys(A3),A1
        MOVE.L A1,taken(A3)
y1:     MOVE.B (A0),(A1)+
        MOVE.B #$FF,(A0)+
        CMPA.L A2,A0
        BCS.S y1
        MOVE.L #$1000CE,$1000CA
y2:     CMPI.B #$FF,(A0)            ; and one that has arrived meanwhile
        BEQ.S y3
        MOVE.B (A0),(A1)+
        MOVE.B #$FF,(A0)+
        BRA.S y2
y3:     MOVE.B #$FF,(A1)
        BRA.S getkey
y8:     MOVE.L A0,taken(A3)
y9:     RTS

rect:   BTST #6,(A5)                ; the chip has room for one more word. (Its manual promises no more than that)
        BEQ.S rect
        MOVE.W D3,(A5)
r2:     BTST #6,(A5)
        BEQ.S r2
        MOVE.W A1,(A5)
r3:     BTST #6,(A5)
        BEQ.S r3
        MOVE.W D4,(A5)
r4:     BTST #6,(A5)
        BEQ.S r4
        MOVE.W A2,(A5)
r5:     BTST #6,(A5)
        BEQ.S r5
        MOVE.W D5,(A5)
        RTS
paint:  CMP.W color(A3),D1
        BEQ.S p1
        MOVE.W D1,color(A3)
        MOVE.W D0,-(A7)
        MOVEQ #$20,D0
        BSR.S put2
        MOVE.W (A7)+,D0
p1:     RTS
put2:   BTST #6,(A5)
        BEQ.S put2
        MOVE.W D0,(A5)
p3:     BTST #6,(A5)
        BEQ.S p3
        MOVE.W D1,(A5)
        RTS

; one step along x (D4 = 0) or y (2): D0 the direction, D6 the speed
go:     MULS D6,D0
        ASL.L #2,D0
        SWAP D0                     ; 1/256 cells
        BEQ.S g9
        MOVEQ #64,D1                ; keeps a quarter of a cell away from the walls
        TST.W D0
        BPL.S o1
        NEG.W D1
o1:     ADD.W D0,D1
        MOVE.L (A3),D5              ; x and y
        TST.W D4
        BNE.S o2
        SWAP D5
        ADD.W D1,D5
        SWAP D5
        BRA.S o3
o2:     ADD.W D1,D5
o3:     MOVE.W D5,D1                ; the cell there
        LSR.W #4,D1
        ANDI.W #$F0,D1
        SWAP D5
        LSR.W #8,D5
        OR.W D5,D1
        LEA map(A3),A0
        MOVE.B 0(A0,D1.W),D1
        BEQ.S o4
        CMPI.B #1,D1
        BNE.S g9
        MOVE.W #1,done(A3)          ; out!
        MOVEM.L D0-D7,-(A7)
        PEA 2.W
        CLR.L -(A7)
        JSR $726FC
        PEA tout(PC)
        CLR.L -(A7)
        PEA 16.W
        PEA 19.W
        PEA 1.W
        JSR $10DCA
        LEA 28(A7),A7
        MOVEM.L (A7)+,D0-D7
        RTS
o4:     ADD.W D0,0(A3,D4.W)
g9:     RTS

sin:    ANDI.W #511,D0              ; D0: the angle, D1: 1.14
        MOVE.W D0,D1
        ANDI.W #127,D0
        BTST #7,D1
        BEQ.S s1
        NEG.W D0
        ADDI.W #128,D0
s1:     ADD.W D0,D0
        LEA sine(PC),A0
        MOVE.W 0(A0,D0.W),D0
        BTST #8,D1
        BEQ.S s2
        NEG.W D0
s2:     MOVE.W D0,D1
        RTS

quit:   MOVEQ #$20,D0               ; everything as the firmware expects it
        MOVEQ #15,D1
        BSR put2
        JSR $6546
        JSR $E5D6
        JSR $21052                  ; and the softkeys
        CLR.W $1000C8               ; "a key waits": the firmware takes this mark away only with its next key, and until then it doesn't tune
        CMPI.B #$FF,$1000CE         ; its oscillators. Unless one has really come in the meantime
        BEQ.S q9
        MOVE.W #1,$1000C8
q9:     MOVEM.L (A7)+,D0-D7/A0-A6
        RTS

labels: DC.W l1-rec
        DC.W l2-rec
        DC.W l3-rec
        DC.W l2-rec
        DC.W l4-rec
        DC.W l5-rec
        DC.W l6-rec
        DC.W l5-rec
        DC.W l0-rec
        DC.W l0-rec
        DC.W l7-rec
        DC.W l0-rec
rows:
{rows}
sine:
{sine}
{text('tname', 'Maze')}
{text('tkey1', 'Maze')}
{text('tkey2', '3D')}
{text('l1', 'Forward')}
{text('l2', '  step')}
{text('l3', 'Back')}
{text('l4', 'Left')}
{text('l5', '  turn')}
{text('l6', 'Right')}
{text('l7', 'Quit')}
{text('l0', ' ')}
{text('tout', 'You are out!')}
"""
open(sys.argv[3] if len(sys.argv) > 3 else 'maze.s', 'w').write(src)
