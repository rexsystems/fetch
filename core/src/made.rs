//! Icons for projects that don't have one: two or three letters of the title in orange pixels on a dark tile, the way
//! plugin authors draw their own. The picture follows from its address alone, so nothing is stored.
use std::fmt::Write;

const FONT: &[(char, &str)] = &[
    ('A', ".###.#...##...#######...##...##...#"), ('B', "####.#...##...#####.#...##...#####."), ('C', ".#####....#....#....#....#.....####"), ('D', "####.#...##...##...##...##...#####."),
    ('E', "######....#....####.#....#....#####"), ('F', "######....#....####.#....#....#...."), ('G', ".#####....#....#.####...##...#.####"), ('H', "#...##...##...#######...##...##...#"),
    ('I', "#####..#....#....#....#....#..#####"), ('J', "..###...#....#....#....#.#..#..##.."), ('K', "#...##..#.#.#..##...#.#..#..#.#...#"), ('L', "#....#....#....#....#....#....#####"),
    ('M', "#...###.###.#.##.#.##...##...##...#"), ('N', "#...###..###..##.#.##..###..###...#"), ('O', ".###.#...##...##...##...##...#.###."), ('P', "####.#...##...#####.#....#....#...."),
    ('Q', ".###.#...##...##...##.#.##..#..##.#"), ('R', "####.#...##...#####.#.#..#..#.#...#"), ('S', ".#####....#.....###.....#....#####."), ('T', "#####..#....#....#....#....#....#.."),
    ('U', "#...##...##...##...##...##...#.###."), ('V', "#...##...##...##...##...#.#.#...#.."), ('W', "#...##...##...##.#.##.#.###.###...#"), ('X', "#...##...#.#.#...#...#.#.#...##...#"),
    ('Y', "#...##...#.#.#...#....#....#....#.."), ('Z', "#####....#...#...#...#...#....#####"),
    ('0', ".###.#...##..###.#.###..##...#.###."), ('1', "..#...##....#....#....#....#...###."), ('2', ".###.#...#....#...#...#...#...#####"), ('3', "#####...#...#.....#.....##...#.###."),
    ('4', "...#...##..#.#.#..#.#####...#....#."), ('5', "######....####.....#....##...#.###."), ('6', "..##..#...#....####.#...##...#.###."), ('7', "#####....#...#...#...#....#....#..."),
    ('8', ".###.#...##...#.###.#...##...#.###."), ('9', ".###.#...##...#.####....#...#..##.."),
];
/// Top and bottom of the tile.
const TILES: [(&str, &str); 8] = [("#24407e", "#101b3c"), ("#4b2f86", "#1e1240"), ("#1d5b63", "#0b2529"), ("#6b2c4a", "#2a0f1e"), ("#2f5a35", "#112414"), ("#6d3326", "#2b120c"), ("#3b4358", "#151925"), ("#1f4f8c", "#0a1f3d")];

/// "RexRankMenu" is Rex, Rank and Menu.
fn words(title: &str) -> Vec<String> {
    let c: Vec<char> = title.chars().filter(|c| *c != '\'').collect();
    let mut out = vec![String::new()];
    for (i, ch) in c.iter().enumerate() {
        if !ch.is_ascii_alphanumeric() { out.push(String::new()); continue }
        let before = i.checked_sub(1).map(|i| c[i]);
        let new = ch.is_ascii_uppercase() && (before.is_some_and(|b| b.is_ascii_lowercase()) || (before.is_some_and(|b| b.is_ascii_uppercase()) && c.get(i + 1).is_some_and(|n| n.is_ascii_lowercase())));
        if new { out.push(String::new()) }
        out.last_mut().unwrap().push(ch.to_ascii_uppercase());
    }
    let all: Vec<String> = out.into_iter().filter(|w| !w.is_empty()).collect();
    let some: Vec<String> = all.iter().filter(|w| !["A", "AN", "THE", "OF", "AND", "FOR", "TO", "IN"].contains(&w.as_str())).cloned().collect();
    if some.is_empty() { all } else { some }
}
/// The first letter, and the next one that isn't a vowel.
fn two(w: &str) -> String {
    let first = &w[..1];
    let next = w[1..].chars().find(|c| !"AEIOU".contains(*c)).or(w[1..].chars().next());
    format!("{first}{}", next.map(String::from).unwrap_or_default())
}
pub fn letters(title: &str) -> Option<String> {
    // Mostly another alphabet: a stray Latin letter or a number wouldn't stand for the name.
    let (ours, other) = title.chars().filter(|c| c.is_alphanumeric()).fold((0, 0), |n, c| if c.is_ascii() { (n.0 + 1, n.1) } else { (n.0, n.1 + 1) });
    if ours <= other { return None }
    Some(match words(title).as_slice() { [] => return None, [a] => two(a), [a, b] => format!("{}{}", &a[..1], two(b)), [a, b, c, ..] => format!("{}{}{}", &a[..1], &b[..1], &c[..1]) })
}
/// Where a title's icon is, without the slash in front, like the ones people upload.
pub fn key(title: &str) -> Option<String> {
    let l = letters(title)?;
    let tone = title.bytes().fold(0x811c_9dc5u32, |a, b| (a ^ b as u32).wrapping_mul(0x0100_0193));
    let tone = tone ^ (tone >> 15);
    Some(format!("made/{l}{}.svg", tone as usize % TILES.len()))
}

