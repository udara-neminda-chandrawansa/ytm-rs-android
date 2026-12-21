//! Line icons drawn as paths on a 24-unit grid (the Material catalog has no transport glyphs).

use std::sync::LazyLock;

use frust::IconData;
use frust::kurbo::{BezPath, Cap, Circle, Join, Shape, Stroke, StrokeOpts, stroke};

fn line(svg: &str) -> BezPath {
    BezPath::from_svg(svg).expect("valid icon path")
}

fn outline(path: BezPath) -> BezPath {
    let style = Stroke::new(2.0)
        .with_caps(Cap::Round)
        .with_join(Join::Round);
    stroke(
        path.elements().iter().copied(),
        &style,
        &StrokeOpts::default(),
        0.05,
    )
}

fn dot(x: f64, y: f64, r: f64) -> BezPath {
    Circle::new((x, y), r).to_path(0.05)
}

macro_rules! icons {
    ($($name:ident = $path:expr;)*) => {$(
        pub static $name: LazyLock<IconData> = LazyLock::new(|| IconData::from_path($path, 24.0));
    )*};
}

icons! {
    HOME = outline(line("M3 11 L12 3 L21 11 M5 10 V21 H10 V15 H14 V21 H19 V10"));
    EXPLORE = { let mut p = outline(dot(12.0, 12.0, 9.5)); p.extend(line("M16 8 L13.8 13.8 L8 16 L10.2 10.2 Z")); p };
    SEARCH = { let mut p = outline(dot(10.5, 10.5, 7.0)); p.extend(outline(line("M15.8 15.8 L21 21"))); p };
    LIBRARY = outline(line("M4 4 V20 M9 4 V20 M14 5 L19.5 20"));
    PLAY = line("M7 4 L20 12 L7 20 Z");
    PAUSE = line("M6 4 H10 V20 H6 Z M14 4 H18 V20 H14 Z");
    NEXT = { let mut p = line("M5 5 L15 12 L5 19 Z"); p.extend(line("M16.5 5 H19 V19 H16.5 Z")); p };
    PREV = { let mut p = line("M19 5 L9 12 L19 19 Z"); p.extend(line("M5 5 H7.500 V19 H5 Z")); p };
    SHUFFLE = outline(line("M3 6 H7 L17 18 H21 M3 18 H7 L17 6 H21 M18 3 L21 6 L18 9 M18 15 L21 18 L18 21"));
    REPEAT = outline(line("M4 12 V9 L7 6 H20 M17 3 L20 6 L17 9 M20 12 V15 L17 18 H4 M7 15 L4 18 L7 21"));
    REPEAT_ONE = { let mut p = outline(line("M4 12 V9 L7 6 H20 M17 3 L20 6 L17 9 M20 12 V15 L17 18 H4 M7 15 L4 18 L7 21")); p.extend(outline(line("M11 10.500 L12.500 9.500 V15"))); p };
    HEART = outline(line("M12 20 C5 15 3 12 3 8.5 C3 6 5 4 7.5 4 C9.5 4 11 5 12 7 C13 5 14.500 4 16.500 4 C19 4 21 6 21 8.5 C21 12 19 15 12 20 Z"));
    HEART_FULL = line("M12 21 C4 15.500 2 12.500 2 8.5 C2 5.500 4.500 3 7.500 3 C9.500 3 11 4 12 5.500 C13 4 14.500 3 16.500 3 C19.500 3 22 5.500 22 8.5 C22 12.500 20 15.500 12 21 Z");
    MORE = { let mut p = dot(12.0, 5.0, 1.8); p.extend(dot(12.0, 12.0, 1.8)); p.extend(dot(12.0, 19.0, 1.8)); p };
    DOWN = outline(line("M6 9 L12 15 L18 9"));
    BACK = outline(line("M20 12 H4 M10 6 L4 12 L10 18"));
    CLOSE = outline(line("M6 6 L18 18 M18 6 L6 18"));
    SETTINGS = { let mut p = outline(line("M4 7 H20 M4 17 H20")); p.extend(dot(9.0, 7.0, 3.0)); p.extend(dot(15.0, 17.0, 3.0)); p };
    TOGETHER = { let mut p = outline(dot(9.0, 8.0, 3.5)); p.extend(outline(line("M2.500 20 C2.500 16 5.500 14 9 14 C12.500 14 15.500 16 15.500 20 M16 4.500 C20 5.500 20 10.500 16 11.500 M18 14.500 C20.500 15.500 21.500 17.500 21.500 20"))); p };
    DOWNLOAD = outline(line("M12 3 V15 M7 10 L12 15 L17 10 M5 20 H19"));
    QUEUE = outline(line("M4 6 H20 M4 12 H20 M4 18 H12 M16 15 L21 18 L16 21 Z"));
}
