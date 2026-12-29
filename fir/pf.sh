#!/bin/sh
# Where one piece of work of os.sh spends its time: pf.sh name [r], with r for the one by rustc.
cd "$(dirname "$0")"; o=/tmp/fir-run
if [ "$2" = r ]; then sudo nice -n -20 taskset -c 2 perf record -q -F 5000 -o /tmp/fir-run/perf target/speed/release/os "$1" > /dev/null 2>&1; sudo perf report -i /tmp/fir-run/perf --stdio --no-children 2>/dev/null | grep "%.*os  " | head -${N:-25} | cut -c1-130; exit; fi
sudo nice -n -20 taskset -c 2 perf record -q -F 5000 -o /tmp/fir-run/perf $o/os.f "$1" > /dev/null 2>&1; sudo perf script -i /tmp/fir-run/perf -F ip 2>/dev/null > /tmp/fir-run/ips
python3 - <<'P'
import bisect,collections,os
m=[]
for l in open('/tmp/fir-run/os.map'):
    a,s,n=l.rstrip('\n').split(' ',2); m.append((int(a,16),int(s),n))
m.sort(); k=[x[0] for x in m]; c=collections.Counter(); t=0
for l in open('/tmp/fir-run/ips'):
    if not l.strip(): continue
    p=int(l,16); i=bisect.bisect(k,p)-1; t+=1
    c[m[i][2] if i>=0 and p<m[i][0]+m[i][1] else hex(p) if p<1<<40 else 'the system']+=1
for n,x in c.most_common(int(os.environ.get('N','25'))): print('%5.1f%% %s'%(100*x/t,n[:120]))
P
