"""Writes fall.s: a waterfall on the R3361A's own screen, for the battery memory behind the USER key. No PC needed."""
import sys
def text(name, t):
    b = t.encode() + b'\0'; b += b'\0' * (-len(b) % 2)
    return f'{name}:' + ''.join(f'\n        DC.W ${b[i] << 8 | b[i + 1]:04X}' for i in range(0, len(b), 2))
BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5]
src = f"""
chip    = $1A8000
shown   = $13E944       ; trace A, corrected
raw     = $13F944       ; what the converter has measured
curve   = $139000
pointA  = $13B144
pointB  = $13B944
pointC  = $13C144
offset  = $1824F8
ended   = $100226
vars    = $183320       ; 1,404 bytes: normalize memory of trace B
rowno   = 0
floor   = 2
rows    = 4             ; how many so far
level   = 8             ; 4 pairs of thresholds
bright  = 24            ; 44 words
medium  = 112           ; 44 words
taken   = 904           ; which of these is next
keys    = 908           ; 24 bytes: keys, FF at the end
old     = 200           ; 701 heights on the screen. (1,404 - 200 = 1,204 bytes: so one byte each)
top     = 160           ; first line of the waterfall
bottom  = 449
base    = 153           ; the trace's bottom line

rec:    DC.W 1
        DC.L tname
        DC.L key
key:    TST.L 4(A7)
        BEQ.S start
        MOVE.L 8(A7),D0
        PEA tkey2(PC)
        PEA tkey1(PC)
        CLR.L -(A7)
        MOVE.L D0,-(A7)
        JSR $FAD4
        LEA 16(A7),A7
        RTS
start:  MOVEM.L D0-D7/A0-A6,-(A7)
        LEA vars,A3
        LEA chip,A5
        LEA (A3),A0
        MOVE.W #350,D0
i1:     CLR.L (A0)+
        DBRA D0,i1
        LEA keys(A3),A0
        MOVE.L A0,taken(A3)
        MOVE.B #$FF,(A0)
        MOVE.W #1200,floor(A3)
        LEA old(A3),A0
        MOVE.W #701,D0
i2:     MOVE.B #base,(A0)+
        DBRA D0,i2
        LEA setup(PC),A0            ; clears the picture, draws the frames
        BSR list

loop:   BSR getkey                  ; any key ends it, but not the knob: its other steps would go on to the firmware
        CMPI.B #35,D7
        BEQ.S loop
        CMPI.B #36,D7
        BEQ.S loop
        CMPI.B #$FF,D7
        BNE quit
        TST.W ended
        BEQ.S loop
        MOVE.W offset,D1            ; ---- the sweep has ended: correct its 701 points
        LEA raw,A0
        LEA curve,A1
        LEA pointA,A2
        LEA pointB,A3
        LEA pointC,A4
        LEA shown,A5
        MOVE.W #$FFF,D2
        MOVE.W #700,D3
        MOVEQ #0,D6
v1:     MOVE.W (A0)+,D5
        AND.W D2,D5
        MOVE.W D5,D4
        ADD.W D4,D4
        ADD.W 0(A1,D4.W),D5
        ADD.W (A2)+,D5
        ADD.W (A3)+,D5
        ADD.W (A4)+,D5
        ADD.W D1,D5
        MOVE.W D5,(A5)+
        EXT.L D5
        ADD.L D5,D6
        DBRA D3,v1
        MOVE.L D6,-(A7)
        JSR $4BC0E                  ; the firmware's own fine tuning
        PEA v4(PC)                  ; and the next sweep
        LINK A6,#-4
        JMP $55B8
v4:     MOVE.L (A7)+,D6
        LEA vars,A3
        LEA chip,A5
        DIVS #701,D6                ; ---- the noise floor follows the average
        SUB.W floor(A3),D6
        TST.L rows(A3)
        BEQ.S f1
        ASR.W #3,D6
f1:        ADD.W D6,floor(A3)
        MOVE.W rowno(A3),D0         ; ---- this row's thresholds: a pattern of 4 x 4 makes shades from two brightnesses
        ADDQ.W #4,rowno(A3)
        ANDI.W #12,D0
        LEA bayer(PC),A0
        ADDA.W D0,A0
        LEA level(A3),A2
        MOVEQ #3,D3
l1:     MOVEQ #0,D0
        MOVE.B (A0)+,D0
        MOVE.W D0,D1
        MULU #40,D0
        ADDI.W #$4000+90,D0
        ADD.W floor(A3),D0
        MULU #52,D1
        ADDI.W #$4000+760,D1
        ADD.W floor(A3),D1
        MOVE.W D1,(A2)+
        MOVE.W D0,(A2)+
        DBRA D3,l1
        LEA shown,A1                ; ---- 701 points into two rows of bits
        LEA bright(A3),A4
        MOVE.W #$4000,D4            ; (levels can be negative: below the picture)
        MOVEQ #43,D3
p1:     MOVEQ #3,D2
p2:     LEA level(A3),A2
        MOVE.W (A1)+,D0
        ADD.W D4,D0
        MOVE.W (A2)+,D1
        SUB.W D0,D1
        ROXL.W #1,D6
        MOVE.W (A2)+,D1
        SUB.W D0,D1
        ROXL.W #1,D7
        MOVE.W (A1)+,D0
        ADD.W D4,D0
        MOVE.W (A2)+,D1
        SUB.W D0,D1
        ROXL.W #1,D6
        MOVE.W (A2)+,D1
        SUB.W D0,D1
        ROXL.W #1,D7
        MOVE.W (A1)+,D0
        ADD.W D4,D0
        MOVE.W (A2)+,D1
        SUB.W D0,D1
        ROXL.W #1,D6
        MOVE.W (A2)+,D1
        SUB.W D0,D1
        ROXL.W #1,D7
        MOVE.W (A1)+,D0
        ADD.W D4,D0
        MOVE.W (A2)+,D1
        SUB.W D0,D1
        ROXL.W #1,D6
        MOVE.W (A2)+,D1
        SUB.W D0,D1
        ROXL.W #1,D7
        DBRA D2,p2
        MOVE.W D7,medium-bright(A4)
        MOVE.W D6,(A4)+
        DBRA D3,p1
        LEA scroll(PC),A0           ; ---- everything one line down, and the new one on top
        BSR list
        LEA bright(A3),A4
        BSR row
        LEA second(PC),A0
        BSR list
        LEA medium(A3),A4
        BSR row
        ADDQ.L #1,rows(A3)
        LEA pen8(PC),A0             ; ---- the trace above it
        BSR list
        LEA shown,A1
        LEA old(A3),A2
        MOVE.W #160,D4              ; x
        MOVEQ #0,D2                 ; the old line's two heights: D2, D3
        MOVE.B (A2),D2
        MOVE.W (A1)+,D5             ; the new one's: D6, D5
        BSR high
        MOVE.W D5,D6
        MOVE.B D6,(A2)+
        MOVE.W #349,D7
        MOVEQ #0,D3
t1:     MOVE.B (A2),D3
t2:     BTST #6,(A5)
        BEQ.S t2
        MOVE.W #$44C,(A5)
t2a:    BTST #6,(A5)
        BEQ.S t2a
        MOVE.W D4,(A5)
t2b:    BTST #6,(A5)
        BEQ.S t2b
        MOVE.W D2,(A5)
        ADDQ.W #2,D4
t2c:    BTST #6,(A5)
        BEQ.S t2c
        MOVE.W D4,(A5)
t2d:    BTST #6,(A5)
        BEQ.S t2d
        MOVE.W D3,(A5)
        MOVE.W D3,D2
        MOVE.W (A1)+,D5
        CMP.W (A1)+,D5
        BGE.S t4
        MOVE.W -2(A1),D5
t4:     BSR high
        MOVE.B D5,(A2)+
        SUBQ.W #2,D4
t3:     BTST #6,(A5)
        BEQ.S t3
        MOVE.W #$54C,(A5)
t3a:    BTST #6,(A5)
        BEQ.S t3a
        MOVE.W D4,(A5)
t3b:    BTST #6,(A5)
        BEQ.S t3b
        MOVE.W D6,(A5)
        ADDQ.W #2,D4
t3c:    BTST #6,(A5)
        BEQ.S t3c
        MOVE.W D4,(A5)
t3d:    BTST #6,(A5)
        BEQ.S t3d
        MOVE.W D5,(A5)
        MOVE.W D5,D6
        DBRA D7,t1
        BRA loop

high:   SUBI.W #448,D5
        BPL.S k1
        MOVEQ #0,D5
k1:     CMPI.W #3260,D5
        BLE.S k2
        MOVE.W #3260,D5
k2:     LSR.W #5,D5
        NEG.W D5
        ADDI.W #base,D5
        RTS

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

row:    MOVEQ #43,D3                ; 44 words of a picture
r1:     BTST #7,(A5)
        BEQ.S r1
        MOVE.W (A4)+,2(A5)
        DBRA D3,r1
        RTS

list:   MOVE.W (A0)+,D3             ; commands for the chip: how many words, then the words
        BEQ.S n9
n1:     BTST #6,(A5)
        BEQ.S n1
        MOVE.W (A0)+,(A5)
        SUBQ.W #1,D3
        BNE.S n1
        BRA.S list
n9:     RTS

quit:   JSR $6546                   ; the firmware's own screen again
        JSR $E5D6
        JSR $21052                  ; and the softkeys
        CLR.W $1000C8               ; "a key waits": the firmware takes this mark away only with its next key, and until then it doesn't tune
        CMPI.B #$FF,$1000CE         ; its oscillators. Unless one has really come in the meantime
        BEQ.S q9
        MOVE.W #1,$1000C8
q9:     MOVEM.L (A7)+,D0-D7/A0-A6
        RTS

setup:  DC.W 24
        DC.W $30,10
        DC.W $450,160,50,862,450
        DC.W $30,2
        DC.W $54C,160,155,860,155
        DC.W $54C,160,450,860,450
        DC.W $54C,160,50,860,50
        DC.W 0
scroll: DC.W 13
        DC.W $30,10
        DC.W $22,701,{449 - 160}
        DC.W $5C,160,160,160,161
        DC.W $22,701,1
        DC.W 5
        DC.W $30,8
        DC.W $4058,160,160
        DC.W 0
second: DC.W 5
        DC.W $30,2
        DC.W $4058,160,160
        DC.W 0
pen8:   DC.W 2
        DC.W $30,8
        DC.W 0
bayer:
{chr(10).join(f'        DC.W ${BAYER[i] << 8 | BAYER[i + 1]:04X}' for i in range(0, 16, 2))}
{text('tname', 'Fall')}
{text('tkey1', 'Water-')}
{text('tkey2', '   fall')}
"""
open(sys.argv[1] if len(sys.argv) > 1 else 'fall.s', 'w').write(src)
