use super::*;
use serde_json::json;

fn response(city_code: u64) -> Response {
    serde_json::from_value(json!({
        "code":0,
        "zpData":{
            "hotCityList":[{"code":100010000,"name":"全国"}],
            "cityList":[{"code":101280000,"name":"广东","subLevelModelList":[{
                "code":city_code,"name":"深圳","pinyin":"shenzhen",
                "subLevelModelList":[{"code":440305,"name":"南山区"}]
            }]}]
        }
    }))
    .unwrap()
}

#[test]
fn city_parameter_excludes_district_codes() {
    let dictionary = normalize(response(101280600)).unwrap();
    assert_eq!(dictionary.cities.len(), 1);
    assert_eq!(dictionary.cities[0].code, "101280600");
    assert_eq!(dictionary.cities[0].province, "广东");
    assert!(normalize(response(440305)).is_err());
}

#[test]
fn invalid_or_duplicate_response_does_not_replace_dictionary() {
    let mut invalid = response(101280600);
    invalid.code = 1;
    assert!(normalize(invalid).is_err());
    let mut duplicate = response(101280600);
    duplicate.data.city_list[0]
        .sub_level_model_list
        .as_mut()
        .unwrap()
        .push(Node {
            code: 101280600,
            name: "重复城市".into(),
            pinyin: None,
            sub_level_model_list: None,
        });
    assert!(normalize(duplicate).is_err());
}
