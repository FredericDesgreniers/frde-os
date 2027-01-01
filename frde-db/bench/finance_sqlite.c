#include <sqlite3.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
typedef unsigned long long U;typedef sqlite3_stmt*S;
static double now(){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e9+t.tv_nsec;}
static U st=1;static U rnd(U n){st+=0x9e3779b97f4a7c15ull;U z=st;z=(z^z>>30)*0xbf58476d1ce4e5b9ull;z=(z^z>>27)*0x94d049bb133111ebull;return (z^z>>31)%n;}
static sqlite3*d;static S ins,get,done,chg;static long tx;static double T[60000];
static int cmp(const void*a,const void*b){double x=*(double*)a,y=*(double*)b;return x<y?-1:x>y;}
static void say(const char*w,int n){qsort(T,n,8,cmp);printf("%s: median %.2f us, 99%% %.2f us, most %.1f us\n",w,T[n/2]/1e3,T[n*99/100]/1e3,T[n-1]/1e3);}
static void x(const char*q){char*e=0;if(sqlite3_exec(d,q,0,0,&e)){puts(e);exit(1);}}
static S p(const char*q){S s;if(sqlite3_prepare_v2(d,q,-1,&s,0)){puts(sqlite3_errmsg(d));exit(1);}return s;}
static void put(const char*e,int a,long vf,double v,const char*t){sqlite3_bind_text(ins,1,e,-1,SQLITE_TRANSIENT);sqlite3_bind_int(ins,2,a);sqlite3_bind_int64(ins,3,tx);sqlite3_bind_int64(ins,4,vf);if(t)sqlite3_bind_text(ins,5,t,-1,SQLITE_TRANSIENT);else sqlite3_bind_double(ins,5,v);if(sqlite3_step(ins)!=SQLITE_DONE){puts(sqlite3_errmsg(d));exit(1);}sqlite3_reset(ins);}
static double one(const char*e,int a,long valid,long known){sqlite3_bind_text(get,1,e,-1,SQLITE_TRANSIENT);sqlite3_bind_int(get,2,a);sqlite3_bind_int64(get,3,known);sqlite3_bind_int64(get,4,valid);double v=0;if(sqlite3_step(get)==SQLITE_ROW)v=sqlite3_column_double(get,0);sqlite3_reset(get);return v;}
static char N[488][32];
static void book(long id,long time){const char*D[]={"fx","options","rates"};int k=rnd(3);long c=rnd(200);char*i=rnd(2)?N[0]:N[rnd(488)];double q=(double)rnd(200)-100;char t[64],pos[64],cash[64],th[64],cl[64],pr[64],o[32];
sprintf(o,"order %ld",id);sqlite3_bind_text(done,1,o,-1,SQLITE_TRANSIENT);sqlite3_step(done);sqlite3_reset(done);x("begin");
sprintf(t,"trade/%s/%010ld",D[k],id);sprintf(pos,"position/%s/%s",D[k],i);sprintf(cash,"ledger/firm/%s",D[k]);sprintf(th,"ledger/client/%04ld",c);sprintf(cl,"client/%04ld",c);sprintf(pr,"price/%s",i);
long F=1L<<60;double price=one(pr,1,time,F),cost=q*price,lim=one(cl,7,time,F),used=one(cl,8,time,F);(void)lim;tx++;double a=one(pos,2,time,F)+q,b=one(cash,6,time,F)-cost,e=one(th,6,time,F)+cost;
char cs[32];sprintf(cs,"%ld",c);put(t,0,time,0,D[k]);put(t,4,time,0,i);put(t,5,time,0,cs);put(t,2,time,q,0);put(t,3,time,price,0);put(pos,2,time,a,0);put(cash,6,time,b,0);put(th,6,time,e,0);put(cl,8,time,used+(cost<0?-cost:cost),0);
static S id_;if(!id_)id_=p("insert into done values(?,?)");sqlite3_bind_text(id_,1,o,-1,SQLITE_TRANSIENT);sqlite3_bind_int64(id_,2,tx);sqlite3_step(id_);sqlite3_reset(id_);x("commit");}
int main(int c,char**v){int ticks=c>1?atoi(v[1]):10000;char path[300];sprintf(path,"%s/.cache/frde-db-finance.sqlite",getenv("HOME"));unlink(path);sqlite3_open(path,&d);
x("pragma journal_mode=wal");x("pragma synchronous=off");x("pragma cache_size=-524288");x("pragma mmap_size=1000000000");
x("create table f(e text,a int,tx int,vf int,vt int,v,primary key(e,a,tx desc)) without rowid");x("create table done(id text primary key,tx int) without rowid");x("create index i4 on f(v,e) where a=4");x("create index i5 on f(v,e) where a=5");
ins=p("insert into f values(?,?,?,?,9223372036854775807,?)");get=p("select v from f where e=? and a=+? and tx<=? and vf<=?4 and vt>?4 order by tx desc limit 1");done=p("select tx from done where id=?");
const char*P[]={"EURUSD","USDJPY","GBPUSD","AUDUSD","USDCHF","USDCAD","NZDUSD","EURGBP"};int n=0;for(int i=0;i<8;i++)strcpy(N[n++],P[i]);for(int i=0;i<8;i++)for(int k=0;k<2;k++)for(int j=0;j<30;j++)sprintf(N[n++],"%s-%c%02d",P[i],k?'C':'P',j);
char e[64];long time=1000;tx=5;x("begin");for(int i=0;i<488;i++){sprintf(e,"price/%s",N[i]);put(e,1,0,1.2,0);}for(int i=0;i<200;i++){sprintf(e,"client/%04d",i);put(e,7,0,2e6,0);}x("commit");
double t=now();long facts=0;for(int k=0;k<ticks;k++){time++;tx++;x("begin");int from=1+rnd(387);for(int i=0;i<99;i++){sprintf(e,"price/%s",N[from+i]);put(e,1,time,1+rnd(500000)/1e6,0);}put("price/EURUSD",1,time,1.1,0);x("commit");facts+=100;}
printf("sqlite\nprices: %ld facts, %.0f ns each\n",facts,(now()-t)/facts);long half=tx,ht=time,id=0;
for(int i=0;i<55000;i++){time++;t=now();book(++id,time);if(i>=5000)T[i-5000]=now()-t;}say("a trade, without waiting for the disk",50000);
x("pragma wal_checkpoint(restart)");x("analyze");
S w=p("select sum(q.v*(select v from f where e='price/'||substr(q.e,13) and a=1 and tx<=?1 and vf<=?2 and vt>?2 order by tx desc limit 1)) from (select e,v,max(tx) from f where e>='position/fx/' and e<'position/fx0' and a=2 and tx<=?1 and vf<=?2 and vt>?2 group by e) q");
/* the same with a jump from name to name, as one who knows sqlite well would write it */
S names=p("select e from f where e>? and e<'position/fx0' limit 1");
#define WORTH(K,V) {char at[64]="position/fx/";double s=0;for(;;){sqlite3_bind_text(names,1,at,-1,SQLITE_TRANSIENT);if(sqlite3_step(names)!=SQLITE_ROW){sqlite3_reset(names);break;}strcpy(at,(char*)sqlite3_column_text(names,0));sqlite3_reset(names);char pr[64];sprintf(pr,"price/%s",at+12);s+=one(at,2,V,K)*one(pr,1,V,K);}(void)s;}
for(int i=0;i<200;i++){t=now();sqlite3_bind_int64(w,1,1L<<60);sqlite3_bind_int64(w,2,time);sqlite3_step(w);sqlite3_reset(w);T[i]=now()-t;}say("what a desk is worth now, one query",200);
for(int i=0;i<2000;i++){t=now();WORTH(1L<<60,time);T[i]=now()-t;}say("what a desk is worth now, by jumping",2000);
for(int i=0;i<2000;i++){t=now();WORTH(tx-20000,time-20000);T[i]=now()-t;}say("what a desk was worth back then, by jumping",2000);
#define ALL(W,M,X) {double best=1e18;for(int r=0;r<5;r++){t=now();for(long i=0;i<M;i++){X;}double z=(now()-t)/M;if(z<best)best=z;}printf("%s: %.0f ns each\n",W,best);}
static char names_[488][40];for(int i=0;i<488;i++)sprintf(names_[i],"price/%s",N[i]);
ALL("a price now",300000,one(names_[i*7%488],1,time,1L<<60))ALL("a price long ago, as known then",300000,one(names_[i*7%488],1,ht/2+i%1000,half))
ALL("a price long ago, as known today",3000,one(names_[i*7%488],1,ht/2+i%1000,1L<<60))ALL("a trade by its name",300000,(sprintf(e,"trade/fx/%010ld",i*7919%id),one(e,2,time,1L<<60)))
S sc=p("select v,max(tx) from f where e>='trade/fx/' and e<'trade/fx0' and vf<=? group by e,a");for(int r=0;r<3;r++){long rows=0;t=now();sqlite3_bind_int64(sc,1,time);while(sqlite3_step(sc)==SQLITE_ROW)rows+=sqlite3_column_bytes(sc,0)>0;printf("all trades of a desk: %.0f ns, %ld rows, %.0f ns each\n",now()-t,rows,(now()-t)/rows);sqlite3_reset(sc);}
S f=p("select e from f where a=5 and v='17'");for(int i=0;i<2000;i++){t=now();while(sqlite3_step(f)==SQLITE_ROW)facts+=sqlite3_column_bytes(f,0);sqlite3_reset(f);T[i]=now()-t;}say("the trades of a client, by the index",2000);
x("pragma wal_checkpoint(restart)");x("pragma synchronous=full");sync();for(int i=0;i<300;i++){time++;t=now();book(++id,time);T[i]=now()-t;}say("a trade, saved for good",300);unlink(path);return 0;}
