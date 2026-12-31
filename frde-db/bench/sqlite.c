#include <sqlite3.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
static double now(){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec*1e9+t.tv_nsec;}
static unsigned long long st=1;static unsigned long long rnd(unsigned long long n){st+=0x9e3779b97f4a7c15ull;unsigned long long z=st;z=(z^z>>30)*0xbf58476d1ce4e5b9ull;z=(z^z>>27)*0x94d049bb133111ebull;return (z^z>>31)%n;}
int main(int c,char**v){long n=c>1?atol(v[1]):1000000;char path[300];sprintf(path,"%s/.cache/frde-db-bench.sqlite",getenv("HOME"));unlink(path);
sqlite3*d;sqlite3_open(path,&d);char*q[]={"pragma journal_mode=wal","pragma synchronous=off","pragma cache_size=-524288","pragma mmap_size=1000000000","create table f(e blob,a int,vf int,tx int,v blob,primary key(e,a,vf desc,tx desc)) without rowid"};
for(int i=0;i<5;i++)if(sqlite3_exec(d,q[i],0,0,0)){puts(sqlite3_errmsg(d));return 1;}
sqlite3_stmt*s;sqlite3_prepare_v2(d,"insert into f values(?,?,?,?,?)",-1,&s,0);char val[40];memset(val,9,40);double t=now();
for(long tx=0;tx<n;){sqlite3_exec(d,"begin",0,0,0);for(int i=0;i<256;i++){tx++;char k[20];sprintf(k,"e%08llu",rnd(n/10));sqlite3_bind_blob(s,1,k,9,SQLITE_TRANSIENT);sqlite3_bind_int64(s,2,rnd(5));sqlite3_bind_int64(s,3,rnd(1000000));sqlite3_bind_int64(s,4,tx);sqlite3_bind_blob(s,5,val,40,0);sqlite3_step(s);sqlite3_reset(s);}sqlite3_exec(d,"commit",0,0,0);}
printf("sqlite write: %.0f ns each\n",(now()-t)/n);
sqlite3_exec(d,"pragma wal_checkpoint(truncate)",0,0,0);
long known[]={n*2,n/2,n/10};char*w[]={"now","half way","at a tenth"};
sqlite3_prepare_v2(d,"select v from f where e=? and a=? and vf<=? and tx<=? order by vf desc,tx desc limit 1",-1,&s,0);
/* the right bitemporal answer is the largest tx among those that started; sqlite has to look at all of them */
sqlite3_stmt*r;sqlite3_prepare_v2(d,"select v,max(tx) from f where e=? and a=? and vf<=? and tx<=?",-1,&r,0);
for(int m=0;m<2;m++)for(int k=0;k<3;k++){sqlite3_stmt*x=m?r:s;long found=0,many=300000;for(int warm=1;warm>=0;warm--){t=now();for(long i=0;i<many;i++){char e[20];sprintf(e,"e%08llu",rnd(n/10));sqlite3_bind_blob(x,1,e,9,SQLITE_TRANSIENT);sqlite3_bind_int64(x,2,rnd(5));sqlite3_bind_int64(x,3,rnd(1000000));sqlite3_bind_int64(x,4,known[k]);if(sqlite3_step(x)==SQLITE_ROW)found+=sqlite3_column_bytes(x,0)>0;sqlite3_reset(x);}if(!warm)printf("sqlite get %s %s: %.0f ns (%ld found)\n",m?"newest known":"latest start",w[k],(now()-t)/many,found);}}
for(int k=0;k<2;k++){sqlite3_stmt*x;sqlite3_prepare_v2(d,"select v,max(tx) from f where vf<=1000000 and tx<=? group by e,a",-1,&x,0);for(int i=0;i<2;i++){sqlite3_bind_int64(x,1,known[k]);long rows=0;t=now();while(sqlite3_step(x)==SQLITE_ROW)rows+=sqlite3_column_bytes(x,0)>0;printf("sqlite scan %s: %ld rows, %.0f ns each\n",w[k],rows,(now()-t)/rows);sqlite3_reset(x);}}
struct{char*p;}z;unlink(path);return 0;}
