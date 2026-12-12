//! The avatar's wire shape and its checks: figures and colourings from the lists only, images
//! that decode, match their type and fit the cap.

use super::*;
use serde_json::json;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn image(mime: AvatarImageMime, data: String) -> WorkspaceAvatar {
    WorkspaceAvatar::Image { mime, data }
}

#[test]
fn a_figure_reads_and_writes_its_wire_shape() {
    let wire = json!({ "kind": "figure", "figure": "fox", "colouring": "lagoon" });
    let avatar: WorkspaceAvatar = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(
        avatar,
        WorkspaceAvatar::Figure {
            figure: AvatarFigure::Fox,
            colouring: AvatarColouring::Lagoon
        }
    );
    assert_eq!(serde_json::to_value(&avatar).unwrap(), wire);
    assert_eq!(avatar.validate(), Ok(()));
}

#[test]
fn papotes_own_square_is_chosen_and_unknown_figures_and_colourings_are_refused() {
    let square = json!({ "kind": "figure", "figure": "square", "colouring": "papote" });
    let avatar: WorkspaceAvatar = serde_json::from_value(square.clone()).unwrap();
    assert_eq!(
        avatar,
        WorkspaceAvatar::Figure {
            figure: AvatarFigure::Square,
            colouring: AvatarColouring::Papote
        }
    );
    assert_eq!(serde_json::to_value(&avatar).unwrap(), square);
    assert_eq!(avatar.validate(), Ok(()));
    for wire in [
        json!({ "kind": "figure", "figure": "papote", "colouring": "fig" }),
        json!({ "kind": "figure", "figure": "cat", "colouring": "red" }),
        json!({ "kind": "figure", "figure": "cat" }),
        json!({ "kind": "emoji", "figure": "cat", "colouring": "fig" }),
    ] {
        assert!(
            serde_json::from_value::<WorkspaceAvatar>(wire.clone()).is_err(),
            "{wire}"
        );
    }
}

#[test]
fn an_image_reads_and_writes_its_wire_shape() {
    let wire = json!({ "kind": "image", "mime": "image/png", "data": b64(PNG) });
    let avatar: WorkspaceAvatar = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(avatar, image(AvatarImageMime::Png, b64(PNG)));
    assert_eq!(serde_json::to_value(&avatar).unwrap(), wire);
    assert_eq!(avatar.validate(), Ok(()));
}

#[test]
fn svg_and_gif_are_not_image_types() {
    for mime in ["image/svg+xml", "image/gif"] {
        let wire = json!({ "kind": "image", "mime": mime, "data": "" });
        assert!(serde_json::from_value::<WorkspaceAvatar>(wire).is_err());
    }
}

#[test]
fn each_type_checks_its_magic_bytes() {
    let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10];
    let webp = b"RIFF\x24\0\0\0WEBPVP8 ";
    assert_eq!(image(AvatarImageMime::Jpeg, b64(&jpeg)).validate(), Ok(()));
    assert_eq!(image(AvatarImageMime::Webp, b64(webp)).validate(), Ok(()));
    assert_eq!(
        image(AvatarImageMime::Jpeg, b64(PNG)).validate(),
        Err("avatar.data is not image/jpeg data".into())
    );
    assert_eq!(
        image(AvatarImageMime::Png, b64(&jpeg)).validate(),
        Err("avatar.data is not image/png data".into())
    );
    assert_eq!(
        image(AvatarImageMime::Webp, b64(b"RIFF\0\0\0\0WAVE")).validate(),
        Err("avatar.data is not image/webp data".into())
    );
}

#[test]
fn bad_base64_and_data_urls_are_refused() {
    assert_eq!(
        image(AvatarImageMime::Png, "not base64!".into()).validate(),
        Err("avatar.data is not valid base64".into())
    );
    let url = format!("data:image/png;base64,{}", b64(PNG));
    assert_eq!(
        image(AvatarImageMime::Png, url).validate(),
        Err("avatar.data must be plain base64, not a data: URL".into())
    );
}

