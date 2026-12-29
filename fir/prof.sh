#!/bin/sh
# Where the time goes in a program that Fir compiled with FIR_MAP=/tmp/fir-run/map: prof.sh program [args], or in file.rs.
cd "$(dirname "$0")"; p=$1; shift
case $p in *.rs) FIR_MAP=/tmp/fir-run/map ./target/release/fir a=$p -o /tmp/fir-run/p.out || exit 1; p=/tmp/fir-run/p.out;; esac
sudo perf record -q -F 5000 -o /tmp/fir-run/perf $p "$@" > /dev/null 2>&1; sudo perf script -i /tmp/fir-run/perf -F ip 2>/dev/null > /tmp/fir-run/ips
python3 - <<'P'
import bisect,collections
m=[]
for l in open('/tmp/fir-run/map'):
    a,s,n=l.rstrip('\n').split(' ',2); m.append((int(a,16),int(s),n))
m.sort(); k=[x[0] for x in m]; c=collections.Counter(); t=0
for l in open('/tmp/fir-run/ips'):
    if not l.strip(): continue
    p=int(l,16); i=bisect.bisect(k,p)-1; t+=1
    c[m[i][2] if i>=0 and p<m[i][0]+m[i][1] else hex(p) if p<1<<40 else 'the system']+=1
for n,x in c.most_common(28): print('%5.1f%% %s'%(100*x/t,n[:120]))
P
