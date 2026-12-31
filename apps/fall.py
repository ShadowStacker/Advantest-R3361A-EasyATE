"""The waterfall: assembler for build.py."""
def text(name, t):
    b = t.encode() + b'\0'; b += b'\0' * (-len(b) % 2)
    return f'{name}:' + ''.join(f'\n        DC.W ${b[i] << 8 | b[i + 1]:04X}' for i in range(0, len(b), 2))
BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5]
SOURCE = f"""
chip    = $1A8000
shown   = $13E944       ; trace A, corrected
raw     = $13F944       ; what the converter has measured
curve   = $139000
pointA  = $13B144
pointB  = $13B944
pointC  = $13C144
offset  = $1824F8
ended   = $100226
rowno   = 0
floor   = 2
rows    = 4             ; how many so far
level   = 8             ; 4 pairs of thresholds
bright  = 24            ; 44 words
medium  = 112           ; 44 words
old     = 200           ; 701 heights on the screen. (1,404 - 200 = 1,204 bytes: so one byte each)
top     = 160           ; first line of the waterfall
bottom  = 449
base    = 153           ; the trace's bottom line

start:  MOVEM.L D0-D7/A0-A6,-(A7)
        JSR $6546                   ; clears the menu, and the firmware writes its settings around the picture
        JSR $E5D6
        LEA labels(PC),A2           ; only softkey 6 does something
        MOVEQ #0,D3
i0:     MOVEA.W (A2)+,A0
        ADDA.L #start,A0
        PEA blank(PC)
        MOVE.L A0,-(A7)
        CLR.L -(A7)
        MOVE.L D3,-(A7)
        JSR $FAD4
        LEA 16(A7),A7
        ADDQ.W #1,D3
        CMPI.W #6,D3
        BNE.S i0
        LEA [scratch],A3
        LEA chip,A5
        LEA (A3),A0
        MOVE.W #350,D0
i1:     CLR.L (A0)+
        DBRA D0,i1
        MOVE.W #1200,floor(A3)
        LEA old(A3),A0
        MOVE.W #701,D0
i2:     MOVE.B #base,(A0)+
        DBRA D0,i2
        LEA setup(PC),A0            ; clears the picture, draws the frames
        BSR list

loop:   BSR getkey
        CMPI.B #45,D7               ; softkey 6, or the PC has something to say
        BEQ quit
        CMPI.B #$FF,D7              ; other keys do nothing
        BNE.S loop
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
        LEA [scratch],A3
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

getkey: LEA vars,A4                 ; D7: a key, or -1
        BSR f_rawkey
        MOVE.W D0,D7
        RTS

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

quit:   MOVEM.L (A7)+,D0-D7/A0-A6 ; the menu draws its own screen
        RTS

labels: DC.W blank-start,blank-start,blank-start,blank-start,blank-start,tquit-start
setup:  DC.W 26
        DC.W $20,15                 ; the menu leaves another colour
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
{text('tquit', 'Quit')}
{text('blank', ' ')}
"""
