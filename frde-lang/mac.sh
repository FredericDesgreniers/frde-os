# To be read by the other scripts: what a Mac doesn't have of the commands that they use.
[ "$(uname)" = Darwin ] && {
  export CHROME=${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}
  timeout() {
    [ "$1" = -s ] && shift 2
    perl -e 'my $most = shift; my $it = fork; if (!$it) { exec @ARGV or exit 127 }
      $SIG{ALRM} = sub { kill 9, $it; waitpid $it, 0; exit 137 }; alarm $most; waitpid $it, 0; exit($? & 127 ? 128 + ($? & 127) : $? >> 8)' "$@"
  }
  # The other one writes large numbers as fractions.
  seq() { command seq -f %.0f "$@"; }
  flock() {
    case $1 in -*) how=$1; shift;; *) how=;; esac
    perl -e 'my ($how, $of) = @ARGV; open F, "+>&=$of" or open F, "<&=$of" or exit 2;
      exit !flock F, ($how =~ /u/ ? 8 : $how =~ /s/ ? 1 : 2) | ($how =~ /n/ ? 4 : 0)' -- "$how" "$1"
  }
}
