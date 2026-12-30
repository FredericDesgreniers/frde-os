#!/usr/bin/env python3
"""Compares frde-lang with rustc: how long both take to compile, and how fast the programs in bench/ are: bench.py [names].
rustc has its defaults for a release, so it doesn't check for overflow. frde-lang always does.
Takes the quickest of a few runs, as other work on the computer only ever makes one slower."""
import glob, os, shutil, subprocess, sys, time
os.chdir(os.path.dirname(os.path.abspath(__file__)))
subprocess.run(["./make.sh"], check=True)
FRDE, OUT, ROUNDS = "target/frde", "target/bench", 5
env = {**os.environ, "FRDE_KEEP": "", "CARGO_MANIFEST_DIR": os.getcwd()}
os.makedirs(OUT, exist_ok=True)

def once(args, **more):
    start = time.perf_counter()
    said = subprocess.run(args, check=True, env={**env, **more}, stdout=subprocess.PIPE, stderr=subprocess.PIPE).stdout
    return time.perf_counter() - start, said

names = sys.argv[1:] or sorted(os.path.basename(f)[:-3] for f in glob.glob("bench/*.rs"))
print("| program | frde compiles | rustc -O compiles | frde runs | rustc -O runs |\n|---|---|---|---|---|")
for n in names:
    f, o = f"bench/{n}.rs", f"{OUT}/{n}"
    make = [[FRDE, "build", f, "-o", o], ["rustc", "--edition", "2021", "-O", f, "-o", o + ".rustc"]]
    # In turns, so that what else the computer does gets in the way of both.
    rounds = [[once(m)[0] for m in make] + [t for p in (o, o + ".rustc") for t, _ in [once([p])]] for _ in range(ROUNDS)]
    if once([o])[1] != once([o + ".rustc"])[1]:
        sys.exit(f"{n}: the programs don't say the same")
    print("|", n, *(f"| {min(t):.2f} s" for t in zip(*rounds)), "|", flush=True)
if sys.argv[1:]:
    sys.exit()

# Without the names for a debugger, which Cargo.toml asks for and frde-lang doesn't make.
def cargo(*how):
    shutil.rmtree(f"{OUT}/cargo", ignore_errors=True)
    return once(["cargo", "build", "-q", "--target-dir", f"{OUT}/cargo", *how], CARGO_PROFILE_RELEASE_DEBUG="0")[0]
own = subprocess.run(["./own.sh"], check=True, stdout=subprocess.PIPE, text=True).stdout.split()
both = [(once([FRDE, *own, "-o", f"{OUT}/frde"])[0], cargo("--release")) for _ in range(3)]
print("\n| compiling the compiler from nothing | time |\n|---|---|")
for what, t in zip(["frde", "cargo build --release"], zip(*both)):
    print(f"| {what} | {min(t):.1f} s |")