#[test]
fn an_image_up_to_the_cap_is_kept_and_one_byte_more_is_refused() {
    let mut bytes = PNG.to_vec();
    bytes.resize(MAX_AVATAR_IMAGE_BYTES, 0);
    assert_eq!(image(AvatarImageMime::Png, b64(&bytes)).validate(), Ok(()));
    bytes.push(0);
    assert_eq!(
        image(AvatarImageMime::Png, b64(&bytes)).validate(),
        Err("avatar image is larger than 256 KiB".into())
    );
    // A string far too long is refused before it is decoded.
    let huge = "A".repeat(MAX_AVATAR_IMAGE_BYTES * 2);
    assert_eq!(
        image(AvatarImageMime::Png, huge).validate(),
        Err("avatar image is larger than 256 KiB".into())
    );
}

/// The duck's places, as the shell lists them, with the parallelogram mirrored.
fn duck_places() -> Vec<AvatarPlace> {
    [
        (6.5, 6.5, 90.0),
        (6.5, 6.5, 0.0),
        (9.3284, 3.6716, 45.0),
        (0.8431, 6.5, -90.0),
        (9.3284, 3.6716, -90.0),
        (6.5, 0.8431, 0.0),
        (3.6716, 6.5, -45.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (x, y, angle))| AvatarPlace {
        x,
        y,
        angle,
        mirrored: i == AVATAR_PARALLELOGRAM,
    })
    .collect()
}

fn custom(places: Vec<AvatarPlace>) -> WorkspaceAvatar {
    WorkspaceAvatar::Custom {
        colouring: AvatarColouring::Sage,
        places,
    }
}

/// The duck with one place changed.
fn duck_with(i: usize, change: impl FnOnce(&mut AvatarPlace)) -> WorkspaceAvatar {
    let mut places = duck_places();
    change(&mut places[i]);
    custom(places)
}

