#!/bin/sh
# Where a program breaks: the function, its registers and the steps around it. The map says which function is where.
# FIR_MAP=/tmp/fir-run/map ./target/release/fir ... first.
gdb -batch -ex "set follow-fork-mode child" -ex "run $2" -ex 'info registers rax rbx rcx rdx rsi rdi rbp rsp r8 r9 r10 r11 r12 r13 r14 r15 rip' -ex "x/${B:-24}i \$pc-${A:-60}" -ex "x/${W:-400}gx \$rsp" $1 2>&1 | tee /tmp/fir-run/gdb | grep -v '^0x7f' | tail -${N:-60}
python3 -I - <<'P'
import re
m=[]
for l in open('/tmp/fir-run/map'):
    a,n,*r=l.split(None,2); m.append((int(a,16),int(n),(r or [''])[0].strip()))
def where(x):
    for a,n,s in m:
        if a<=x<a+max(n,1): return f'{s} +{x-a:#x}'
t=open('/tmp/fir-run/gdb').read()
r=re.search(r'rip +0x(\w+)',t)
if r: print('in',where(int(r[1],16)))
k=0
for l in t.split('\n'):
    if re.match(r'0x7f\w+:',l):
        for w in l.split()[1:]:
            s=where(int(w,16))
            if s and not s.startswith(('"','data')) and int(w,16) and k<25: k+=1; print('  ',s)
P
