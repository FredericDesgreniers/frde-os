#!/usr/bin/env python3
# Breaks one rule of the database at a time, in a copy, and says which ones no test notices: mutate.py [word in the rule]
import subprocess, sys, shutil, os, re, concurrent.futures as cf
here=os.path.dirname(os.path.abspath(__file__))
rules=[]
for part in open(here+'/rules.txt').read().split('\n== ')[1:]:
    head,rest=part.split('\n',1); rule,test=head.rsplit(' | ',1)
    file,code,without=re.match(r'(\S+)\n<<<\n(.*?)\n---\n(.*?)\n?>>>',rest,re.S).groups()
    rules.append((rule,test,file,code,without))
want=sys.argv[1] if len(sys.argv)>1 else ''
def one(i):
    rule,test,file,code,without=rules[i]
    src=open(f'{here}/{file}').read()
    if src.count(code)!=1: return rule,f'the code is there {src.count(code)} times'
    d=os.path.expanduser(f'~/.cache/frde-db-rules/{os.getpid()}-{i}'); shutil.rmtree(d,ignore_errors=True)
    shutil.copytree(here,d+'/frde-db',ignore=shutil.ignore_patterns('target')); os.symlink(here+'/../frde-lang',d+'/frde-lang'); os.mkdir(d+'/frde-db/target')
    open(f'{d}/frde-db/{file}','w').write(src.replace(code,without))
    prog,name=test.split(' ')
    c=subprocess.run(['./d.sh',prog,'-o','target/t'],cwd=d+'/frde-db',env={**os.environ,'TEST':'1'},capture_output=True,text=True)
    r=None
    if not os.path.exists(d+'/frde-db/target/t'): r='does not compile: '+c.stderr[:300]
    else:
        try: ok=subprocess.run(['./target/t',name],cwd=d+'/frde-db',capture_output=True,timeout=120).returncode==0
        except subprocess.TimeoutExpired: ok=False
        r='NOBODY NOTICES' if ok else None
    shutil.rmtree(d); return rule,r
with cf.ThreadPoolExecutor(5) as ex: out=list(ex.map(one,[i for i,r in enumerate(rules) if want in r[0]]))
bad=[(a,b) for a,b in out if b]
for a,b in bad: print(f'{a}: {b}')
print(f'{len(out)-len(bad)} of {len(out)} rules are guarded'); sys.exit(bool(bad))
