use super::*;

fn rows() -> Vec<OptionRow> {
    // Synthetic codes prove that matching is based on page labels, not a guessed numeric map.
    [
        ("0", "不限"),
        ("61", "3K以下"),
        ("62", "3-5K"),
        ("63", "5-10K"),
        ("64", "10-20K"),
        ("65", "20-50K"),
        ("66", "50K以上"),
    ]
    .into_iter()
    .map(|(code, name)| OptionRow {
        code: code.into(),
        name: name.into(),
    })
    .collect()
}
fn config(min: Option<u32>, max: Option<u32>) -> BossConfig {
    BossConfig {
        salary_min_yuan: min,
        salary_max_yuan: max,
        ..Default::default()
    }
}
fn codes(bands: Vec<Band>) -> Vec<String> {
    bands.into_iter().map(|b| b.code).collect()
}

#[test]
fn native_ranges_are_read_from_labels_and_cross_band_expectations_keep_both() {
    assert_eq!(
        codes(select(rows(), &config(Some(25000), Some(45000))).unwrap()),
        ["65"]
    );
    assert_eq!(
        codes(select(rows(), &config(Some(15000), Some(25000))).unwrap()),
        ["64", "65"]
    );
    let mut split = rows();
    split.retain(|r| r.code != "65");
    split.extend([
        OptionRow {
            code: "81".into(),
            name: "20-30K".into(),
        },
        OptionRow {
            code: "82".into(),
            name: "30-50K".into(),
        },
    ]);
    assert_eq!(
        codes(select(split, &config(Some(25000), Some(45000))).unwrap()),
        ["82", "81"]
    );
}

#[test]
fn native_choices_search_one_band_instead_of_neighbours_at_inclusive_boundaries() {
    assert_eq!(
        codes(select(rows(), &config(Some(50000), None)).unwrap()),
        ["66"]
    );
    assert_eq!(
        codes(select(rows(), &config(None, Some(3000))).unwrap()),
        ["61"]
    );
    assert_eq!(
        codes(select(rows(), &config(Some(20000), Some(50000))).unwrap()),
        ["65"]
    );
    for (min, max, code) in [
        (3000, 5000, "62"),
        (5000, 10000, "63"),
        (10000, 20000, "64"),
    ] {
        assert_eq!(
            codes(select(rows(), &config(Some(min), Some(max))).unwrap()),
            [code]
        );
    }
    // Previously saved custom ranges still use overlap mapping when they are not a native choice.
    assert_eq!(
        codes(select(rows(), &config(Some(45000), None)).unwrap()),
        ["66", "65"]
    );
    assert_eq!(
        codes(select(rows(), &config(None, Some(4000))).unwrap()),
        ["61", "62"]
    );
    assert_eq!(
        codes(select(rows(), &config(Some(35000), Some(35000))).unwrap()),
        ["65"]
    );
    assert!(!enabled(&BossConfig::default()));
}

#[test]
fn missing_duplicate_unknown_or_incomplete_native_dictionary_never_becomes_unfiltered_search() {
    let config = config(Some(25000), Some(45000));
    assert!(select(vec![], &config).is_err());
    let mut duplicate = rows();
    duplicate.push(duplicate[1].clone());
    assert!(select(duplicate, &config).is_err());
    let mut unknown = rows();
    unknown[3].name = "自定义月薪".into();
    assert!(select(unknown, &config).is_err());
    let mut gap = rows();
    gap.retain(|r| r.code != "64");
    assert!(select(gap, &config).is_err());
    let mut incomplete = rows();
    incomplete.retain(|r| r.code != "66");
    assert!(select(incomplete, &config).is_err());
    let mut injected = rows();
    injected[3].code = "63&query=other".into();
    assert!(select(injected, &config).is_err());
}