#[test]
fn a_custom_figure_reads_and_writes_its_wire_shape_exactly() {
    let avatar = custom(duck_places());
    let text = serde_json::to_string(&avatar).unwrap();
    assert!(text.starts_with(r#"{"kind":"custom","colouring":"sage","places":[{"x":6.5,"y":6.5,"angle":90.0,"mirrored":false}"#), "{text}");
    assert!(
        text.contains(r#"{"x":9.3284,"y":3.6716,"angle":45.0,"mirrored":false}"#),
        "{text}"
    );
    let back: WorkspaceAvatar = serde_json::from_str(&text).unwrap();
    assert_eq!(back, avatar);
    // Written as the shell writes it: whole angles without a fraction.
    let wire = json!({ "kind": "custom", "colouring": "sage", "places": [
        { "x": 6.5, "y": 6.5, "angle": 90, "mirrored": false },
        { "x": 6.5, "y": 6.5, "angle": 0, "mirrored": false },
        { "x": 9.3284, "y": 3.6716, "angle": 45, "mirrored": false },
        { "x": 0.8431, "y": 6.5, "angle": -90, "mirrored": false },
        { "x": 9.3284, "y": 3.6716, "angle": -90, "mirrored": false },
        { "x": 6.5, "y": 0.8431, "angle": 0, "mirrored": false },
        { "x": 3.6716, "y": 6.5, "angle": -45, "mirrored": true },
    ]});
    let read: WorkspaceAvatar = serde_json::from_value(wire).unwrap();
    assert_eq!(read, avatar);
    assert_eq!(avatar.validate(), Ok(()));
}

#[test]
fn coordinates_survive_text_bit_for_bit() {
    for x in [
        9.3284,
        0.8431,
        3.6716,
        12.1569,
        1.0 / 3.0,
        13.999999999999998,
    ] {
        let place = AvatarPlace {
            x,
            y: x,
            angle: 0.0,
            mirrored: false,
        };
        let back: AvatarPlace =
            serde_json::from_str(&serde_json::to_string(&place).unwrap()).unwrap();
        assert_eq!(back.x.to_bits(), x.to_bits(), "{x}");
    }
}

#[test]
fn a_custom_place_without_mirrored_or_with_an_unknown_field_is_refused() {
    for place in [
        json!({ "x": 1, "y": 1, "angle": 0 }),
        json!({ "x": 1, "y": 1, "angle": 0, "mirrored": false, "scale": 2 }),
        json!([1, 1, 0]),
    ] {
        assert!(
            serde_json::from_value::<AvatarPlace>(place.clone()).is_err(),
            "{place}"
        );
    }
}

#[test]
fn a_custom_figure_needs_exactly_seven_places() {
    let mut places = duck_places();
    places.pop();
    assert_eq!(
        custom(places.clone()).validate(),
        Err("avatar.places must hold exactly 7 places (L1, L2, M, S1, S2, Q, P), not 6".into())
    );
    places.extend(duck_places().into_iter().take(2));
    assert_eq!(
        custom(places).validate(),
        Err("avatar.places must hold exactly 7 places (L1, L2, M, S1, S2, Q, P), not 8".into())
    );
    assert_eq!(
        custom(vec![]).validate(),
        Err("avatar.places must hold exactly 7 places (L1, L2, M, S1, S2, Q, P), not 0".into())
    );
}

#[test]
fn a_custom_place_stays_within_the_frame_and_its_margin() {
    assert_eq!(
        duck_with(0, |p| (p.x, p.y) = (-1.0, 14.0)).validate(),
        Ok(())
    );
    for (i, change, field) in [
        (2, (-1.0001, 5.0), "x"),
        (2, (14.5, 5.0), "x"),
        (4, (5.0, -2.0), "y"),
        (4, (5.0, 14.0001), "y"),
        (1, (f64::NAN, 5.0), "x"),
        (5, (5.0, f64::INFINITY), "y"),
    ] {
        assert_eq!(
            duck_with(i, |p| (p.x, p.y) = change).validate(),
            Err(format!(
                "avatar.places[{i}].{field} must be a number from -1 to 14"
            )),
        );
    }
}

#[test]
fn a_custom_angle_is_a_multiple_of_45_above_minus_180_up_to_180() {
    for angle in [180.0, 135.0, -135.0, 0.0, -0.0] {
        assert_eq!(
            duck_with(3, |p| p.angle = angle).validate(),
            Ok(()),
            "{angle}"
        );
    }
    for angle in [30.0, 44.9999, 1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            duck_with(3, |p| p.angle = angle).validate(),
            Err("avatar.places[3].angle must be a multiple of 45".into()),
            "{angle}"
        );
    }
    for angle in [-180.0, 225.0, 360.0, -225.0] {
        assert_eq!(
            duck_with(3, |p| p.angle = angle).validate(),
            Err("avatar.places[3].angle must be above -180 and at most 180".into()),
            "{angle}"
        );
    }
}

#[test]
fn only_the_parallelogram_may_be_mirrored() {
    assert_eq!(duck_with(6, |p| p.mirrored = false).validate(), Ok(()));
    for i in 0..AVATAR_PARALLELOGRAM {
        assert_eq!(
            duck_with(i, |p| p.mirrored = true).validate(),
            Err(format!(
                "avatar.places[{i}].mirrored may be true only on the parallelogram, places[6]"
            )),
        );
    }
}

#[test]
fn the_first_bad_place_is_named_and_extreme_angles_are_refused() {
    let mut places = duck_places();
    places[5].x = f64::NAN;
    places[2].angle = 30.0;
    assert_eq!(
        custom(places).validate(),
        Err("avatar.places[2].angle must be a multiple of 45".into())
    );
    // Huge multiples of 45 are out of range, not wrapped.
    for angle in [f64::MAX, -f64::MAX, 45.0 * 1e15] {
        assert!(
            duck_with(3, |p| p.angle = angle).validate().is_err(),
            "{angle}"
        );
    }
}
