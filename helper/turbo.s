; Turbo: a faster main loop for the Advantest R3361A with firmware F00. EasyATE loads it into free working memory, and it's gone
; after power-off. A finished sweep is corrected in one go and the next one started at once; the trace is drawn in the time that's
; left; and a read from the PC gets each new picture as soon as it's there. Everything else (keys, commands, markers, trace B,
; max hold, averaging, calibration) goes through the firmware's own routines, which are called at their addresses.
;   python3 asm.py turbo.s 136000 turbo.bin

isr0    = $1AC000       ; GPIB chip, interrupt status 0: bit 4 = ready for the next byte. (Words, as the firmware reads it)
isr1    = $1AC002       ; bit 6 = nobody listens
adsr    = $1AC005       ; address status: bit 1 = the analyzer is the talker
bus     = $1AC007       ; bus lines: 30 = NRFD, NDAC
data    = $1AC00E
gfx     = $1A8000       ; graphics chip, bit 14 = takes a word
answer  = $102A34       ; what the firmware sends after a routine for an answer has returned
pointer = $1045A2       ; which routine that is
limit   = $10D678       ; where the firmware's memory manager ends. This program lies above that. 137000 after power-on and PRESET
shown   = $13E944       ; trace A, corrected
raw     = $13F944       ; what the converter has measured, 12 bits
curve   = $139000       ; correction of the converter's 4096 values
pointA  = $13B144       ; corrections per point
pointB  = $13B944
pointC  = $13C144
offset  = $1824F8
onscr   = $1003E6       ; the heights that are on the screen now
ended   = $100226       ; 1 = the sweep has ended
stopped = $100224       ; a list covers the picture
modeA   = $1801B2       ; 0 = write
modeB   = $1801B4
holdA   = $1801B6       ; 1 = max hold, 2 = average
holdB   = $1801B8
calib   = $1824F4       ; a calibration runs
marker  = $1800E4
counter = $1800E6       ; the marker counts
window  = $180124       ; sweeps only between two points
manual  = $180125
trigger = $180126       ; 0 = free run
sweept  = $1800F6       ; sweep time in µs
measure = $182542
key     = $1000C8       ; a key waits. The firmware then leaves out the tuning before the next sweep, and so does `service`
code    = $1000CE       ; which one, FF = none
spanmode = $1800BA      ; 0 = linear, 1 = full, 2 = log, 3 = zero
span    = $1800B2
pause   = $184006       ; how long the sweep hardware waits after a sweep, unit 1.06 ms. The firmware: 30 in free run
slot    = $1388F6       ; where the main loop's call leaves its return address
points  = 701
extra   = 35            ; words of settings that go with each picture

