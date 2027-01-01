use frde_base::sha256;

fn main() {
    let text = |of: &[u8]| sha256(of).iter().map(|b| format!("{b:02x}")).collect::<String>();
    // WHY: these are the examples of the standard.
    assert_eq!(text(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(text(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(text(&[b'a'; 1_000_000]), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
}
