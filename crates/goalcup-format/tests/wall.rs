//! UTC wall text: `parse_wall` reads what `wall` writes, and nothing looser.

use goalcup_format::dump::{parse_wall, wall};

const S: u64 = 1_000_000_000;

#[test]
fn parse_wall_reads_what_wall_writes_and_refuses_the_rest() {
    let ok = [
        ("1970-01-01T00:00:00Z", 0),
        ("2000-02-29T23:59:59Z", 951_868_799 * S),
        ("2026-11-07T10:00:01.5Z", 1_794_045_601 * S + 500_000_000),
        (
            "2026-11-07T10:00:01.123456789Z",
            1_794_045_601 * S + 123_456_789,
        ),
        ("2200-12-31T23:59:59Z", 7_289_654_399 * S),
    ];
    for (t, ns) in ok {
        assert_eq!(parse_wall(t), Some(ns), "{t}");
    }
    for ns in [
        0,
        1,
        1_794_045_601 * S + 123_000,
        7_289_654_399 * S + 999_999_999,
    ] {
        assert_eq!(parse_wall(&wall(ns)), Some(ns), "{ns}");
    }
    let refused = [
        "2026-11-07T10:00:01.Z",           // a dot with no digits
        "2026-11-07T10:00:01.1234567890Z", // 10 fraction digits
        "2201-01-01T00:00:00Z",            // past 2200
        "1969-12-31T23:59:59Z",            // before 1970
        "2026-1-07T10:00:01Z",             // an unpadded field
        "2026-11-07T10:00:01+00:00",       // an offset, not Z
        "2026-11-07T10:00:01",             // no zone
        "2026-11-07 10:00:01Z",            // a space for the T
        "2026-13-07T10:00:01Z",            // month 13
        "2026-11-07T24:00:00Z",            // hour 24
        "+026-11-07T10:00:01Z",            // a sign in a field
    ];
    for t in refused {
        assert_eq!(parse_wall(t), None, "{t}");
    }
}
