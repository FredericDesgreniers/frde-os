# To be read by other scripts: $released is the compiler of the release that is named here, and released_std finds its library, $std.
# Both are downloaded once, and refused if they aren't what this says.
release=compiler-4 std_sum=cd199865098b6cae2b7da4ac30a8068fb969c2e6d6fea555f54adf0a0e7b6f6f
case "$(uname -sm)" in
  "Darwin arm64") file=frde-arm64-mac sum=5a5142e09c1c64690cb1cfe401922e17991bc62f602574df4bcab2c2bc9f70ff;;
  *) file=frde-x86_64-linux sum=0071a8d1fa82c504e1b451ca5716ffee1576f208dad73c1efa1276ab62513ffb;;
esac
is_it() { [ -f "$1" ] && [ "$(sha256sum < "$1")" = "$2  -" ]; }
download() {
  to=$HOME/.cache/frde-lang/$3; is_it "$to" $3 && return
  new=$to.$$; mkdir -p "${to%/*}"
  curl -fsSL --retry 3 -o "$new" "https://github.com/FredericDesgreniers/frde-os/releases/download/$1/$2" || { rm -f "$new"; echo "frde-lang: can't download $2 of $1" >&2; exit 1; }
  is_it "$new" $3 || { rm -f "$new"; echo "frde-lang: what was downloaded isn't the compiler $1" >&2; exit 1; }
  chmod +x "$new" && mv "$new" "$to" || exit 1
}
download $release $file $sum; released=$to
released_std() {
  download $release frde-std.tar $std_sum; std=$to.std; [ -d $std ] && return
  mkdir -p $std.$$ && tar -xf $to -C $std.$$ && { mv -T $std.$$ $std 2> /dev/null || rm -rf $std.$$; }
}