/// Draws the one an address asks for: letters, then the number of the tile.
pub fn draw(name: &str) -> Option<String> {
    let name = name.strip_suffix(".svg")?;
    if !(2..=4).contains(&name.len()) || !name.is_ascii() { return None }
    let (text, tone) = name.split_at(name.len() - 1);
    let (top, bottom) = TILES.get(tone.parse::<usize>().ok()?)?;
    let glyphs: Vec<&str> = text.chars().map(|c| FONT.iter().find(|f| f.0 == c).map(|f| f.1)).collect::<Option<_>>()?;
    let wide = glyphs.len() * 6 - 1;
    let on = |x: usize, y: usize| y < 7 && x < wide && x % 6 < 5 && glyphs[x / 6].as_bytes()[y * 5 + x % 6] == b'#';
    // Runs of filled pixels as one path.
    let path = |rows: std::ops::Range<usize>| {
        let mut d = String::new();
        for y in rows { let mut x = 0; while x < wide { let a = x; while on(x, y) { x += 1 } if x > a { let _ = write!(d, "M{a} {y}h{0}v1h-{0}z", x - a); } else { x += 1 } } }
        d
    };
    // Three letters fill the tile, fewer get bigger pixels.
    let side = wide.max(9) + if wide > 11 { 5 } else { 4 };
    let (x, y) = ((side - wide) as f32 / 2., (side - 7) as f32 / 2.);
    let all = path(0..7);
    let mut s = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {side} {side}" width="256" height="256"><defs><linearGradient id="t" x2="0" y2="1"><stop stop-color="{top}"/><stop offset="1" stop-color="{bottom}"/></linearGradient><linearGradient id="l" gradientUnits="userSpaceOnUse" x2="0" y2="7"><stop stop-color="#ffd36f"/><stop offset=".5" stop-color="#ffa62e"/><stop offset="1" stop-color="#ee6f14"/></linearGradient></defs><rect width="{side}" height="{side}" rx="{}" fill="url(#t)"/><g transform="translate({x} {y})" shape-rendering="crispEdges">"##, side as f32 * 0.15);
    let _ = write!(s, r##"<path d="{all}" fill="#070b18" stroke="#070b18" stroke-width="1" transform="translate(.35 .45)"/><path d="{all}" fill="url(#l)"/>"##);
    // Light on the top edge of every stroke, shade on the bottom one.
    for (color, edge) in [("#ffedb8", true), ("#a8420a", false)] {
        let mut d = String::new();
        for y in 0..7 { for x in 0..wide { if on(x, y) && !(if edge { y > 0 && on(x, y - 1) } else { on(x, y + 1) }) { let _ = write!(d, "M{x} {}h1v.22h-1z", if edge { y as f32 } else { y as f32 + 0.78 }); } } }
        let _ = write!(s, r##"<path d="{d}" fill="{color}"/>"##);
    }
    s.push_str("</g></svg>");
    Some(s)
}
