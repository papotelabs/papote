use super::*;

fn view() -> View {
    View {
        lat: 0.0,
        lon: 0.0,
        zoom: 1,
        width: 300,
        height: 200,
    }
}

fn tile(left: f64) -> TileAt {
    TileAt {
        zoom: 1,
        x: 0,
        y: 0,
        left,
        top: -56.0,
    }
}

#[test]
fn encodes_base64_with_padding() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    assert_eq!(base64(&[0xff, 0xfe, 0xfd, 0x00]), "//79AA==");
}

#[test]
fn escapes_names() {
    assert_eq!(
        escape("A & <b> \"c\" 'd'\n"),
        "A &amp; &lt;b&gt; &quot;c&quot; &#39;d&#39; "
    );
}

#[test]
fn draws_tiles_pins_the_cross_and_the_attribution() {
    let scene = Scene {
        view: view(),
        tiles: vec![(tile(-100.0), Some(b"png".to_vec())), (tile(156.0), None)],
        pins: vec![
            Pin {
                x: 10.0,
                y: 20.0,
                name: "Café <Nord>",
                selected: true,
            },
            Pin {
                x: 50.0,
                y: 60.0,
                name: "Gare",
                selected: false,
            },
        ],
        crosshair: true,
        labels: true,
    };
    let svg = svg(&scene);
    assert!(
        svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"300\" height=\"200\"")
    );
    assert!(svg.contains("href=\"data:image/png;base64,cG5n\""));
    assert!(svg.contains("<rect x=\"156\" y=\"-56\" width=\"256\""));
    assert!(svg.contains("Café &lt;Nord&gt;"));
    assert!(svg.contains("#2563eb"), "the selected pin is blue");
    // The selected pin is drawn after the other.
    assert!(svg.find("Gare").unwrap() < svg.find("Café").unwrap());
    assert!(svg.contains("M147 100h-8"), "the cross at the centre");
    assert!(svg.contains(ATTRIBUTION));
    assert!(svg.ends_with("</svg>"));
}

#[test]
fn a_small_map_has_dots_without_names_and_no_cross() {
    let scene = Scene {
        view: View {
            width: 120,
            ..view()
        },
        tiles: vec![],
        pins: vec![Pin {
            x: 1.0,
            y: 2.0,
            name: "Hidden",
            selected: false,
        }],
        crosshair: false,
        labels: false,
    };
    let svg = svg(&scene);
    assert!(svg.contains("<circle cx=\"1\" cy=\"2\""));
    assert!(!svg.contains("Hidden"));
    assert!(!svg.contains("h-8"));
    // The attribution's band never starts left of the map.
    assert!(svg.contains("<rect x=\"0\" y=\"184\" width=\"120\""));
}
