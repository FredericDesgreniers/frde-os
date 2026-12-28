//! Tiles that ask for more than they should get.
use fos_map::{Atlas, Damaged, Tile, TileId};

fn field(n: u8, value: &[u8]) -> Vec<u8> {
    let mut out = vec![n << 3 | 2];
    number(value.len(), &mut out);
    out.extend(value);
    out
}

fn number(mut n: usize, out: &mut Vec<u8>) {
    while n > 127 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

/// A tile with one area that zigzags this often, in two bytes each time.
fn zigzag(times: usize) -> Vec<u8> {
    let mut line = vec![9, 0, 0];
    number(times << 3 | 2, &mut line);
    (0..times).for_each(|i| line.extend([i as u8 % 2 + 1, 2]));
    let feature = [vec![3 << 3, 3], field(4, &line)].concat();
    field(3, &[field(1, b"water"), field(2, &feature)].concat())
}

/// A tile with so many cities, all with this name.
fn cities(times: usize, name: &str) -> Vec<u8> {
    let place = field(2, &[field(2, &[0, 0, 1, 1]), vec![3 << 3, 1], field(4, &[9, 2, 2])].concat());
    let says = |text: &str| field(4, &field(1, text.as_bytes()));
    field(3, &[field(1, b"place"), place.repeat(times), field(3, b"class"), field(3, b"name"), says("city"), says(name)].concat())
}

#[test]
fn a_tile_can_only_cost_so_much() {
    assert!(Tile::read(&zigzag(599_999)).is_ok());
    assert_eq!(Tile::read(&zigzag(600_001)), Err(Damaged));
}

/// What it takes to keep is what it says, also after most of its names were left out.
#[test]
fn a_tile_weighs_what_it_keeps() {
    let tile = Tile::read(&cities(100_000, "Paris")).unwrap();
    assert_eq!((tile.labels.len(), tile.labels.capacity()), (6000, 6000));
    assert!(tile.weight() < 600_000);
}

/// Everything in a tile can share one value, which is read again for each.
#[test]
fn what_many_things_share_is_short() {
    let named = |name: &str| Tile::read(&cities(1, name)).unwrap().labels.len();
    assert_eq!((named("Paris"), named(&"a ".repeat(120)), named(&"a ".repeat(200))), (1, 1, 0));
}

/// If what is on the screen is too much, some of it stays away instead of being asked for forever.
#[test]
fn what_is_on_the_screen_does_not_push_itself_out() {
    let mut a = Atlas::default();
    let large = zigzag(590_000);
    let id = |x: u32| TileId { z: 9, x, y: 0 };
    let (mut asked, mut kept) = (0, 0);
    while let Some(id) = a.next((0..40).map(id)) {
        asked += 1;
        assert!(asked <= 40, "once each");
        kept += a.put(id, Some(&large)) as u32;
    }
    assert!(asked == 40 && (15..=21).contains(&kept), "{asked} asked, {kept} kept");
    assert!((0..40).filter(|x| a.source(id(*x)) == Some(id(*x))).count() as u32 == kept);
    // What is elsewhere makes room.
    a.pass(30_000);
    assert_eq!(a.next([id(100)].into_iter()), Some(id(100)));
    assert!(a.put(id(100), Some(&large)));
}
