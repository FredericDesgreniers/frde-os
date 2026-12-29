import socket,json,os,sys,time
os.chdir(os.path.dirname(os.path.abspath(__file__)))
s=socket.socket(socket.AF_UNIX); 
for i in range(100):
    try: s.connect('target/run/vm/qmp'); break
    except OSError: time.sleep(.1)
f=s.makefile('rw')
def c(x,**a):
    f.write(json.dumps({"execute":x,"arguments":a})+"\n"); f.flush()
    while True:
        r=json.loads(f.readline())
        if 'return' in r or 'error' in r: return r
f.readline(); c('qmp_capabilities'); time.sleep(float(sys.argv[2]) if len(sys.argv)>2 else 6)
print(c('screendump',filename=sys.argv[1],format='png')); print(c('query-status'))
