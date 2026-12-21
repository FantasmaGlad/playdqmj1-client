use playdqmj1_ui::report::{
    escape_json, gpu_json, model_json, rom_summary_json, sha256_prefix, sha256_prefix_from_hex,
};

#[test]
fn escape_json_keeps_control_characters_as_unicode_escapes() {
    assert_eq!(escape_json("a\"b\\c"), "a\\\"b\\\\c");
    assert_eq!(
        escape_json("x\u{1}y\u{1f}z\u{7f}"),
        "x\\u0001y\\u001fz\\u007f"
    );
    assert_eq!(
        escape_json("line\nfeed\ttab\rret"),
        "line\\nfeed\\ttab\\rret"
    );
}

#[test]
fn rom_summary_escapes_rom_supplied_strings() {
    assert_eq!(
        rom_summary_json("EUR", "AJ\"P", 3, 2),
        "{\"region\":\"EUR\",\"game_code\":\"AJ\\\"P\",\"models\":3,\"sequences\":2}"
    );
}

#[test]
fn model_report_escapes_nitrofs_paths() {
    assert_eq!(
        model_json("data/a\"b\\c.nsbmd", 12, 1),
        "{\"model\":\"data/a\\\"b\\\\c.nsbmd\",\"triangles\":12,\"textures\":1}"
    );
}

#[test]
fn gpu_report_escapes_adapter_names() {
    assert_eq!(
        gpu_json("WebGPU", "Vendor \"X\"\u{2}"),
        "{\"backend\":\"WebGPU\",\"adapter\":\"Vendor \\\"X\\\"\\u0002\"}"
    );
}

#[test]
fn sha256_prefix_is_first_four_bytes_in_lowercase_hex() {
    let mut digest = [0u8; 32];
    digest[..5].copy_from_slice(&[0x9c, 0x62, 0x95, 0xeb, 0xff]);
    assert_eq!(sha256_prefix(&digest), "9c6295eb");
}

#[test]
fn sha256_hex_is_validated_before_use() {
    let full = "9C6295EB".to_owned() + &"0".repeat(56);
    assert_eq!(sha256_prefix_from_hex(&full).as_deref(), Some("9c6295eb"));
    for bad in [
        String::new(),
        "9c6295eb".to_owned(),
        "g".repeat(64),
        "0".repeat(63),
        "0".repeat(65),
        "\u{e9}".repeat(32),
    ] {
        assert_eq!(sha256_prefix_from_hex(&bad), None, "{bad}");
    }
}

#[test]
fn json_object_writes_non_finite_numbers_as_null() {
    let json = playdqmj1_ui::report::JsonObject::new()
        .fixed("nan", f32::NAN, 2)
        .fixed("inf", f32::INFINITY, 2)
        .fixed("ok", 1.5, 2)
        .fixed_array("v", &[1.0, f32::NAN], 1)
        .opt_number("none", None::<u32>)
        .finish();
    assert_eq!(
        json,
        "{\"nan\":null,\"inf\":null,\"ok\":1.50,\"v\":[1.0,null],\"none\":null}"
    );
}
