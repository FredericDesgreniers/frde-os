#!/bin/sh
# Where the time goes in a program that Fir compiles: prof.sh file.rs
cd "$(dirname "$0")"; FIR_MAP=/tmp/f1/pmap ./target/release/fir a=$1 -o /tmp/f1/p.out || exit 1
sudo perf record -q -F 5000 -o /tmp/f1/perf /tmp/f1/p.out > /dev/null 2>&1; sudo perf script -i /tmp/f1/perf -F ip 2>/dev/null > /tmp/f1/ips
python3 - <<'P'
import bisect,collections
m=[]
for l in open('/tmp/f1/pmap'):
    a,s,n=l.rstrip('\n').split(' ',2); m.append((int(a,16),int(s),n))
m.sort(); k=[x[0] for x in m]; c=collections.Counter(); t=0
for l in open('/tmp/f1/ips'):
    if not l.strip(): continue
    p=int(l,16); i=bisect.bisect(k,p)-1; t+=1
    c[m[i][2] if i>=0 and p<m[i][0]+m[i][1] else '?']+=1
for n,x in c.most_common(28): print('%5.1f%% %s'%(100*x/t,n[:120]))
P