base:   BRA.W install           ; +0   answer routine: hooks in. "1" done, "0" not now (ask again), "2" is in already
        BRA.W sender            ; +4   answer routine, one answer per read: a new picture (1402 bytes, then the 70 of the settings, then the
                                ;      sweep's number in one byte), or "N" there are none with these settings, or "X" the loop isn't running
stop:   DC.W 0                  ; +8   1 = go back to the firmware's own loop
on:     DC.W 0                  ; +A   1 = this loop runs
passes: DC.W 0                  ; +C   how often the picture was drawn
sweeps: DC.W 0                  ; +E
        DC.L $45415445          ; +10  "EATE", to recognize it by. Later versions keep everything up to here where it is
        DC.W 3                  ; +14  version
able:   DC.W 0                  ; +16  1 = the PC can have pictures
fresh:  DC.W 0                  ; a picture that the PC hasn't got yet
waiting: DC.W 0                 ; the PC waits for one
hungry: DC.W 0                  ; pictures sent since the loop last came around: after 4 the PC misses one, so that the screen and the keys live
begun:  DC.W 0                  ; the main loop has sent the first byte of a picture
short:  DC.W 0                  ; the pause is ours

; ---------- into the main loop: only while it draws, so that the graphics chip isn't left in the middle of a command
install: MOVEM.L D0/A0,-(A7)
        MOVEQ #$32,D7
        TST.W on
        BNE.S i9
        MOVEQ #$30,D7
        MOVE USP,A0
        CMPA.L #slot,A0
        BHI.S i9                ; between two routines
        MOVE.L slot,D0
        CMPI.L #$45136,D0       ; comes back from drawing trace A
        BEQ.S i1
        CMPI.L #$45186,D0       ; or trace B
        BNE.S i9
i1:     MOVE.L #turbo,slot
        CLR.W stop
        CLR.W waiting
        CLR.W fresh
        CLR.W hungry
        CLR.W begun
        CLR.W short
        MOVE.W #1,able          ; (the first pass finds out)
        MOVE.W #1,on
        MOVEQ #$31,D7
i9:     MOVE.B D7,answer
        MOVEQ #1,D7
        MOVEM.L (A7)+,D0/A0
        RTS

; ---------- the main loop. User mode, stack pointer 1388FA as in the firmware's
turbo:  MOVE.L #base,limit      ; PRESET gives the firmware all of its memory back: keep this part with each pass
        TST.W stop
        BNE leave
        CLR.W hungry
        BSR choose
        TST.W waiting
        BEQ.S u0
        JSR $548E0              ; LCL pressed? (In case that sending has read the chip's news about it)
        TST.W able              ; no pictures any more: say so
        BEQ.S u9
        TST.W fresh             ; a picture was held back
        BNE.S u9
        BTST #1,adsr            ; or the PC has given up: then this only switches the chip's interrupts on again
        BNE.S u0
u9:     BSR reply
u0:     TST.W stopped
        BNE.S u2
        TST.W able
        BEQ.S u1
        BSR draw
        BRA.S u2
u1:     LEA $452A6,A1           ; trace A in another mode: the firmware's own routine
        MOVE.W modeA,D1
        BSR call
u2:     LEA steps1(PC),A2
        BSR run
        TST.W stopped
        BNE.S u3
        LEA $452C2,A1           ; trace B
        MOVE.W modeB,D1
        BSR call
u3:     LEA steps2(PC),A2
        BSR run
        TST.W ended
        BEQ turbo
        TST.W stopped
        BNE turbo
        BSR plain
        BNE.S u4
        BSR service
        BRA turbo
u4:     CMPI.W #2,holdA         ; the end of a sweep as the firmware does it, and no picture for the PC
        BNE.S u5
        JSR $45976
u5:     CMPI.W #2,holdB
        BNE.S u6
        JSR $46516
u6:     BSR honest
        JSR $4BC0E
        JSR $48B34
        JSR $5414
        CLR.W fresh
        ADDQ.W #1,sweeps
        BRA turbo
leave:  BSR honest
        CLR.W on                ; from here on the sender says "X" by itself
        TST.W waiting
        BEQ.S l1
        BSR reply
l1:     CLR.W stop
        JMP $45114

call:   ADD.W D1,D1             ; routine D1 of the table at A1
        ADD.W D1,D1
        MOVEA.L 0(A1,D1.W),A1
        JMP (A1)

run:    MOVE.L (A2)+,D0         ; a list of flags and the routines for them
        BEQ.S r3
        MOVEA.L D0,A0
        MOVE.L (A2)+,D1
        TST.W (A0)
        BEQ.S run
        MOVE.L A2,-(A7)
        BCLR #31,D1
        BEQ.S r2
        MOVE.L D1,-(A7)
        BSR away
        MOVE.L (A7)+,D1
r2:     MOVEA.L D1,A1
        JSR (A1)
        MOVEA.L (A7)+,A2
        BRA.S run
r3:     RTS
steps1: DC.L key,keys           ; a key
        DC.L $100232,$10196
        DC.L 0
steps2: DC.L always,$BFC4       ; markers
        DC.L $10022A,$BE68
        DC.L key,keys
        DC.L always,orders      ; GPIB commands
        DC.L $100232,$10196
        DC.L $1089C2,$80070C90  ; controller, printer (the 8: this may take long, so the PC must not wait for a picture meanwhile)
        DC.L $1089BE,$80070C54
        DC.L $1089C8,$80070CD6
        DC.L $100234,$8003789A
        DC.L $1089C0,$800703D2
        DC.L 0
always: DC.W 1
keys:   CMPI.B #$FF,code        ; is there really one?
        BEQ.S k1
        BSR.S away
        JMP $F4E2
k1:     RTS

; Whenever the firmware's own routines may look: is there really a key? And its own pause, but only in free run: that's the only one we change
honest: CLR.W key
        CMPI.B #$FF,code
        BEQ.S h1
        MOVE.W #1,key
h1:     TST.W short
        BEQ.S h2
        CLR.W short
        TST.B trigger
        BNE.S h2
        MOVE.W #30,pause
h2:     RTS


orders: MOVE.B $104E20,D0       ; is there a command at all?
        OR.B $1024B0,D0
        OR.B $104676,D0
        OR.B $104BB3,D0
        OR.B $104BB9,D0
        BNE.S o1
        MOVE.W $106F3E,D0
        OR.W $104610,D0
        OR.W $107098,D0
        BEQ.S o2
o1:     BSR away
o2:     JMP $54306

; A key or a command may keep the main loop busy for minutes (a calibration). While the PC waits for a picture, it can't ask anything else.
; So: no pictures from here to the next pass, and whoever waits is told so.
away:   CLR.W able
        BSR.S honest
        TST.W waiting
        BEQ.S a1
        BSR reply
a1:     RTS

; ---------- at the start of each pass: can the PC have pictures? Only of a trace that's simply written, with nothing on top of it
choose: BSR settings
        TST.W stopped
        BNE.S c1
        BSR.S plain
        BNE.S c1
        MOVE.W #1,able
        RTS
c1:     BSR honest
        CLR.W able
        CLR.W fresh
        RTS

plain:  MOVE.W modeA,D0         ; NE unless trace A is simply written, sweep after sweep, at 200 ms or less, and nothing is held or averaged
        OR.W calib,D0
        OR.W holdA,D0
        OR.W holdB,D0           ; (the other trace, too: holding and averaging is the firmware's work)
        BNE.S p1
        MOVE.B counter,D0
        OR.B window,D0
        OR.B manual,D0
        OR.B trigger,D0
        BNE.S p1
        CMPI.L #200001,sweept
        BCC.S p1                ; (NE as well)
        CMP.B D0,D0
p1:     RTS

; ---------- the settings that tell what a picture shows: into the block that goes with it. If they've changed since the last picture, that
; one isn't sent any more: the firmware may have cleared or replaced the trace
settings: LEA places(PC),A2
        LEA block,A1
s1:     MOVE.W (A2)+,D1         ; how many words
        BEQ.S s4
        MOVEA.L (A2)+,A0
        SUBQ.W #1,D1
s2:     MOVE.W (A0)+,D0
        CMP.W (A1)+,D0
        BEQ.S s3
        CLR.W fresh             ; (first: the PC may ask at any moment)
        MOVE.W D0,-2(A1)
s3:     DBRA D1,s2
        BRA.S s1
s4:     RTS
places: DC.W 8
        DC.L $18007E            ; start and stop, or center and span
        DC.W 5
        DC.L $1800A6            ; frequency offset
        DC.W 1
        DC.L $1800BA            ; full, linear, log or zero span
        DC.W 8
        DC.L $1800EE            ; RBW, VBW, sweep time, attenuator
        DC.W 2
        DC.L $180104            ; reference level
        DC.W 5
        DC.L $180110            ; level offset, unit, dB/div
        DC.W 2
        DC.L $180126            ; trigger, detector
        DC.W 4
        DC.L $1801D0            ; quasi-peak bandwidth
        DC.W 0

; ---------- the sweep has ended: correct it (5.3 ms, that's also the pause which the oscillator needs), start the next
service: MOVEM.L D0-D7/A0-A6,-(A7)
        CLR.W fresh
        TST.B marker            ; markers or measurements? Then the firmware's own routine, with its tuning
        BNE.S v3
        TST.W measure
        BNE.S v3
        CMPI.W #$5555,$1A3FEC
        BEQ.S v3
        BSR honest
        JSR $4BC0E              ; now and then: the firmware's own fine tuning
        BSR pace
        MOVE.W #1,short
        MOVE.W D1,pause
        TST.W D0                ; (0: leave it, a real one may have come meanwhile)
        BEQ.S v7
        MOVE.W D0,key
v7:     PEA v6(PC)              ; only its last part: status byte, start of the sweep
        LINK A6,#-4
        JMP $55B8
v6:     BSR correct           ; while it waits before the sweep
        BRA v4
v3:     BSR correct
        BSR honest
        JSR $4BC0E
        JSR $5414
        BRA v4
; Above 2 MHz, the firmware tunes the oscillators in the interrupt at the end of every sweep, which takes up to 0.1 s. But not if a key waits.
; They hold much longer than that (measured with the 30 MHz signal), so let it do that at every eighth sweep only. Up to 2 MHz, it locks them
; to the reference, and without that, some views are off by 0.3 MHz: leave that alone. From 2 to 10 MHz, a shorter pause shifts the signals.
; D0 = what goes into `key`, D1 = into `pause`
pace:   MOVEQ #0,D0
        MOVEQ #30,D1
        MOVE.B spanmode,D2
        CMPI.B #2,D2            ; log span
        BEQ.S pc
        CMPI.B #3,D2            ; zero span
        BEQ.S pb
        MOVE.L span,D2          ; in MHz, and in 0.1 Hz what's left
        BEQ.S pd
        CMPI.L #2,D2
        BHI.S pa
        BCS.S pc
        TST.L span+4
        BEQ.S pc
pa:     MOVE.W sweeps,D0
        ANDI.W #7,D0
        CMPI.L #10,D2
        BHI.S pb
        BCS.S pc
        TST.L span+4
        BEQ.S pc
pb:     MOVEQ #15,D1
pc:     RTS
pd:     TST.L span+4            ; zero, or less than 1 MHz
        BEQ.S pb
        RTS
correct:
        MOVE.W offset,D1
        LEA raw,A0
        LEA curve,A1
        LEA pointA,A2
        LEA pointB,A3
        LEA pointC,A4
        LEA shown,A5
        MOVE.W #$FFF,D2
        MOVE.W #points-1,D3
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
        DBRA D3,v1
        RTS
v4:     ADDQ.W #1,sweeps
        BSR settings
        MOVE.W #1,fresh         ; a new picture is there
        TST.W waiting
        BEQ.S v5
        CMPI.W #4,hungry
        BCC.S v5
        BSR.S reply
v5:     MOVEM.L (A7)+,D0-D7/A0-A6
        RTS

; ---------- the PC has been waiting: its answer comes from here. Meanwhile the GPIB chip's interrupts are off, as the firmware does it with
; late answers. But PRESET starts the firmware anew and leaves the chip as it is: with its interrupts off, the analyzer wouldn't hear the
; PC any more until it's switched off. So they're off only for moments. Of a picture, only the first byte is sent here. When the chip
; wants the next one, it calls `sender`, and that sends the rest
reply:  PEA $93.W
        JSR $54874
        ADDQ.L #4,A7
        CLR.W waiting
        MOVE.B $1024B0,D0       ; has it given up and sent a command instead? The firmware switches the interrupts on when that's done
        OR.B $104BB9,D0
        BNE y4
        TST.W $106F3E
        BNE y4
        CMPI.L #base+4,pointer  ; or a question? Then it's reading the answer to that
        BNE y2
        JSR $548E0              ; (sending reads the chip's status and with it the news about LCL)
        BTST #1,adsr
        BEQ.S y2                ; it has given up
        MOVEQ #$58,D0           ; X: the loop ends
        TST.W on
        BEQ.S y1
        MOVEQ #$4E,D0           ; N: no pictures now
        TST.W able
        BEQ.S y1
        MOVE.W #1,begun
        MOVEQ #0,D0
        MOVE.B shown,D0
        MOVE.W D0,data
        PEA $13.W
        JSR $54874
        ADDQ.L #4,A7
y3:     TST.W begun             ; until it's done
        BEQ.S y4
        BTST #1,adsr            ; or the PC has gone
        BEQ.S y5
        MOVE.B bus,D0
        ANDI.B #$30,D0
        BNE.S y3
y5:     CLR.W begun
        BRA.S y2
y4:     RTS
y1:     MOVE.B D0,answer
        PEA $1.W
        JSR $552B8              ; sends it, and the end of the line
        ADDQ.L #4,A7
y2:     PEA $5.W                ; the chip's interrupts on again
        JSR $54874
        PEA $1.W
        JSR $54874
        PEA $13.W
        JSR $54874
        LEA 12(A7),A7
        RTS

; ---------- the PC reads, or takes the rest of a picture: called by the firmware in its GPIB interrupt
sender: PEA $13.W               ; the chip's interrupts on again, see `reply`. (The processor doesn't take another one before this one is over)
        JSR $54874
        ADDQ.L #4,A7
        TST.W on
        BEQ.S x3
        CMPI.L #base,limit      ; a PRESET, or the firmware has started anew: then nobody would send a late answer
        BNE.S x2
        TST.W begun
        BNE.S x5
        TST.W able
        BEQ.S x2
        TST.W fresh
        BEQ.S x1
        CMPI.W #4,hungry
        BCC.S x1
x5:     MOVEM.L D0-D6/A0-A4,-(A7)
        BSR.S picture
        MOVEM.L (A7)+,D0-D6/A0-A4
        MOVE.B sweeps+1(PC),D7
        BRA.S x4
x1:     TST.W waiting           ; asked again? Then the chip's interrupts stay off until there's an answer: should it want one byte after
        BEQ.S x6                ; the other from here, nothing else would ever be done
        PEA $93.W
        JSR $54874
        ADDQ.L #4,A7
x6:     MOVE.W #1,waiting       ; nothing new yet: leave the interrupt without an answer, the main loop sends it
        UNLK A6
        UNLK A6
        RTS
x2:     MOVEQ #$4E,D7           ; N
        BRA.S x4
x3:     MOVEQ #$58,D7           ; X
x4:     MOVE.B D7,answer
        MOVEQ #1,D7
        RTS

picture: MOVE.W #$2100,SR       ; the sweep's end, keys and the knob needn't wait for this
        CLR.W fresh
        ADDQ.W #1,hungry
        LEA isr0,A0
        LEA data,A3
        MOVEQ #$10,D4
        MOVEQ #0,D0
        LEA shown,A4
        MOVE.W #2*points-1,D3
        TST.W begun
        BEQ.S t8
        CLR.W begun
        ADDQ.L #1,A4            ; the first byte has gone already
        SUBQ.W #1,D3
t8:     BSR.S t1
        TST.W D3
        BPL.S t9                ; the PC has gone
        LEA block,A4
        MOVEQ #2*extra-1,D3
        BSR.S t1
t9:     MOVE.W #$2700,SR
        RTS
t1:     MOVE.B (A4)+,D0
        MOVE.W D0,(A3)
        MOVE.W (A0),D1
        AND.W D4,D1
        BEQ.S t2                ; the PC hasn't taken it yet
t0:     DBRA D3,t1
t7:     RTS
t2:     MOVE.W (A0),D1
        AND.W D4,D1
        DBNE D2,t2
        BNE.S t0
        MOVE.W #200,D2          ; it takes a while: is anybody still there?
        BTST #1,adsr
        BEQ.S t7
        MOVE.W isr1,D1
        BTST #6,D1
        BNE.S t7
        MOVE.B bus,D1
        ANDI.B #$30,D1
        BNE.S t2
        RTS

; ---------- trace A on the screen, stroke by stroke from left to right. The old strokes are erased one ahead of the new ones, because
; neighbors share a point. While the chip works on one stroke, the next is prepared. D4 = x, D6 and D5 = the new stroke's two heights,
; A3 and A4 = the old one's
draw:   LEA gfx,A0
        LEA shown,A1
        LEA onscr,A2
        LEA ended,A5
        MOVEQ #6,D7
        MOVE.W #$44C,D0         ; a line in the background's color
        MOVE.W #$54C,D1         ; and in the trace's
        MOVE.W #3260,D2         ; the top line: 407.5 heights
        MOVE.W #points-1,D3
        MOVE.W #$4000,D4
        BSR pen
        MOVEA.W (A2)+,A3        ; the first old stroke comes from the frame
        MOVEA.W (A2)+,A4
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W D0,(A0)
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W D4,(A0)
        ADDQ.W #1,D4
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W A3,(A0)
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W D4,(A0)
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W A4,(A0)
        MOVE.W A4,D6
d1:     MOVEA.W A4,A3
        MOVEA.W (A2)+,A4
        TST.W (A5)              ; has a sweep ended meanwhile? That's more urgent. The rest of this picture then shows the new one
        BNE.S d8
d2:     BTST D7,(A0)
        BEQ.S *-2
        MOVE.W D0,(A0)
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W D4,(A0)
        ADDQ.W #1,D4
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W A3,(A0)
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W D4,(A0)
        SUBQ.W #2,D4
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W A4,(A0)
        MOVE.W (A1)+,D5         ; the next point: 448 is the bottom line, 8 make one step on the screen
        SUBI.W #448,D5
        BPL.S d3
        MOVEQ #0,D5
d3:     CMP.W D2,D5
        BLE.S d4
        MOVE.W D2,D5
d4:     ASR.W #3,D5
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W D1,(A0)
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W D4,(A0)
        ADDQ.W #1,D4
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W D6,(A0)
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W D4,(A0)
        ADDQ.W #1,D4
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W D5,(A0)
        MOVE.W D6,-6(A2)        ; that's on the screen now
        MOVE.W D5,D6
        DBRA D3,d1
        MOVE.W D6,-4(A2)
        ADDQ.W #1,passes
        RTS
d8:     BSR service
        BSR.S pen
        BRA.S d2

pen:    BTST D7,(A0)
        BEQ.S pen
        MOVE.W #$30,(A0)
        BTST D7,(A0)
        BEQ.S *-2
        MOVE.W #8,(A0)
        RTS

block:  DS.B 2*extra
end:
